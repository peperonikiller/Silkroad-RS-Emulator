//! Taking back skill ranks and mastery levels with a skill restoration potion.
//! The client opens its window without a packet when the potion is used, and
//! asks with 7202 or 7203. With the quest potion a potion merchant opens it, and part of the points
//! and some gold are lost. See docs/systems/item-extras.md.
use crate::agent::goal::GoalTracker;
use crate::agent::state::{AgentStateQueue, PerformingSkill};
use crate::chat::guild_extras::Work as GuildWork;
use crate::comp::exp::{Leveled, SP};
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::mastery::MasteryKnowledge;
use crate::comp::net::Client;
use crate::comp::npc::NPC;
use crate::comp::player::{PendingReturnScroll, Player};
use crate::comp::pos::Position;
use crate::comp::skill::{Hotbar, SkillBook};
use crate::comp::status::ActiveStatusEffects;
use crate::comp::visibility::Visibility;
use crate::comp::Health;
use crate::config::GameConfig;
use crate::game::companions::is_used_scroll;
use crate::game::inventory::checkout::{self, Draft, Progress, Receipt};
use crate::game::recovery::{start_scroll_teleport, Recovery};
use crate::game::target::MAX_TARGET_DISTANCE;
use crate::input::PlayerInputEvent;
use crate::persistence::{flush_progress, flush_skills, PersistenceCollection, Progress as SavedProgress, ProgressHold};
use crate::world::WorldData;
use bevy::prelude::*;
use silkroad_data::skilldata::RefSkillData;
use silkroad_definitions::TypeId;
use silkroad_game_base::{Item, MainInventorySlot, SpawningState};
use silkroad_protocol::withdrawal::*;
use silkroad_protocol::world::{NpcTalkResponse, NPC_MENU_BIT_WITHDRAW_SKILL};
use std::collections::HashMap;

#[cfg(test)]
#[path = "withdrawal_tests.rs"]
pub(super) mod tests;

/// The items for which the client opens the window (00C91760).
const POTIONS: [u32; 6] = [3828, 9236, 24440, 35257, 41619, 43678];
/// The quest potion that belongs to the window of 3204 (00DCBC30).
const QUEST_POTION: u32 = 3673;
/// From this level on the quest potion also costs gold (00C52A40).
const FEE_LEVEL: u8 = 73;

pub(crate) fn install(app: &mut App) {
    app.add_message::<PlayerInputEvent<WithdrawSkillRequest>>()
        .add_message::<PlayerInputEvent<RecallRequest>>()
        .add_message::<PlayerInputEvent<WithdrawMasteryRequest>>()
        .add_systems(
            Update,
            (note_potions.before(open_window), open_window.after(super::target::open_npc_shop), handle, (recall, load_again).chain().after(handle))
                .after(super::mastery::learn_skill)
                .after(super::mastery::handle_mastery_levelup)
                .after(checkout::finish)
                .run_if(|settings: Res<GameConfig>| settings.systems.item_extras),
        );
}

/// 74F8 carries no item ID. Never interpret equipment or high-bit aliases as bag slots.
fn recall_scroll(bag: &PlayerInventory, raw: u8, level: u8) -> bool {
    let Ok(slot @ MainInventorySlot::Bag(_)) = bag.slot_from_raw(raw) else { return false };
    let Some(item) = bag.get_item_at(slot) else { return false };
    let data = item.reference;
    data.common.service && data.common.type_id == TypeId(3, 3, 13, 13)
        && data.params[0] == 5 && item.stack_size() == 1 && !is_used_scroll(item)
        && data.required_level.is_none_or(|min| level >= min.get())
        && data.equip_requirements.up_to.is_none_or(|max| level <= max.get())
}

/// Everything that masteries and skills cost, at once. Skills without a mastery stay.
fn plan_reset<'a>(
    book: &SkillBook,
    masteries: &MasteryKnowledge,
    sp: u32,
    running: &[u32],
    is_follow_up: impl Fn(u32) -> bool,
    price: impl Fn(u8) -> Option<u32>,
    catalog: impl Iterator<Item = &'a RefSkillData>,
) -> Result<Progress, u16> {
    const REFUSED: u16 = recall_codes::UNAVAILABLE;
    let mut known: HashMap<u32, (u8, u8)> =
        book.entries().filter(|&(_, rank)| rank > 0).map(|(group, rank)| (group, (rank, 0))).collect();
    let mut refund = 0u32;
    for skill in catalog {
        let Some((rank, found)) = known.get_mut(&skill.group).filter(|(rank, _)| skill.level <= *rank) else { continue };
        // A running effect would outlive the skill that made it.
        if running.contains(&skill.ref_id) {
            return Err(REFUSED);
        }
        // Later stages of a chain share group and rank with the learned skill.
        if !learnable(skill) || is_follow_up(skill.ref_id) {
            continue;
        }
        *found = found.checked_add(1).filter(|found| found <= rank).ok_or(REFUSED)?;
        refund = refund.checked_add(skill.sp).ok_or(REFUSED)?;
    }
    known.retain(|_, (_, found)| *found > 0);
    // Data with a gap has no safe price.
    if known.values().any(|(rank, found)| rank != found) {
        return Err(REFUSED);
    }
    let mut skills: Vec<_> = known.into_iter().map(|(group, (rank, _))| (group, rank)).collect();
    skills.sort_unstable();
    let mut lowered: Vec<_> = masteries.entries().filter(|&(_, level)| level > 0).collect();
    lowered.sort_unstable();
    if skills.is_empty() && lowered.is_empty() {
        return Err(recall_codes::NOTHING_TO_RESET);
    }
    for level in lowered.iter().flat_map(|&(_, known)| 0..known) {
        refund = refund.checked_add(price(level).unwrap_or(0)).ok_or(REFUSED)?;
    }
    let sp = balance(sp, refund).map_err(|_| REFUSED)?;
    let masteries = lowered.into_iter().map(|(mastery, _)| mastery).collect();
    Ok(Progress::Reset { skills, masteries, refund, sp })
}

fn recall(
    mut requests: MessageReader<PlayerInputEvent<RecallRequest>>,
    mut players: Query<(
        &Client, &Player, &mut PlayerInventory, &GoldPouch, &Health, &Leveled, &SP, &MasteryKnowledge, &mut SkillBook,
        Option<&mut PersistenceCollection<SkillBook>>, Option<&ActiveStatusEffects>,
        (Has<PendingReturnScroll>, Has<PerformingSkill>, Has<ProgressHold>, Has<SkillsReset>, Option<SavedProgress>),
    )>,
    guild: Option<Res<GuildWork>>,
    mut store: checkout::Store,
    mut cmd: Commands,
) {
    for event in requests.read() {
        let entity = event.player;
        let Ok((client, player, mut bag, gold, health, level, sp, masteries, mut skills, unsaved, effects, (returning, casting, held, resetting, progress))) =
            players.get_mut(entity) else { continue };
        let busy = returning || casting || held || resetting || bag.busy() || health.is_dead()
            || player.character.state != SpawningState::Finished
            || guild.as_ref().is_some_and(|work| work.busy(entity));
        let planned = if busy {
            Err(recall_codes::BUSY)
        } else if !recall_scroll(&bag, event.input.slot, level.current_level()) {
            Err(recall_codes::UNAVAILABLE)
        } else if !skills.entries().chain(masteries.entries()).any(|(_, rank)| rank > 0) {
            Err(recall_codes::NOTHING_TO_RESET)
        } else {
            let running: Vec<u32> =
                effects.map_or_else(Vec::new, |e| e.buffs.iter().map(|buff| buff.skill_id).collect());
            plan_reset(
                &skills,
                masteries,
                sp.current(),
                &running,
                crate::agent::chain::is_follow_up,
                |level| WorldData::levels().get_mastery_sp_for_level(level),
                WorldData::skills().iter(),
            )
        };
        let mut draft = Draft::new(&bag, *gold);
        let ready = planned.and_then(|progress| {
            let slot = bag.slot_from_raw(event.input.slot).map_err(|_| recall_codes::UNAVAILABLE)?;
            draft.inventory.take_from_slot(slot, 1).map_err(|_| recall_codes::UNAVAILABLE)?;
            draft.show_rest(slot);
            draft.progress = Some(progress);
            Ok(())
        });
        if let Err(error) = ready {
            client.send(RecallReply::Failure { error });
            continue;
        }
        flush_progress(&mut store.progression, &store.tasks, &store.pool, player, progress, Some(masteries));
        if let Some(mut unsaved) = unsaved {
            flush_skills(&mut store.progression, &store.tasks, &store.pool, player, &mut skills, &mut unsaved);
        }
        store.submit(entity, player, &mut bag, draft, Receipt::Withdrawal(Reply::Reset), client);
        if bag.busy() {
            cmd.entity(entity).try_insert(ProgressHold::new(sp));
        }
    }
}

/// The reset is stored. The client still has to load the character again.
#[derive(Component)]
pub(in crate::game) struct SkillsReset;

/// A hotbar entry that is a skill.
const HOTBAR_SKILL: u8 = b'I';

/// The client has no message for a full reset. `74F8` only makes it drop the skills of its hotbar
/// when it reads the character the next time (00DD9EC0), so the character spawns again in place.
fn load_again(
    mut players: Query<
        (Entity, &Client, &mut Player, &Health, &Position, &mut Visibility, &mut GoalTracker, &mut AgentStateQueue, Option<&mut Hotbar>),
        (With<SkillsReset>, Without<Recovery>),
    >,
    settings: Res<GameConfig>,
    time: Res<Time<Real>>,
    mut cmd: Commands,
) {
    for (entity, client, mut player, health, place, mut view, mut goals, mut queue, hotbar) in &mut players {
        if player.character.state != SpawningState::Finished || health.is_dead() {
            continue;
        }
        if let Some(mut hotbar) = hotbar {
            hotbar.forget(HOTBAR_SKILL);
        }
        cmd.entity(entity).try_remove::<SkillsReset>();
        start_scroll_teleport(
            entity, client, &mut player, &mut view, &mut goals, &mut queue, *place,
            settings.client_timeout.into(), time.elapsed(), &mut cmd,
        );
    }
}

/// Set by the NPC dialogue after it checked the merchant.
#[derive(Component)]
pub(in crate::game) struct WindowWanted;

/// What the client may still show. It aborts if 3204 arrives while the withdrawal window exists
/// (00DCBC30). Only an answer B04B is known to close that window, and only if it finds neither a
/// trade window nor the dialogue to close first (00893940).
#[derive(Component, Default)]
pub(in crate::game) struct ClientWindows {
    trade: bool,
    dialogue: bool,
    withdrawal: bool,
    /// A potion opens the window without a request, so nothing shows whether it is closed.
    had_potion: bool,
}

impl ClientWindows {
    fn may_open(&self) -> bool {
        !self.withdrawal && !self.had_potion
    }

    fn open(&mut self) {
        (self.dialogue, self.withdrawal) = (false, true);
    }

    fn close_one(&mut self) {
        let top = [&mut self.trade, &mut self.dialogue, &mut self.withdrawal].into_iter().find(|shown| **shown);
        if let Some(shown) = top {
            *shown = false;
        }
    }

    fn note(cmd: &mut Commands, player: Entity, change: impl FnOnce(&mut Self) + Send + 'static) {
        cmd.entity(player).queue_silenced(move |mut player: EntityWorldMut| {
            let mut windows = player.take::<Self>().unwrap_or_default();
            change(&mut windows);
            player.insert(windows);
        });
    }

    /// B045 showed the menu of an NPC, a gate or a transport.
    pub(in crate::game) fn dialogue_shown(cmd: &mut Commands, player: Entity) {
        Self::note(cmd, player, |windows| windows.dialogue = true);
    }

    /// B046 opened a shop or the storage.
    pub(in crate::game) fn trade_shown(cmd: &mut Commands, player: Entity) {
        Self::note(cmd, player, |windows| windows.trade = true);
    }

    /// B04B was sent for a request of the client.
    pub(in crate::game) fn closed(cmd: &mut Commands, player: Entity) {
        Self::note(cmd, player, Self::close_one);
    }
}

fn note_potions(bags: Query<(Entity, &PlayerInventory), Changed<PlayerInventory>>, mut cmd: Commands) {
    for (entity, bag) in &bags {
        if bag.items().any(|(_, item)| POTIONS.contains(&item.reference.common.ref_id)) {
            ClientWindows::note(&mut cmd, entity, |windows| windows.had_potion = true);
        }
    }
}

fn open_window(
    wanted: Query<(Entity, &Client, &PlayerInventory, Option<&ClientWindows>), With<WindowWanted>>,
    mut cmd: Commands,
) {
    for (entity, client, bag, windows) in &wanted {
        cmd.entity(entity).try_remove::<WindowWanted>();
        let held = bag
            .items()
            .any(|(slot, item)| matches!(slot, MainInventorySlot::Bag(_)) && is_potion(item, QUEST_POTION));
        if held && windows.is_none_or(ClientWindows::may_open) {
            ClientWindows::note(&mut cmd, entity, ClientWindows::open);
            // The request selects withdrawal (0A), but B046 records the active
            // NPC service. The window opened by 3204 sends 704B on close only
            // in a dialogue context (00C56290). Echoing 0A leaves it stuck.
            client.send(NpcTalkResponse::Success { option: silkroad_protocol::world::NPC_OPTION_TALK_START });
            client.send(OpenWithdrawal);
        } else {
            client.send(NpcTalkResponse::Failure { error: 0 });
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::game) enum Reply {
    /// The Scroll of Skill Restore took back everything.
    Reset,
    Skill { skill: u32 },
    Mastery { mastery: u32, level: u8 },
}

impl Reply {
    pub(in crate::game) fn send(self, client: &Client) {
        match self {
            Self::Reset => client.send(RecallReply::Success),
            Self::Skill { skill } => client.send(WithdrawSkillReply::Success { skill }),
            Self::Mastery { mastery, level } => client.send(WithdrawMasteryReply::Success { mastery, level }),
        }
    }

    pub(in crate::game) fn reject(&self, client: &Client) {
        match self {
            Self::Reset => client.send(RecallReply::Failure { error: recall_codes::BUSY }),
            Self::Skill { .. } => client.send(WithdrawSkillReply::Failure { error: codes::UNKNOWN }),
            Self::Mastery { .. } => client.send(WithdrawMasteryReply::Failure { error: codes::UNKNOWN }),
        }
    }
}

#[derive(Clone, Copy)]
enum Ask {
    Skill { id: u32, keep: u8 },
    Mastery { id: u32, keep: u8 },
}

impl Ask {
    fn refuse(self, client: &Client, error: u16) {
        match self {
            Self::Skill { .. } => client.send(WithdrawSkillReply::Failure { error }),
            Self::Mastery { .. } => client.send(WithdrawMasteryReply::Failure { error }),
        }
    }
}

fn handle(
    mut skill_requests: MessageReader<PlayerInputEvent<WithdrawSkillRequest>>,
    mut mastery_requests: MessageReader<PlayerInputEvent<WithdrawMasteryRequest>>,
    mut players: Query<(
        &Client,
        &Player,
        &mut PlayerInventory,
        &GoldPouch,
        &Health,
        &SP,
        &MasteryKnowledge,
        &mut SkillBook,
        &mut PersistenceCollection<SkillBook>,
        Option<&ActiveStatusEffects>,
        (Has<PendingReturnScroll>, Has<PerformingSkill>, Has<ProgressHold>, Option<SavedProgress>),
        (Option<&Position>, Option<&Leveled>),
    )>,
    npcs: Query<(&Position, &NPC)>,
    guild: Option<Res<GuildWork>>,
    mut store: checkout::Store,
    mut cmd: Commands,
) {
    let requests = skill_requests
        .read()
        .map(|e| (e.player, e.input.potion, Ask::Skill { id: e.input.skill, keep: e.input.keep }))
        .chain(
            mastery_requests
                .read()
                .map(|e| (e.player, e.input.potion, Ask::Mastery { id: e.input.mastery, keep: e.input.keep })),
        );
    for (entity, potion, ask) in requests {
        let Ok((client, player, mut bag, gold, health, sp, masteries, mut skills, mut unsaved, effects, (returning, casting, held, progress), (position, level))) =
            players.get_mut(entity)
        else {
            continue;
        };
        // A contribution of this frame has no hold yet.
        let contributing = guild.as_ref().is_some_and(|work| work.busy(entity));
        if contributing || returning || casting || held || bag.busy() || health.is_dead() || player.character.state != SpawningState::Finished {
            ask.refuse(client, codes::UNKNOWN);
            continue;
        }
        let catalog = || WorldData::skills().iter();
        let planned = match ask {
            Ask::Skill { id, keep } => {
                let running: Vec<u32> =
                    effects.map_or_else(Vec::new, |e| e.buffs.iter().map(|buff| buff.skill_id).collect());
                plan_skill(&skills, sp.current(), id, keep, &running, crate::agent::chain::is_follow_up, catalog)
            },
            Ask::Mastery { id, keep } => plan_mastery(
                &skills,
                masteries,
                sp.current(),
                id,
                keep,
                |level| WorldData::levels().get_mastery_sp_for_level(level),
                catalog,
            ),
        };
        let mut draft = Draft::new(&bag, *gold);
        let ready = planned.and_then(|(mut progress, reply, count)| {
            if potion == QUEST_POTION {
                let at_merchant = position.is_some_and(|here| {
                    npcs.iter().any(|(place, npc)| {
                        npc.option_mask & (1 << NPC_MENU_BIT_WITHDRAW_SKILL) != 0
                            && place.gap_to(here) < MAX_TARGET_DISTANCE
                    })
                });
                let level = level.filter(|_| at_merchant).ok_or(codes::UNKNOWN)?.current_level();
                let fee = if level < FEE_LEVEL {
                    0
                } else {
                    let base = *WorldData::gold().range_for_level(level).ok_or(codes::UNKNOWN)?.start();
                    fee(base, &removed_levels(&progress, count, catalog()))
                };
                if draft.gold.amount() < fee {
                    return Err(codes::NOT_ENOUGH_GOLD);
                }
                draft.gold.spend(fee);
                keep_a_fifth(&mut progress);
            }
            take_potions(&mut draft, potion, count)?;
            draft.progress = Some(progress);
            Ok(reply)
        });
        match ready {
            Ok(reply) => {
                flush_progress(&mut store.progression, &store.tasks, &store.pool, player, progress, Some(masteries));
                flush_skills(&mut store.progression, &store.tasks, &store.pool, player, &mut skills, &mut unsaved);
                store.submit(entity, player, &mut bag, draft, Receipt::Withdrawal(reply), client);
                if bag.busy() {
                    cmd.entity(entity).try_insert(ProgressHold::new(sp));
                }
            },
            Err(error) => ask.refuse(client, error),
        }
    }
}

/// The level by which the client prices each removed rank: the mastery level that a skill rank
/// needs, or the mastery level below the removed one. The client takes the second required level
/// of a rank if the first is zero. No skill of the 1.696 data has one.
fn removed_levels<'a>(progress: &Progress, count: u16, catalog: impl Iterator<Item = &'a RefSkillData>) -> Vec<u8> {
    match *progress {
        Progress::Skill { group, from, to, .. } => {
            let mut ranks: Vec<_> = catalog
                .filter(|s| s.group == group && s.level > to && s.level <= from && learnable(s))
                .map(|s| (s.level, s.mastery_level.or(s.second_mastery_level).map_or(0, |level| level.get())))
                .collect();
            ranks.sort_unstable();
            ranks.dedup_by_key(|rank| rank.0);
            ranks.into_iter().map(|rank| rank.1).filter(|&level| level > 0).collect()
        },
        Progress::Mastery { to, .. } => (u16::from(to)..u16::from(to) + count).map_while(|level| level.try_into().ok()).collect(),
        Progress::Reset { .. } | Progress::Recipe { .. } | Progress::RecipeUsed { .. } | Progress::StallDecoration(_) | Progress::Talisman(_) | Progress::Styria(_) | Progress::Event(_) | Progress::Boost(_) | Progress::Stats { .. } | Progress::Berserk { .. } => Vec::new(),
    }
}

/// 00C52A40, with the order of its floating point operations. Each rank is cut to a whole number.
fn fee(base: u32, levels: &[u8]) -> u64 {
    levels
        .iter()
        .map(|&level| ((f64::from(base) / 0.8) * 80.0 * (f64::from(level) / 10.0 + 1.0) + 0.5) as u64)
        .sum()
}

/// The quest potion gives back 80 percent of the points. The lost part is rounded down.
fn keep_a_fifth(progress: &mut Progress) {
    if let Progress::Skill { refund, sp, .. } | Progress::Mastery { refund, sp, .. } = progress {
        let lost = (u64::from(*refund) * 20 / 100) as u32;
        *refund -= lost;
        *sp -= lost;
    }
}

type Plan = Result<(Progress, Reply, u16), u16>;

fn learnable(skill: &RefSkillData) -> bool {
    skill.mastery.is_some() && !super::revival::is_followup(&skill.id)
}

/// The new balance must still fit the stored column.
fn balance(sp: u32, refund: u32) -> Result<u32, u16> {
    sp.checked_add(refund).filter(|&sum| i32::try_from(sum).is_ok()).ok_or(codes::UNKNOWN)
}

fn plan_skill<'a, I: Iterator<Item = &'a RefSkillData>>(
    book: &SkillBook,
    sp: u32,
    id: u32,
    keep: u8,
    running: &[u32],
    is_follow_up: impl Fn(u32) -> bool,
    catalog: impl Fn() -> I,
) -> Plan {
    // Later stages of a chain share group and rank with the learned skill.
    let learnable = |skill: &RefSkillData| learnable(skill) && !is_follow_up(skill.ref_id);
    let current = catalog().find(|s| s.ref_id == id && learnable(s)).ok_or(codes::NOT_LEARNED)?;
    let (group, known) = (current.group, current.level);
    if !book.knows_rank(group, known) || book.knows_rank(group, known.saturating_add(1)) {
        return Err(codes::NOT_LEARNED);
    }
    if keep >= known {
        return Err(codes::INVALID_LEVEL);
    }
    let mut refund = 0u32;
    let mut ranks = 0u16;
    let mut remaining = (keep == 0).then_some(id);
    for skill in catalog().filter(|s| book.knows_rank(s.group, s.level)) {
        if skill.group != group {
            if skill.required_skills.iter().any(|needed| needed.group == group && needed.level > keep) {
                return Err(codes::REQUIRED_BY_ANOTHER_SKILL);
            }
            continue;
        }
        // A running effect would outlive the skill that made it.
        if running.contains(&skill.ref_id) {
            return Err(codes::UNKNOWN);
        }
        if !learnable(skill) {
            continue;
        }
        if skill.level > keep {
            refund = refund.checked_add(skill.sp).ok_or(codes::UNKNOWN)?;
            ranks += 1;
        } else if skill.level == keep {
            remaining = Some(skill.ref_id);
        }
    }
    // One potion per rank. Data with a gap or a double rank has no safe price.
    if ranks != u16::from(known - keep) {
        return Err(codes::UNKNOWN);
    }
    let skill = remaining.ok_or(codes::UNKNOWN)?;
    let progress = Progress::Skill { group, from: known, to: keep, refund, sp: balance(sp, refund)? };
    Ok((progress, Reply::Skill { skill }, ranks))
}

fn plan_mastery<'a, I: Iterator<Item = &'a RefSkillData>>(
    book: &SkillBook,
    masteries: &MasteryKnowledge,
    sp: u32,
    mastery: u32,
    keep: u8,
    price: impl Fn(u8) -> Option<u32>,
    catalog: impl Fn() -> I,
) -> Plan {
    let known = masteries.level_of(mastery).filter(|&level| level > 0).ok_or(codes::NOT_LEARNED)?;
    if keep >= known {
        return Err(codes::INVALID_LEVEL);
    }
    let needed = catalog().any(|skill| {
        skill.mastery.is_some_and(|id| u32::from(id.get()) == mastery)
            && skill.mastery_level.is_some_and(|level| level.get() > keep)
            && book.knows_rank(skill.group, skill.level)
    });
    if needed {
        return Err(codes::REQUIRED_BY_ANOTHER_SKILL);
    }
    // The step from level n to n + 1 costs the price of level n.
    let refund = (keep..known)
        .try_fold(0u32, |sum, level| sum.checked_add(price(level).unwrap_or(0)))
        .ok_or(codes::UNKNOWN)?;
    let progress = Progress::Mastery { mastery, to: keep, refund, sp: balance(sp, refund)? };
    Ok((progress, Reply::Mastery { mastery, level: keep }, u16::from(known - keep)))
}

fn is_potion(item: &Item, wanted: u32) -> bool {
    item.reference.common.ref_id == wanted
        && (POTIONS.contains(&wanted) && item.reference.common.type_id == TypeId(3, 3, 13, 0)
            || wanted == QUEST_POTION && item.reference.common.type_id == TypeId(3, 3, 9, 0))
        && item.reference.common.service
        && !is_used_scroll(item)
}

/// The request names no slot, so the potions come from the first stacks.
fn take_potions(draft: &mut Draft, wanted: u32, count: u16) -> Result<(), u16> {
    let mut stacks: Vec<_> = draft
        .inventory
        .items()
        .filter(|(slot, item)| matches!(slot, MainInventorySlot::Bag(_)) && is_potion(item, wanted))
        .map(|(slot, item)| (slot, item.stack_size()))
        .collect();
    stacks.sort_by_key(|(slot, _)| slot.as_raw());
    let mut left = count;
    for (slot, amount) in stacks {
        let taken = amount.min(left);
        if taken == 0 {
            break;
        }
        draft.inventory.take_from_slot(slot, taken).map_err(|_| codes::UNKNOWN)?;
        left -= taken;
        draft.show_rest(slot);
    }
    if left > 0 {
        return Err(codes::NOT_ENOUGH_POTIONS);
    }
    Ok(())
}
