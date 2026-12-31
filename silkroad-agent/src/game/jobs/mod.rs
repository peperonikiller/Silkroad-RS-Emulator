//! Hunter and thief: alias, promotion, leaving, and the outfit that hides a
//! character behind its alias. The job itself is chosen on the character list
//! (login/jobs.rs). See docs/systems/jobs.md.
mod commands;
mod transition;
pub(crate) use transition::ChangingOutfit;
mod kills;
mod runs;
pub(crate) mod caravans;
pub(crate) use runs::{rates, Rates};
pub(crate) mod merchants;
mod progress;
pub(crate) mod robbery;
pub(crate) mod sack;
mod store;
pub(crate) mod gear;
pub(in crate::game) mod tickets;
#[cfg(test)]
mod dress_tests;
#[cfg(test)]
mod gear_tests;
#[cfg(test)]
pub(super) mod tests;

pub(crate) use progress::{for_goods, for_quest, Gain};

/// Local rule for an opposing, loaded transport. Use the same cap as a sale.
pub(crate) fn for_transport(career: &Career, character_level: u8) -> Option<Gain> {
    TABLES.get()?.grow(career, 80, character_level)
}
pub(crate) use robbery::BUYER_OF_STOLEN_GOODS;
pub(crate) use store::load;

use crate::comp::inventory::PlayerInventory;
use crate::comp::player::Player;
use crate::comp::visibility::Visibility;
use crate::config::GameConfig;
use crate::game::party::Parties;
use crate::input::PlayerInputEvent;
use bevy::ecs::query::QueryData;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use pk2_sync::sync::Pk2;
use silkroad_data::FileError;
use silkroad_definitions::inventory::EquipmentSlot;
use silkroad_game_base::{Inventory, MainInventorySlot};
use silkroad_protocol::inventory::InventoryOperationError as Error;
use silkroad_protocol::jobs::JobRequest;
use silkroad_protocol::spawn::{job_outfit, JobInformation};
use silkroad_protocol::world::JobType;
use std::collections::HashMap;
use std::io::{Read, Seek};
use std::sync::OnceLock;
use std::time::Duration;

/// The client names this pause itself.
const OUTFIT_PAUSE: Duration = Duration::from_secs(10 * 60);
const OUTFIT: MainInventorySlot = MainInventorySlot::Equipment(EquipmentSlot::Special);

/// 00D16A90 shows the job menu for these options, if the player has that job.
const HUNTER_OPTION: u64 = 1 << 0x14;
const THIEF_OPTION: u64 = 1 << 0x13;

pub(crate) fn install(app: &mut App) {
    if let Some(config) = app.world().get_resource::<GameConfig>() {
        let _ = runs::RATES.set(config.caravans);
    }
    caravans::install(app);
    let enabled = |settings: Res<GameConfig>| settings.systems.jobs;
    tickets::install(app);
    app.init_resource::<sack::Pending>()
        .add_systems(Update, transition::advance.before(super::inventory::checkout::finish))
        .add_systems(Update, (sack::settle, sack::release).chain())
        .add_systems(PostUpdate, sack::fall.run_if(robbery_enabled))
        .init_resource::<kills::Rewards>()
        .add_message::<crate::event::EntityDeath>()
        .add_systems(PostUpdate, (
            kills::credit.run_if(|cfg: Res<GameConfig>| cfg.systems.jobs && cfg.systems.job_progress && cfg.systems.job_robbery),
            kills::flush,
        ).chain())
        .init_resource::<commands::Pending>()
        .add_message::<PlayerInputEvent<JobRequest>>()
        .add_systems(
            Update,
            (commands::settle, commands::requests)
                .chain()
                .before(super::inventory::handle_inventory_input)
                .run_if(enabled),
        )
        .add_systems(
            Update,
            robbery::take_sides.before(super::action::handle_action).run_if(enabled).run_if(robbery_enabled),
        )
        .add_systems(
            PostUpdate,
            show_changed_dress.before(super::visibility::player_visibility_update).run_if(enabled),
        );
}

pub(crate) fn robbery_enabled(settings: Res<GameConfig>) -> bool {
    settings.systems.jobs && settings.systems.job_robbery
}

/// Traders and union presidents show the job menu (00D1C8DC, 00D1C8F7).
/// The exchange options also cover storage keepers.
pub(crate) fn npc_options(code: &str) -> u64 {
    let career = if code.ends_with("_COMMERCE1") || code == "NPC_SD_M_AREA_HUNTER" {
        HUNTER_OPTION
    } else if code.ends_with("_COMMERCE2") || code == "NPC_SD_T_AREA_THIEF" || code == "NPC_TD_THIEF_BUY" {
        THIEF_OPTION
    } else {
        0
    };
    career | tickets::menu(code)
}

fn option_of(job: i16) -> u64 {
    match job_type(job) {
        JobType::Hunter => HUNTER_OPTION,
        JobType::Thief => THIEF_OPTION,
        JobType::None => 0,
    }
}

pub(crate) fn job_type(job: i16) -> JobType {
    match job {
        1 => JobType::Hunter,
        2 => JobType::Thief,
        _ => JobType::None,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Promotion {
    gold: u64,
    items: Vec<(String, u16)>,
}

#[derive(Default)]
struct Tables {
    /// Rank that each job level asks for, starting at level 1.
    ranks: Vec<u8>,
    /// Experience that leads from each job level to the next one.
    needs: Vec<u64>,
    promotions: HashMap<u8, Promotion>,
}

static TABLES: OnceLock<Tables> = OnceLock::new();

pub(crate) fn load_tables(media: &Pk2<impl Read + Seek>) -> Result<(), FileError> {
    use super::alchemy::stones::catalog::table;
    let tables = Tables::parse(
        &table(media, "tradeconflict_joblevel.txt")?,
        &table(media, "tradeconflict_promotion.txt")?,
    );
    let _ = TABLES.set(tables);
    Ok(())
}

impl Tables {
    fn parse(levels: &str, promotions: &str) -> Self {
        let mut tables = Self::default();
        for line in levels.lines() {
            let row: Vec<_> = line.split('\t').map(str::trim).collect();
            // Stop at a gap, so that no level can get the rank of another.
            let &[level, need, rank, ..] = row.as_slice() else { break };
            match (level.parse::<usize>(), need.parse(), rank.parse()) {
                (Ok(level), Ok(need), Ok(rank)) if level == tables.ranks.len() + 1 => {
                    tables.ranks.push(rank);
                    tables.needs.push(need);
                },
                _ => break,
            }
        }
        for line in promotions.lines() {
            let row: Vec<_> = line.split('\t').map(str::trim).collect();
            let &[rank, kind, value, ref rest @ ..] = row.as_slice() else { continue };
            let Ok(rank) = rank.parse() else { continue };
            let promotion: &mut Promotion = tables.promotions.entry(rank).or_default();
            match (kind, value.parse(), rest.first().map(|count| count.parse())) {
                ("1", Ok(gold), _) => promotion.gold = gold,
                ("2", _, Some(Ok(count))) => promotion.items.push((value.to_owned(), count)),
                // An unknown cost makes this promotion impossible, not cheaper.
                _ => promotion.gold = u64::MAX,
            }
        }
        tables
    }

    /// The next rank and its cost, if the job level already asks for it.
    fn next(&self, level: u8, rank: u8) -> Option<(u8, &Promotion)> {
        let wanted = *self.ranks.get(usize::from(level).checked_sub(1)?)?;
        let next = rank.checked_add(1).filter(|next| *next <= wanted)?;
        Some((next, self.promotions.get(&next)?))
    }
}

/// What the character has reached in its job. Present only while the system is
/// on and the stored values could be read.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub(crate) struct Career {
    pub(super) alias: Option<String>,
    pub(in crate::game) boxes: u16,
    pub(crate) target_trade: bool,
    level: u8,
    exp: u64,
    rank: u8,
    /// When the outfit was taken off. Not kept over a new login.
    undressed: Option<Duration>,
    /// Only a session that explicitly opts into the legacy cart catalogs
    /// may substitute a shop model for the real NPC.
    pub(super) classic_shops: bool,
    /// Only the specialty seller and fence need a cart catalog during a run.
    pub(super) cargo_shops: bool,
    /// The outfit that nearby players know about.
    shown: Option<JobType>,
}

impl Default for Career {
    fn default() -> Self {
        Self { alias: None, boxes: 0, target_trade: false, level: 1, exp: 0, rank: 0, undressed: None, classic_shops: false, cargo_shops: false, shown: None }
    }
}

impl Career {
    pub(crate) fn level(&self) -> u8 {
        self.level
    }

    /// The outfit that the player is seen in.
    pub(crate) fn worn(&self) -> Option<JobType> {
        self.shown
    }

    #[cfg(test)]
    pub(crate) fn wear_for_test(&mut self, outfit: Option<JobType>) {
        self.shown = outfit;
    }

    pub(crate) fn information(career: Option<&Self>, job: i16) -> JobInformation {
        let Some(career) = career.filter(|_| job_type(job) != JobType::None) else { return JobInformation::empty() };
        JobInformation {
            job_name: career.alias.clone().unwrap_or_default(),
            job_type: job_type(job),
            job_level: career.level,
            job_exp: career.exp,
            job_rank: career.rank,
            ..JobInformation::empty()
        }
    }

    /// Whether the outfit slot may change like this.
    fn may_dress(
        &self, job: i16, bag: &Inventory, source: MainInventorySlot, target: MainInventorySlot, scene: Scene,
    ) -> Result<(), Error> {
        let kind = |slot| bag.get_item_at(slot).filter(|item| is_job_gear(item.reference));
        let (worn, incoming) = match (source, target) {
            (OUTFIT, other) | (other, OUTFIT) => (kind(OUTFIT), kind(other)),
            _ => return Ok(()),
        };
        if worn.is_none() && incoming.is_none() {
            return Ok(());
        }
        if !scene.town {
            return Err(Error::OutfitOnlyInTown);
        }
        if scene.party {
            return Err(Error::OutfitInParty);
        }
        if scene.transport || self.target_trade {
            return Err(Error::OutfitWithTransport);
        }
        if scene.riding {
            return Err(Error::Busy);
        }
        let Some(incoming) = incoming else {
            // The text forbids only taking it off.
            return if scene.fought { Err(Error::OutfitAfterFight) } else { Ok(()) };
        };
        if worn.is_some() {
            return Err(Error::OutfitWorn);
        }
        if job_outfit(&incoming.reference.common.type_id).is_none_or(|wanted| wanted != job_type(job)) {
            return Err(Error::OutfitNotAllowed);
        }
        if self.alias.is_none() {
            return Err(Error::OutfitNeedsAlias);
        }
        if self.undressed.is_some_and(|since| scene.now.saturating_sub(since) < OUTFIT_PAUSE) {
            return Err(Error::OutfitPause);
        }
        Ok(())
    }
}

/// Outfits of all jobs, including the ones of the former traders.
fn is_job_gear(reference: &silkroad_data::itemdata::RefItemData) -> bool {
    matches!(reference.common.type_id, silkroad_definitions::type_id::TypeId(3, 1, 7, 1..=3 | 6 | 7))
}

#[derive(Clone, Copy)]
struct Scene {
    town: bool,
    party: bool,
    riding: bool,
    transport: bool,
    fought: bool,
    now: Duration,
}

/// Lets the inventory system ask whether the outfit may change.
#[derive(SystemParam)]
pub(crate) struct Wardrobe<'w, 's> {
    changing: Query<'w, 's, (Entity, &'static ChangingOutfit)>,
    careers: Query<'w, 's, &'static Career>,
    parties: Res<'w, Parties>,
    #[cfg(feature = "riding-horses")]
    rides: Res<'w, super::mounts::Rides>,
    keepers: Query<'w, 's, &'static super::companions::PetKeeper>,
    rooms: Query<'w, 's, (), With<super::guild_storage::GuildStorage>>,
    settings: Res<'w, crate::config::GameConfig>,
    time: Res<'w, Time<Real>>,
    fights: super::logout::Fights<'w>,
}

impl Career {
    pub(crate) fn shop_enabled(&self, npc: u32) -> bool {
        self.classic_shops || (self.cargo_shops && merchants::additional_shop(npc, true))
    }

    pub(crate) fn alias(&self) -> Option<&str> {
        self.alias.as_deref()
    }

    pub(crate) fn rename(&mut self, alias: String) {
        self.alias = Some(alias);
    }
}

impl Wardrobe<'_, '_> {
    pub(crate) fn completed_countdowns(&self) -> Vec<PlayerInputEvent<silkroad_protocol::inventory::InventoryOperation>> {
        self.changing.iter().filter_map(|(entity, change)| change.completed(entity)).collect()
    }

    pub(crate) fn career(&self, entity: Entity) -> Option<&Career> {
        self.careers.get(entity).ok()
    }

    pub(crate) fn active(&self, entity: Entity) -> bool {
        self.settings.systems.jobs && self.careers.contains(entity)
    }

    /// Whether transports and their goods can be bought.
    pub(crate) fn shop(&self, entity: Entity, bag: &Inventory, npc: u32) -> u32 {
        if self.companions() && self.careers.get(entity).is_ok_and(|career| career.shop_enabled(npc)) {
            merchants::catalog(npc, side_of(bag), self.settings.systems.job_robbery)
        } else {
            npc
        }
    }

    pub(crate) fn companions(&self) -> bool {
        self.settings.systems.companions
    }

    pub(crate) fn check(
        &mut self, entity: Entity, player: &Player, bag: &Inventory, town: bool,
        source: MainInventorySlot, target: MainInventorySlot,
    ) -> Result<(), Error> {
        let Ok(career) = self.careers.get(entity) else { return Ok(()) };
        // An outfit may not use the guild storage, so it cannot be put on there.
        if self.rooms.contains(entity) && [source, target].contains(&OUTFIT) {
            return Err(Error::Busy);
        }
        #[cfg(feature = "riding-horses")]
        let riding = self.rides.mounted(entity);
        #[cfg(not(feature = "riding-horses"))]
        let riding = false;
        let transport = self.keepers.get(entity).is_ok_and(super::companions::PetKeeper::leads_transport);
        let fought = self.fights.recent(entity);
        let scene = Scene { town, party: self.parties.members(entity).is_some(), riding, transport, fought, now: self.time.elapsed() };
        career.may_dress(player.user.job, bag, source, target, scene)?;
        Ok(())
    }
}

pub(crate) fn side_of(bag: &Inventory) -> Option<JobType> {
    job_outfit(&bag.get_item_at(OUTFIT)?.reference.common.type_id)
}

/// The side that a player openly plays for. None without an outfit, and for
/// everybody while the system is off.
#[derive(QueryData)]
pub(crate) struct Dress {
    career: Option<&'static Career>,
    bag: Option<&'static PlayerInventory>,
}

impl DressItem<'_, '_> {
    pub(crate) fn shop_side(&self, npc: u32) -> Option<JobType> {
        self.career.filter(|career| career.shop_enabled(npc)).and_then(|_| self.side())
    }

    pub(crate) fn side(&self) -> Option<JobType> {
        self.career.and(self.bag).and_then(|bag| side_of(bag))
    }

    pub(crate) fn public_name(&self, name: &str) -> String {
        public_name(name, self.alias())
    }

    /// The unadorned alias for the job record.
    pub(crate) fn alias(&self) -> Option<&str> {
        self.side().and(self.career?.alias.as_deref())
    }
}

pub(crate) fn public_name(name: &str, alias: Option<&str>) -> String {
    match alias.filter(|s| !s.is_empty()) {
        Some(alias) => format!("*{}", alias.trim_start_matches('*')),
        None => name.to_owned(),
    }
}

/// Players of different sides cannot join each other.
#[derive(SystemParam)]
pub(crate) struct Sides<'w, 's>(Query<'w, 's, Dress>);

impl Sides<'_, '_> {
    pub(crate) fn same(&self, one: Entity, other: Entity) -> bool {
        let side = |player| self.0.get(player).ok().and_then(|dress| dress.side());
        side(one) == side(other)
    }

    pub(crate) fn dressed(&self, player: Entity) -> bool {
        self.0.get(player).is_ok_and(|dress| dress.side().is_some())
    }
}

#[derive(Component)]
pub(crate) struct ShopMode(pub bool);

/// Other clients read name and guild only when a character appears. Let it
/// disappear for them now. The next frame shows it again in its new dress.
pub(super) fn show_changed_dress(
    mut players: Query<(Entity, &PlayerInventory, &mut Career, Option<&ShopMode>, Option<&super::companions::PetKeeper>)>,
    mut viewers: Query<&mut Visibility>,
    mut commands: Commands,
    npcs: Query<(), With<crate::comp::npc::NPC>>,
    settings: Option<Res<GameConfig>>,
) {
    for (entity, bag, mut career, request, keeper) in &mut players {
        let side = side_of(bag);
        let changed_dress = career.shown != side;
        let prior = (career.shown, career.classic_shops, career.cargo_shops);
        if let Some(mode) = request {
            commands.entity(entity).try_remove::<ShopMode>();
            career.classic_shops = mode.0;
        }
        let cargo = side.is_some() && !career.target_trade && keeper.is_some_and(|k| k.leads_transport());
        if prior == (side, career.classic_shops, cargo) {
            continue;
        }
        career.shown = side;
        career.cargo_shops = cargo;
        if let Some(config) = settings.as_ref().filter(|c| c.systems.companions) {
            // The same client tab/slot may now name a different product.
            commands.entity(entity).remove::<(super::target::OpenShop, super::target::ShopTransition)>();
            if let Ok(mut view) = viewers.get_mut(entity) {
                let changed: Vec<_> = view.entities_in_radius.iter().copied()
                    .filter(|r| {
                        if !npcs.contains(r.0) { return false; }
                        let id = r.1.ref_id;
                        let before = prior.0.filter(|_| prior.1 || (prior.2 && merchants::additional_shop(id, true)));
                        let after = side.filter(|_| career.shop_enabled(id));
                        let model = |job| merchants::catalog(id, job, config.systems.job_robbery);
                        model(before) != model(after)
                    })
                    .collect();
                for entry in changed {
                    if view.added_entities.iter().any(|added| added.0 == entry.0) {
                        continue;
                    }
                    view.entities_in_radius.remove(&entry);
                    view.removed_entities.push(entry);
                }
            }
        }
        if !changed_dress {
            continue;
        }
        for mut viewer in &mut viewers {
            let Some(known) = viewer.entities_in_radius.iter().find(|known| known.0 == entity).copied() else {
                continue;
            };
            viewer.entities_in_radius.remove(&known);
            // A viewer that has not been told about the character yet only
            // needs the new appearance.
            let before = viewer.added_entities.len();
            viewer.added_entities.retain(|added| added.0 != entity);
            if viewer.added_entities.len() == before {
                viewer.removed_entities.push(known);
            }
        }
    }
}

/// Puts a job outfit of this kind on a player with the alias Al.
#[cfg(test)]
pub(crate) fn dress_for_test(world: &mut World, player: Entity, kind: u8) {
    use super::companions::tests::item;
    let outfit = item(60 + u32::from(kind), silkroad_definitions::type_id::TypeId(3, 1, 7, kind), 1);
    let mut bag = world.get_mut::<PlayerInventory>(player).unwrap();
    bag.set_item(OUTFIT, outfit).unwrap();
    world.entity_mut(player).insert(Career { alias: Some("Al".into()), ..Career::default() });
}
