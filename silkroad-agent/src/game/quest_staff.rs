//! Staff quest commands operate on the sender's own journal. The game still owns
//! the quest terms, objective checks, items and single payout.
use super::*;
use crate::chat::staff::Order;
use crate::cmd::history::Journal;
use silkroad_protocol::gm::{GmCommand, GmResponse};

pub(crate) fn staff_quests(
    mut orders: MessageReader<Order>,
    mut players: Query<(QuestPlayer, &mut QuestSession, &mut PlayerInventory, &GoldPouch)>,
    rules: Res<StarterQuests>,
    parties: Res<Parties>,
    loading: Query<(), With<Recovery>>,
    mut writes: QuestWrites,
    mut journal: Journal,
) {
    for Order { staff, command } in orders.read() {
        let (action, code, label) = match command {
            GmCommand::InitQuest { code } => (QuestTransition::Accept, Some(code), "Start quest"),
            GmCommand::CompleteQuest { code } => (QuestTransition::Complete, Some(code), "Complete quest"),
            GmCommand::ResetQuest { code } => (QuestTransition::ResetHunt, Some(code), "Reset quest"),
            GmCommand::ResetActiveHunts => (QuestTransition::ResetHunt, None, "Reset hunts"),
            GmCommand::RemoveQuest { code } => (QuestTransition::Abandon, Some(code), "Remove quest"),
            _ => continue,
        };
        let Ok((player, mut session, mut inventory, gold)) = players.get_mut(*staff) else { continue };
        if loading.contains(*staff) || player.player.character.state != SpawningState::Finished
            || player.health.is_dead() || inventory.busy() || !session.pending.is_empty()
            || session.reload || session.dialogue.is_some()
        {
            journal.record(*staff, label, "Blocked", "Quest journal", true);
            player.client.send(GmResponse::success_message("Finish loading, trading or talking first.".into()));
            continue;
        }
        let mut available = rules.for_race(player.player.character.race);
        let Some(code) = code else {
            // Check the session once, then queue each eligible hunt in the normal
            // per-player write order. Each save updates its own client objective.
            for rule in available {
                let Some(row) = player.journal.quests.get(&rule.id()) else { continue };
                if !can_reset(rule, row) {
                    continue;
                }
                let write = writes.transition(player.player, rule.id(), QuestTransition::ResetHunt, QuestTerms::default());
                session.pending.push_back(QuestWrite { input: QuestInput::Staff, ..write });
            }
            let count = session.pending.len();
            let (outcome, reply) = if count == 0 {
                ("Unchanged", "No active untimed hunts to reset.".to_owned())
            } else {
                ("Queued", format!("Hunts queued for reset: {count}."))
            };
            journal.record(*staff, label, outcome, &format!("{count} hunts"), true);
            player.client.send(GmResponse::success_message(reply));
            continue;
        };
        let rule = available.find(|rule| rule.definition.code.eq_ignore_ascii_case(code));
        let subject = rule.map_or_else(|| "Unknown quest".to_owned(), |rule| format!("Quest #{}", rule.id()));
        let result = if let Some(rule) = rule {
            queue(rule, action, &player, &parties, &mut inventory, gold, &mut writes)
        } else {
            Err("No supported quest with that code for this character.")
        };
        let (outcome, reply) = match result {
            Ok(write) => {
                session.pending.push_back(QuestWrite { input: QuestInput::Staff, ..write });
                ("Queued", format!("{label} queued for {subject}."))
            }
            Err(reason) => ("Blocked", reason.to_owned()),
        };
        journal.record(*staff, label, outcome, &subject, true);
        player.client.send(GmResponse::success_message(reply));
    }
}

fn can_reset(rule: &StarterQuest, row: &StoredQuest) -> bool {
    row.active() && !row.reward_pending && row.due_at.is_none()
        && !rule.definition.monsters.is_empty() && !rule.definition.delivery()
        && !rule.moves_items(QuestTransition::Abandon)
        && rule.more.is_none_or(|more| more.visits.is_empty() && more.job.is_none() && more.deed.is_none())
        && captive::of(rule.id()).is_none() && feats::of(rule.id()).is_none()
}

fn queue(
    rule: &StarterQuest, mut action: QuestTransition, player: &QuestPlayerItem<'_, '_>,
    parties: &Parties, inventory: &mut PlayerInventory, gold: &GoldPouch, writes: &mut QuestWrites,
) -> Result<QuestWrite, &'static str> {
    use QuestTransition as T;
    let id = rule.id();
    let row = player.journal.quests.get(&id);
    let active = row.is_some_and(StoredQuest::active);
    let mut terms = QuestTerms::default();
    match action {
        T::Abandon if active => (),
        T::ResetHunt if row.is_some_and(|row| can_reset(rule, row)) => (),
        T::Accept | T::Complete => {
            let finish = action == T::Complete;
            let npc = if finish {
                rule.more.and_then(|m| m.receivers.first().copied()).unwrap_or(rule.definition.turn_in)
            } else {
                rule.more.and_then(|m| m.givers.first().copied()).unwrap_or(rule.definition.giver)
            };
            if !quest_page(rule, player, npc, parties).is_some_and(|(next, _)| next == Some(action)) {
                return Err("Check the quest requirements and objectives.");
            }
            // Multi-step dialogue and reward choices must still use the NPC.
            if rule.more.is_some_and(|more| more.job.is_some() || !more.select.is_empty())
                || pages::question(id).is_some() || pages::pays_by_count(id)
                || feats::of(id).is_some() || more::lamp_range(id).is_some()
                || expansion_slots(id).is_some() || row.is_some_and(|row| row.reward_pending || row.overdue())
            {
                return Err("This quest requires the NPC.");
            }
            terms = rule.terms(row, false, None);
            if !finish {
                if rule.delivery() {
                    action = T::AcceptDelivery;
                } else {
                    terms.due_at = pages::due(id, false);
                }
            }
        }
        _ => return Err("Only active quests can be removed. Reset requires an ordinary untimed hunt."),
    }
    let payment = if action == T::Complete && rule.gold_reward() > 0 {
        Some((gold.amount(), QuestGold::Award(rule.gold_reward())))
    } else {
        None
    };
    if rule.moves_items(action) || payment.is_some() {
        let plan = quest_inventory(inventory, rule, action, TurnInFee::Free, row, None)
            .ok_or("Check the required items and bag space.")?;
        writes.transition_inventory(player.player, id, action, inventory, plan, payment, terms)
            .ok_or("Another transaction is pending.")
    } else {
        Ok(writes.transition(player.player, id, action, terms))
    }
}
