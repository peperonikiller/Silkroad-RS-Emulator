//! Trade inventory in 1.696. Its only content is identical specialty boxes.
//! Pack from slot zero, keeping one count independent of equipment and pets.
use super::{job_type, Career, Error, JobType, Player, PlayerInventory};
use crate::comp::{drop::Drop, net::Client, skill::SkillBook};
use crate::comp::{pos::Position, GameEntity, Health};
use crate::event::{ClientDisconnectedEvent, EntityDeath};
use crate::ext::DbPool;
use crate::game::drop::SpawnDrop;
use crate::persistence::{retry_rolled_back, ProgressionWrites};
use crate::tasks::TaskCreator;
use crate::game::recovery::Recovery;
use crate::persistence::{BalanceWrite, HeldForReload, WriteOutcome};
use crate::world::WorldData;
use bevy::prelude::*;
use silkroad_data::skilldata::SkillParam;
use silkroad_game_base::{Item, ItemTypeData, SpawningState};
use silkroad_protocol::inventory::{
    BagContent, ExpendableItemContentData, InventoryItemData, InventoryOperationResponseData as Reply,
    InventoryOperationResult as ResultPacket, ItemContentData, ItemInfo, RentInfo,
};
use tokio::sync::oneshot::error::TryRecvError;

pub(crate) const SPECIAL_BOX: u32 = 35_024;
pub(crate) const STACK: u16 = 5;
pub(crate) const GROUP: u32 = 985;

/// B533/5 scans the local sack and immediately sends another investment if
/// any box is still visible. Clear committed stacks before acknowledging.
pub(super) fn clear_slots(client: &Client, boxes: u16) {
    for slot in (0..boxes.div_ceil(STACK) as u8).rev() {
        client.send(ResultPacket::Success(Reply::RemoveSpecialty { slot, reason: 0 }));
    }
}

impl Career {
    pub(super) fn capacity(&self, job: i16, mut skills: impl Iterator<Item = (u32, u8)>) -> u8 {
        let Some((_, rank)) = skills.find(|&(group, _)| group == GROUP) else { return 0 };
        Self::sack_slots(job, self.level, rank)
    }

    /// Use the same Media skill parameters for offline grants and the in-game sack.
    pub(crate) fn sack_slots(job: i16, level: u8, rank: u8) -> u8 {
        if job_type(job) == JobType::None || !(1..=4).contains(&rank) {
            return 0;
        }
        let Some(skill) = WorldData::skills().find_id(33_056 + u32::from(rank)) else { return 0 };
        if skill.group != GROUP || skill.level != rank {
            return 0;
        }
        let param = |name: &str| skill.params.iter().find_map(|p| match p {
            SkillParam::Extension { tag, values } if tag == name => values.first().copied(),
            _ => None,
        });
        match (param("jobs"), param("bcnt")) {
            (Some(required), Some(slots @ 1..=24)) if (1..=u32::from(level)).contains(&required) => slots as u8,
            _ => 0,
        }
    }

    pub(crate) fn specialty_bag(&self, job: i16, skills: impl Iterator<Item = (u32, u8)>) -> BagContent {
        let slots = self.capacity(job, skills);
        if slots == 0 {
            return BagContent::empty();
        }
        // A reset can leave more boxes saved than currently accessible.
        let visible = self.boxes.min(u16::from(slots) * STACK);
        let items = (0..visible.div_ceil(STACK) as u8)
            .map(|slot| InventoryItemData::new(slot, RentInfo::Empty, content(slot, visible)))
            .collect();
        BagContent::new(slots, items)
    }
}

fn content(slot: u8, total: u16) -> ItemContentData {
    let amount = (total - u16::from(slot) * STACK).min(STACK);
    ItemContentData::new_expendable(SPECIAL_BOX, ExpendableItemContentData::new(amount))
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Pickup {
    pub player: Entity,
    pub target: Entity,
    account: i32,
    character: u32,
    job: i16,
    before: u16,
    after: u16,
    lost_on_death: bool,
}

fn added(before: u16, amount: u16, slots: u8) -> Result<u16, Error> {
    if slots == 0 {
        return Err(Error::RequiresSpecialtyBag);
    }
    if !(1..=STACK).contains(&amount) {
        return Err(Error::CannotBePicked);
    }
    before.checked_add(amount).filter(|&n| n <= u16::from(slots) * STACK).ok_or(Error::InventoryFull)
}

impl Pickup {
    pub(crate) fn new(
        player: Entity, target: Entity, owner: &Player, learned: Option<(&Career, &SkillBook)>, amount: u16,
    ) -> Result<Self, Error> {
        let (career, book) = learned.ok_or(Error::RequiresSpecialtyBag)?;
        if career.target_trade { return Err(Error::Busy); }
        let job = owner.user.job;
        let after = added(career.boxes, amount, career.capacity(job, book.entries()))?;
        Ok(Self {
            player, target, account: owner.user.id, character: owner.character.id,
            job, before: career.boxes, after, lost_on_death: false,
        })
    }

    pub(crate) async fn save(self, pool: sqlx::PgPool) -> WriteOutcome {
        // Compare the old count so a retry cannot grant the same boxes twice.
        let changed = sqlx::query(
            "UPDATE characters c SET specialty_boxes = $1 FROM user_servers s
             WHERE c.id = $2 AND c.user_id = $3 AND c.specialty_boxes = $4 AND NOT c.job_target_trade
               AND c.user_id = s.user_id AND c.server_id = s.server_id AND s.job = $5 AND c.deletion_end IS NULL",
        )
        .bind(self.after as i16)
        .bind(self.character as i32)
        .bind(self.account)
        .bind(self.before as i16)
        .bind(self.job)
        .execute(&pool)
        .await
        .map(|r| r.rows_affected());
        WriteOutcome::of(changed, self.character, "specialty pickup")
    }

    fn updates(&self) -> impl Iterator<Item = ResultPacket> + '_ {
        (self.before / STACK..self.after.div_ceil(STACK)).map(|index| {
            let slot = index as u8;
            ResultPacket::Success(Reply::PickupSpecialty {
                slot, item: ItemInfo { rent: RentInfo::Empty, content: content(slot, self.after) },
            })
        })
    }
}

#[derive(Resource, Default)]
pub(crate) struct Pending {
    pickups: Vec<(Pickup, BalanceWrite<WriteOutcome, 1>, Option<WriteOutcome>)>,
    deaths: Vec<DeathDrop>,
}

struct DeathDrop {
    player: Entity,
    character: u32,
    origin: Position,
    failed: bool,
    item: Item,
    result: tokio::sync::oneshot::Receiver<Option<i16>>,
}

impl Pending {
    pub(crate) fn dropping(&self, entity: Entity) -> bool {
        self.deaths.iter().any(|d| d.player == entity)
    }

    pub(crate) fn push(&mut self, change: Pickup, result: BalanceWrite<WriteOutcome, 1>) {
        self.pickups.push((change, result, None));
    }
}

// A pickup can have committed just before death without its reply having been
// processed. Join the same account queue and take exactly the stored quantity.
// A stale count or a replay must never clear arbitrary new goods.
async fn empty_sack(pool: sqlx::PgPool, account: i32, character: u32, before: u16, possible: u16) -> Option<i16> {
    let result = retry_rolled_back(|| {
        sqlx::query_scalar::<_, i16>(
            "WITH victim AS (
                 SELECT id, specialty_boxes FROM characters
                 WHERE id = $1 AND user_id = $2 AND deletion_end IS NULL
                   AND specialty_boxes IN ($3, $4) FOR UPDATE
             )
             UPDATE characters c SET specialty_boxes = 0, job_target_trade = false FROM victim v
             WHERE c.id = v.id RETURNING v.specialty_boxes",
        )
        .bind(character as i32)
        .bind(account)
        .bind(before as i16)
        .bind(possible as i16)
        .fetch_optional(&pool)
    }).await;
    match result {
        Ok(count) => count,
        Err(error) => {
            tracing::error!(%error, character, "Failed to clear Trader Sack on death");
            None
        },
    }
}

/// Recorded when the cart is destroyed, before its body disappears.
#[derive(Component)]
pub(crate) struct Wreck(pub Position);

pub(super) fn fall(
    mut events: MessageReader<EntityDeath>,
    wrecks: Query<(Entity, &Wreck)>,
    mut commands: Commands,
    mut players: Query<(&GameEntity, &Player, &Health, &Position, &mut Career, Option<&mut crate::game::companions::PetKeeper>)>,
    mut pending: ResMut<Pending>,
    mut writes: ResMut<ProgressionWrites>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
) {
    let losses = events.read().map(|death| (death.died.0, Some(death.died.1), None))
        .chain(wrecks.iter().map(|(owner, wreck)| (owner, None, Some(wreck.0))));
    for (entity, died, wreck) in losses {
        if wreck.is_some() { commands.entity(entity).remove::<Wreck>(); }
        let Ok((object, player, hp, place, mut career, keeper)) = players.get_mut(entity) else { continue };
        if pending.dropping(entity) || died.is_some_and(|id| *object != id || !hp.is_dead())
            || (wreck.is_some() && !career.target_trade) {continue;}
        let character = player.character.id;
        let pickup = pending.pickups.iter_mut().map(|p| &mut p.0)
            .find(|p| p.player == entity && p.character == character && !p.lost_on_death);
        if career.boxes == 0 && pickup.is_none() {
            continue;
        }
        let Some(reference) = WorldData::items().find_id(SPECIAL_BOX) else {
            tracing::error!("Missing specialty box reference, retaining Trader Sack contents");
            continue;
        };
        let possible = pickup.map(|p| {
            p.lost_on_death = true;
            p.after
        }).unwrap_or(career.boxes);
        // Reserve the contents now so even immediate revival uses an empty
        // 3013 bag. A failed or ambiguous write requires a fresh load.
        if let Some(mut keeper) = keeper {
            keeper.target_trade = false;
        }
        let failed = std::mem::take(&mut career.target_trade);
        let before = std::mem::take(&mut career.boxes);
        let account = player.user.id;
        let result = writes.enqueue(&tasks, account, empty_sack((**pool).clone(), account, character, before, possible));
        pending.deaths.push(DeathDrop {
            player: entity, character, origin: wreck.unwrap_or(*place), failed, result,
            item: Item {
                magic: [0; 11], advanced: 0, sockets: [-1; 3], reference, variance: None,
                type_data: ItemTypeData::Consumable { amount: 1 },
            },
        });
    }
}

pub(super) fn stacks(total: u16) -> impl Iterator<Item = u16> {
    (0..total).step_by(usize::from(STACK)).map(move |start| (total - start).min(STACK))
}

// Keep the death position even after the victim revives or disconnects.
pub(super) fn release(
    mut pending: ResMut<Pending>,
    mut drops: MessageWriter<SpawnDrop>,
    players: Query<&Player>,
    clients: Query<&Client>,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
) {
    pending.deaths.retain_mut(|death| {
        let count = match death.result.try_recv() {
            Err(TryRecvError::Empty) => return true,
            Ok(Some(count)) => count as u16,
            _ => {
                tracing::warn!(character = death.character, "Reload required after Trader Sack death write");
                if players.get(death.player).is_ok_and(|p| p.character.id == death.character) {
                    disconnect.write(ClientDisconnectedEvent(death.player));
                }
                return false;
            },
        };
        if death.failed && players.get(death.player).is_ok_and(|p| p.character.id == death.character) {
            if let Ok(client) = clients.get(death.player) {
                client.send(silkroad_protocol::jobs::JobProgress::TargetFailed);
            }
        }
        for amount in stacks(count) {
            let item = Item { type_data: ItemTypeData::Consumable { amount }, ..death.item };
            let origin = crate::game::companions::raid::scattered(&death.origin);
            drops.write(SpawnDrop {
                fallback_y: death.origin.position().y,
                ..SpawnDrop::new(item, &origin, None)
            });
        }
        tracing::info!(character = death.character, boxes = count, "Trader Sack dropped on death");
        false
    });
}

#[test]
fn death_stacks_are_lossless() {
    for total in 0..=120 {
        let amounts: Vec<_> = stacks(total).collect();
        assert_eq!(amounts.iter().sum::<u16>(), total);
        assert_eq!(amounts.len(), total.div_ceil(STACK) as usize);
        assert!(amounts.iter().all(|n| (1..=STACK).contains(n)));
    }
}

// Keep claims alive across disconnection. Only a definite rejection releases
// the drop. An unacknowledged write forces a fresh load of the saved count.
pub(super) fn settle(
    mut pending: ResMut<Pending>,
    mut players: Query<(&Player, &Client, &mut Career, &mut PlayerInventory, Has<Recovery>)>,
    mut drops: Query<&mut Drop>,
    mut commands: Commands,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
) {
    for (change, mut result, mut outcome) in std::mem::take(&mut pending.pickups) {
        if outcome.is_none() {
            outcome = match result.result.try_recv() {
                Err(TryRecvError::Empty) => None,
                answer => Some(answer.unwrap_or(WriteOutcome::Uncertain)),
            };
        }
        let player = players.get_mut(change.player).ok().filter(|(p, ..)| p.character.id == change.character);
        if outcome.is_none() || player.as_ref().is_some_and(|(p, _, _, _, recovering)| {
            *recovering || p.character.state != SpawningState::Finished
        }) {
            pending.pickups.push((change, result, outcome));
            continue;
        }
        let outcome = outcome.unwrap();
        if let Ok(mut drop) = drops.get_mut(change.target) {
            if outcome == WriteOutcome::Rejected {
                drop.claimed = false;
            } else {
                commands.entity(change.target).despawn();
            }
        }
        let Some((_, client, mut career, mut bag, _)) = player else { continue };
        if outcome == WriteOutcome::Uncertain {
            commands.entity(change.player).try_insert(HeldForReload(result.into_parts().1));
            disconnect.write(ClientDisconnectedEvent(change.player));
            continue;
        }
        bag.quest_pending = false;
        if change.lost_on_death {
            // Recovery already projects an empty sack. A late pickup reply must not refill it.
            continue;
        }
        if outcome == WriteOutcome::Stored {
            career.boxes = change.after;
            for packet in change.updates() {
                client.send(packet);
            }
            tracing::info!(character = change.character, boxes = change.after, "B034 specialty pickup");
        } else {
            client.send(ResultPacket::Failure(Error::CannotBePicked));
        }
    }
}

#[test]
fn sack_addition_is_all_or_nothing() {
    assert!(matches!(added(0, 1, 0), Err(Error::RequiresSpecialtyBag)));
    assert!(matches!(added(39, 2, 8), Err(Error::InventoryFull)));
    assert!(matches!(added(40, 1, 8), Err(Error::InventoryFull)));
    assert!(matches!(added(0, 0, 8), Err(Error::CannotBePicked)));
    assert!(matches!(added(0, 6, 8), Err(Error::CannotBePicked)));
    assert_eq!(added(39, 1, 8).unwrap(), 40);
    assert_eq!(added(115, 5, 24).unwrap(), 120);
}
/// Local rates. The installed help describes hunting out of uniform and
/// raiding the other side's caravan in uniform. Never farm summoned mobs.
fn earns_box(
    loot: &crate::config::LootConfig,
    level: u8,
    monster: u8,
    rarity: silkroad_definitions::rarity::EntityRarity,
    roll: i32,
    chance: i32,
) -> bool {
    level.abs_diff(monster) <= 9 && loot.allows_monster_loot(level, monster, rarity) && roll < chance
}

pub(crate) fn hunting(
    mut deaths: MessageReader<EntityDeath>,
    settings: Res<crate::config::GameConfig>,
    monsters: Query<(&Position, &crate::comp::monster::SpawnedBy, &crate::comp::monster::Monster)>,
    players: Query<(&Player, &crate::comp::exp::Leveled, &Career, &SkillBook, &PlayerInventory)>,
    mut drops: MessageWriter<SpawnDrop>,
) {
    use crate::comp::monster::SpawnedBy;
    use rand::RngExt;
    for death in deaths.read() {
        let Some(killer) = death.killer else {continue};
        let Ok((place, SpawnedBy::Spawner(_), mob)) = monsters.get(death.died.0) else {continue};
        let Ok((player,level,career,skills,bag)) = players.get(killer.0) else {continue};
        if career.target_trade {continue;}
        let rate=super::runs::rates();
        let chance=if super::side_of(bag).is_some() {rate.outfit_drop} else {rate.drop};
        let Some(data) = WorldData::characters().find_id(death.died.1.ref_id) else {continue};
        if !earns_box(
            &settings.loot,
            level.level_before_rewards(),
            data.level,
            mob.rarity,
            rand::rng().random_range(0..100),
            chance,
        )
            || career.boxes >= u16::from(career.capacity(player.user.job, skills.entries())) * STACK {continue;}
        let Some(reference) = WorldData::items().find_id(SPECIAL_BOX) else {continue};
        let item = Item {
            magic: [0;11], advanced: 0, sockets: [-1;3], reference, variance: None,
            type_data: ItemTypeData::Consumable { amount: 1 },
        };
        drops.write(SpawnDrop::new(item,place,Some(killer)));
    }
}

#[test]
fn hunting_box_drop_rate_and_level_window() {
    let loot = crate::config::LootConfig::default();
    for level in 1..=140 {
        let wins = (0..100).filter(|&roll| earns_box(&loot, 60, level, default(), roll, 1)).count();
        assert_eq!(wins, usize::from((54..=69).contains(&level)));
    }
}
