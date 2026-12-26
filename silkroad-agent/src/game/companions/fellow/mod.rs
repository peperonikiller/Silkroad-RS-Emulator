//! Fellow pets (kind 9): they grow with one model, wear gear, use skills of
//! their own and can be ridden. Runs only with the `fellow_pets` switch.
//! Evidence and local choices are in docs/systems/fellow-pets.md.
pub(super) mod battle;
mod change;
pub(super) mod gear;
pub(crate) mod growth;
mod skills;
pub(super) mod store;
pub(super) mod supplies;
#[cfg(test)]
mod tests;

use super::commands::OwnerItem;
use super::pet::{Pet, PetKeeper};
use super::store::Payment;
use super::world::{apart, Active, FOLLOW_FROM};
use super::{commands, unix_now, world, Kind};
use crate::agent::component::Agent;
use crate::comp::net::Client;
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::GameEntity;
use crate::config::GameConfig;
use crate::input::PlayerInputEvent;
use crate::persistence::ProgressHold;
use bevy::prelude::*;
use growth::Growth;
use rand::RngExt;
use silkroad_data::characterdata::RefCharacterData;
use silkroad_data::itemdata::{RefBiologicalType, RefItemData};
use silkroad_data::skilldata::RefSkillData;
use silkroad_definitions::type_id::TypeId;
use silkroad_game_base::{Inventory, MainInventorySlot};
use silkroad_protocol::companions::{CompanionChange, CompanionUpdate, PetScrollUpdate};
use silkroad_protocol::fellow::{
    EvolutionResult, FellowGrowthRequest, FellowGrowthResponse, FellowRepairRequest, FellowRepairResponse,
    FellowSkillRemoval, FellowSkillSwitch, FellowStats, TransferResult,
};
use silkroad_protocol::inventory::{
    InventoryOperationError, InventoryOperationRequest as Operation, InventoryOperationResponseData as Reply,
    InventoryOperationResult, ItemUseRequest, ItemUseResponse,
};
use silkroad_protocol::mounts::{CompanionResponse, FellowGrowth, COMPANION_SKILL};
use silkroad_protocol::world::{ActiveBuffData, EntityBarUpdateSource, EntityBarsUpdate};
use std::collections::{HashMap, HashSet};
use std::time::Duration;

/// "Cannot summon another of the same type." Local choice: an attack pet and a
/// fellow pet are never out together.
pub(super) const ONE_FIGHTER: u16 = 0x18a9;
const LEVEL_TOO_HIGH: u16 = 0x18a5;
/// The pause between two summons, 30 seconds in the text of the client.
const TIRED: u16 = 0x18ac;
const REST: i64 = 30;

// Error group 0x0C.
const NO_ACTIVE_PET: u16 = 0x4406;
const CANNOT_CONTROL: u16 = 0x4407;
const TOO_FAR: u16 = 0x4408;
const RIDDEN: u16 = 0x4417;
const CANNOT_FIND_SKILL: u16 = 0x4418;
const NO_GROWTH_PET: u16 = 0x4426;
const NO_FELLOW: u16 = 0x4427;
const WRONG_STATE: u16 = 0x4428;
const NOT_ENOUGH_GOLD: u16 = 0x4429;
const LEVEL_NOT_HIGHER: u16 = 0x442a;
const TOO_HUNGRY: u16 = 0x442b;

const OWN_SKILLS: u8 = 6;
const FIRST_BOOK: u8 = 8;
const SLOTS: u8 = 14;
/// Local choice: a new pet uses its own six skills by itself.
const FIRST_SWITCHES: u32 = 0x3F;

/// What a fellow pet has beside a common pet. Stored in `character_fellows`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Fellow {
    pub level: u8,
    pub satiety: u32,
    pub stored_sp: u32,
    /// Skill experience below a whole point.
    pub sp_rest: u16,
    pub auto_skills: u32,
    /// Unix seconds. Until then it does not get hungry.
    pub full_until: i64,
    /// Unix seconds. Before that it cannot be called again. Not stored.
    pub rested_at: i64,
    /// Hits given and taken since its gear lost a point. Not stored.
    pub worn: [u8; 2],
}

impl Fellow {
    pub fn new(model: &RefCharacterData) -> Self {
        Self {
            level: 1,
            satiety: Growth::of(model).satiety,
            stored_sp: 0,
            sp_rest: 0,
            auto_skills: FIRST_SWITCHES,
            full_until: 0,
            rested_at: 0,
            worn: [0; 2],
        }
    }

    pub fn shown(&self) -> FellowGrowth {
        FellowGrowth { sp_remainder: self.sp_rest, stored_sp: self.stored_sp, auto_skills: self.auto_skills }
    }

    fn uses_alone(&self, place: u8) -> bool {
        self.auto_skills & (1 << place) != 0
    }
}

/// Damage that the pet takes for its master: `lkdr` with a mask of 4 for
/// physical and 8 for magical damage, a percentage and a number of hits.
struct Guard {
    token: u32,
    magical: bool,
    percent: u32,
    left: u32,
}

/// The state of a fellow pet in the world. Nothing of it is stored.
#[derive(Default)]
pub(super) struct Live {
    /// Walking and running speed with its saddle.
    saddle: Option<[f32; 2]>,
    pub ridden: bool,
    /// The skill that the owner chose for the next hit.
    order: Option<&'static RefSkillData>,
    /// When each skill can be used again.
    ready: HashMap<u32, Duration>,
    busy_until: Duration,
    next_look: Duration,
    /// Only its own buffs. Its bad states are in `Body`.
    status: ActiveStatusEffects,
    guard: Option<Guard>,
    /// Experience, skill experience and their source.
    earned: Vec<(u64, u64, u32)>,
    since_meal: Duration,
    since_save: Duration,
    unsaved: bool,
    shown: Option<FellowStats>,
}

impl Live {
    pub fn new(pet: &Pet) -> Self {
        Self { saddle: gear::saddle(pet), ..Self::default() }
    }

    /// The window is open, so the client can take the combat values.
    pub fn opened(&mut self, client: &Client, uid: u32, pet: &Pet) {
        if pet.fellow.is_some() {
            self.shown = None;
            self.tell_values(client, uid, pet);
        }
    }

    fn tell_values(&mut self, client: &Client, uid: u32, pet: &Pet) {
        let values = growth::shown(pet, uid, &growth::stats(pet, &self.status.aggregate_modifiers()));
        if self.shown != Some(values) {
            client.send(values);
            self.shown = Some(values);
        }
    }

    pub fn shown_buffs(&self) -> Vec<ActiveBuffData> {
        self.status.buffs.iter().map(|buff| ActiveBuffData::new(buff.skill_id, buff.token).owned(true)).collect()
    }
}

impl Active {
    /// Its owner can ride it while it wears a saddle. See `Companions::rideable`.
    #[cfg(feature = "riding-horses")]
    pub(super) fn saddled(&self, boarding: Option<&Position>) -> Option<(GameEntity, GameEntity, Agent, u32, &HashSet<Entity>)> {
        let [walk, run] = self.fellow.saddle?;
        let near = |place: &Position| apart(&self.position, place) <= FOLLOW_FROM && !self.body.rooted();
        if self.hidden || self.ending || boarding.is_some_and(|place| !near(place) || self.fight.prey.is_some()) {
            return None;
        }
        let speeds = Agent {
            base_run_speed: run, base_walk_speed: walk, running_speed: run, walking_speed: walk, berserk_speed: run,
        };
        Some((self.owner, self.object, speeds, 1, &self.viewers))
    }
}

pub(super) fn install(app: &mut App) {
    let enabled = |settings: Res<GameConfig>| settings.systems.companions && settings.systems.fellow_pets;
    app.add_message::<PlayerInputEvent<FellowSkillSwitch>>()
        .add_message::<PlayerInputEvent<FellowSkillRemoval>>()
        .add_message::<PlayerInputEvent<FellowGrowthRequest>>()
        .add_message::<PlayerInputEvent<FellowRepairRequest>>()
        .add_systems(
            Update,
            (supplies::use_items, gear::operations, gear::repairs, change::grow_or_move, change::recall, skills::switches)
                .chain()
                .after(commands::bag_operations)
                .before(world::advance)
                .run_if(enabled),
        )
        .add_systems(
            Update,
            battle::fight.after(world::advance).before(crate::game::damage::handle_damage).run_if(enabled),
        )
        .add_systems(Update, growth::grow.after(crate::game::damage::handle_damage).run_if(enabled));
}

/// Items that only fellow pets use, and the scroll that takes a name away.
pub(super) fn is_supply(reference: &RefItemData) -> bool {
    match reference.common.type_id {
        TypeId(3, 3, 1, 4 | 6 | 9 | 12) => reference.extra_params[0] == 1,
        TypeId(3, 3, 16, 3) => true,
        _ => false,
    }
}

/// Everything that needs the switch.
pub(super) fn concerns(bag: &Inventory, request: &ItemUseRequest) -> bool {
    super::item_in_bag(bag, request.slot)
        .is_some_and(|(_, item)| is_supply(item.reference) || Kind::of_scroll(item.reference) == Some(Kind::Fellow))
}

/// `COS_PET2_ASS_...`: the client compares the same three lines with column 58 of an item.
fn line(model: &RefCharacterData) -> Option<RefBiologicalType> {
    match model.common.id.strip_prefix("COS_PET2_")?.split('_').next()? {
        "ASS" => Some(RefBiologicalType::Pet1),
        "PRO" => Some(RefBiologicalType::Pet2),
        "ENC" => Some(RefBiologicalType::Pet3),
        _ => None,
    }
}

/// It was sent away and has to rest.
pub(super) fn dismissed(keeper: Option<&mut PetKeeper>, pet: Option<u64>) {
    let pet = keeper.zip(pet).and_then(|(keeper, id)| keeper.get_mut(id));
    if let Some(fellow) = pet.and_then(|pet| pet.fellow.as_mut()) {
        fellow.rested_at = unix_now() + REST;
    }
}

/// A number that no pet of this player has.
pub(super) fn fresh_id(keeper: &PetKeeper) -> u64 {
    loop {
        let id = rand::rng().random_range(1..=i64::MAX as u64);
        if keeper.get(id).is_none() && !keeper.unreadable.contains(&id) {
            return id;
        }
    }
}

/// What the client has to hear after a supply was used.
#[derive(Clone, Copy)]
pub(super) enum Told {
    Health,
    Satiety,
    Scroll(MainInventorySlot),
    Name,
}

/// A change that waits for the database. See `commands::Effect`.
pub(super) enum Act {
    Gear(Operation),
    Supply { slot: u8, remaining: u16, type_id: [u8; 4], told: Told },
    /// An attack pet became the pet of this change.
    Evolve { retired: u64, item_slot: u8, scroll_slot: MainInventorySlot },
    /// The pet of this change got the level of the source.
    Transfer { source: Box<Pet>, item_slot: u8, source_slot: MainInventorySlot, target_slot: MainInventorySlot },
    Repair { payment: Option<Payment> },
    /// Stored skill points go to the master.
    Recall { gained: u32, points: u32 },
}

impl Act {
    pub fn moves_gear(&self) -> bool {
        matches!(self, Self::Gear(_))
    }

    pub fn payment(&self) -> Option<Payment> {
        match self {
            Self::Repair { payment } => *payment,
            _ => None,
        }
    }

    pub fn also(&self, character: u32) -> store::Also {
        match self {
            Self::Evolve { retired, .. } => store::Also { retired: Some(*retired), ..Default::default() },
            Self::Transfer { source, .. } => store::Also::other(character, source),
            Self::Recall { points, .. } => store::Also { points: Some(*points), ..Default::default() },
            _ => store::Also::default(),
        }
    }

    /// Stored. `pet` is in the keeper already, `shown` is its world ID.
    pub fn settled(&self, owner: &mut OwnerItem, active: Option<&mut Active>, pet: &Pet, shown: Option<u32>) {
        let active = active.filter(|active| active.pet == pet.id);
        let client = owner.client;
        match self {
            Self::Gear(operation) => {
                if let Some(active) = active {
                    active.fellow.saddle = gear::saddle(pet);
                }
                let Some(uid) = shown else { return };
                let reply = match *operation {
                    Operation::EquipFellow { inventory_slot, pet_slot, .. } => {
                        Reply::EquipFellow { pet: uid, inventory_slot, pet_slot }
                    },
                    Operation::UnequipFellow { pet_slot, inventory_slot, .. } => {
                        Reply::UnequipFellow { pet: uid, pet_slot, inventory_slot }
                    },
                    _ => return,
                };
                client.send(InventoryOperationResult::Success(reply));
            },
            Self::Supply { slot, remaining, type_id, told } => {
                client.send(ItemUseResponse::Success { slot: *slot, remaining_amount: *remaining, type_id: *type_id });
                if let Told::Scroll(scroll) = told {
                    client.send(PetScrollUpdate::new((*scroll).into(), &pet.resting_state()));
                }
                let Some(companion) = shown else { return };
                match told {
                    Told::Health => {
                        client.send(EntityBarsUpdate::hp(companion, EntityBarUpdateSource::Potion, pet.hp));
                    },
                    Told::Satiety => {
                        let satiety = pet.fellow.as_ref().map_or(0, |fellow| fellow.satiety);
                        client.send(CompanionUpdate { companion, change: CompanionChange::Hunger(satiety) });
                    },
                    Told::Name => {
                        client.send(CompanionUpdate { companion, change: CompanionChange::Renamed(pet.name.clone()) });
                    },
                    Told::Scroll(_) => {},
                }
            },
            Self::Evolve { retired, item_slot, scroll_slot } => {
                if let Some(keeper) = owner.keeper.as_deref_mut() {
                    keeper.retire(*retired);
                }
                let slot = u8::from(*scroll_slot);
                client.send(FellowGrowthResponse::Evolution {
                    result: EvolutionResult::Done {
                        unused: 0, gold: owner.gold.amount(), item_slot: *item_slot, scroll_slot: slot,
                        scroll: pet.scroll_ref, model: pet.model.common.ref_id,
                    },
                });
                client.send(PetScrollUpdate::new(slot, &pet.resting_state()));
            },
            Self::Transfer { source, item_slot, source_slot, target_slot } => {
                if let Some(keeper) = owner.keeper.as_deref_mut() {
                    keeper.put(Pet::clone(source));
                }
                let (from, to) = (u8::from(*source_slot), u8::from(*target_slot));
                client.send(FellowGrowthResponse::Transfer {
                    result: TransferResult::Done {
                        unused: 0, gold: owner.gold.amount(), level: pet.level(),
                        item_slot: *item_slot, source_slot: from, target_slot: to,
                    },
                });
                client.send(PetScrollUpdate::new(from, &source.resting_state()));
                client.send(PetScrollUpdate::new(to, &pet.resting_state()));
            },
            Self::Repair { payment } => {
                if let Some(payment) = payment {
                    *owner.gold = crate::comp::gold::GoldPouch::new(payment.after);
                }
                if let Some(companion) = shown {
                    client.send(CompanionUpdate { companion, change: gear::slots(pet) });
                }
                client.send(FellowRepairResponse::Success);
            },
            Self::Recall { gained, .. } => {
                if let Some(points) = &mut owner.points {
                    points.gain(*gained);
                }
                // No message lowers the points in the window, so open it again.
                if let Some(active) = active {
                    active.lost = true;
                }
                if let Some(vehicle) = shown {
                    client.send(CompanionResponse::Success { operation: COMPANION_SKILL, vehicle, item: None });
                }
            },
        }
    }

    pub fn refused(&self, client: &Client) {
        match self {
            Self::Gear(_) => client.send(InventoryOperationResult::Failure(InventoryOperationError::Busy)),
            Self::Supply { .. } => client.send(ItemUseResponse::Failure { error_code: super::BUSY }),
            Self::Evolve { .. } => client.send(change::no_evolution(WRONG_STATE)),
            Self::Transfer { .. } => client.send(change::no_transfer(WRONG_STATE)),
            Self::Repair { .. } => client.send(FellowRepairResponse::Failure { reason: CANNOT_CONTROL }),
            // The world ID may have changed. A later try tells more.
            Self::Recall { .. } => {},
        }
    }
}

/// Points of the player that another transaction works with.
pub(super) type Held = Has<ProgressHold>;
