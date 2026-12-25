//! Trade inventory in 1.696. Its only content is identical specialty boxes.
//! Pack from slot zero, keeping one count independent of equipment and pets.
use super::{job_type, Career, Error, JobType, Player, PlayerInventory};
use crate::comp::{drop::Drop, net::Client, skill::SkillBook};
use crate::event::ClientDisconnectedEvent;
use crate::game::recovery::Recovery;
use crate::persistence::{BalanceWrite, HeldForReload, WriteOutcome};
use crate::world::WorldData;
use bevy::prelude::*;
use silkroad_data::skilldata::SkillParam;
use silkroad_game_base::SpawningState;
use silkroad_protocol::inventory::{
    BagContent, ExpendableItemContentData, InventoryItemData, InventoryOperationResponseData as Reply,
    InventoryOperationResult as ResultPacket, ItemContentData, ItemInfo, RentInfo,
};
use tokio::sync::oneshot::error::TryRecvError;

pub(crate) const SPECIAL_BOX: u32 = 35_024;
const STACK: u16 = 5;
const GROUP: u32 = 985;

impl Career {
    fn capacity(&self, job: i16, mut skills: impl Iterator<Item = (u32, u8)>) -> u8 {
        if job_type(job) == JobType::None {
            return 0;
        }
        let Some((_, rank @ 1..=4)) = skills.find(|&(group, _)| group == GROUP) else { return 0 };
        let Some(skill) = WorldData::skills().find_id(33_056 + u32::from(rank)) else { return 0 };
        if skill.group != GROUP || skill.level != rank {
            return 0;
        }
        let param = |name: &str| skill.params.iter().find_map(|p| match p {
            SkillParam::Extension { tag, values } if tag == name => values.first().copied(),
            _ => None,
        });
        match (param("jobs"), param("bcnt")) {
            (Some(required), Some(slots @ 1..=24)) if (1..=u32::from(self.level)).contains(&required) => slots as u8,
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
        let job = owner.user.job;
        let after = added(career.boxes, amount, career.capacity(job, book.entries()))?;
        Ok(Self {
            player, target, account: owner.user.id, character: owner.character.id,
            job, before: career.boxes, after,
        })
    }

    pub(crate) async fn save(self, pool: sqlx::PgPool) -> WriteOutcome {
        // Compare the old count so a retry cannot grant the same boxes twice.
        let changed = sqlx::query(
            "UPDATE characters c SET specialty_boxes = $1 FROM user_servers s
             WHERE c.id = $2 AND c.user_id = $3 AND c.specialty_boxes = $4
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
pub(crate) struct Pending(Vec<(Pickup, BalanceWrite<WriteOutcome, 1>, Option<WriteOutcome>)>);

impl Pending {
    pub(crate) fn push(&mut self, change: Pickup, result: BalanceWrite<WriteOutcome, 1>) {
        self.0.push((change, result, None));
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
    for (change, mut result, mut outcome) in std::mem::take(&mut pending.0) {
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
            pending.0.push((change, result, outcome));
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