//! The Cave of Discipline, a copy that a guild opens in its fortress. `fortress` checks who asks
//! and takes the fee. See docs/systems/fortress-war.md.
use super::data::{Arena, LONGEST_MINUTES};
use super::door::{Door, Refusal};
use crate::agent::component::Agent;
use crate::chat::guild::Directory;
use crate::comp::npc::NpcBundle;
use crate::comp::pos::Position;
use crate::comp::spawner::Spawner;
use crate::config::GameConfig;
use crate::ext::{EntityIdPool, Navmesh, NpcPositionList};
use crate::input::PlayerInputEvent;
use crate::world::monster_data::{nest_key, nest_rules, NestRules};
use crate::world::spawning::{npc_headings, npc_spawn_key};
use crate::world::WorldData;
use bevy::prelude::*;
use cgmath::Vector3;
use serde::Deserialize;
use silkroad_data::characterdata::RefCharacterData;
use silkroad_definitions::{rarity::EntityRarityType, Region};
use silkroad_game_base::{GlobalPosition, Heading, LocalPosition, SpawningState};
use silkroad_protocol::fortress::{codes, FortressNews, Manage, ManageReply, ManageRequest, NPC_MENU_BIT_LEAVE_CAVE};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;

/// gameworlddata.txt, world 61.
pub(super) const MAX_COPIES: usize = 8;
pub(super) const PLAYERS: usize = 30;
/// NPC_SIEGE_DUNGEON_TELEPORT.
pub(super) const EXIT: u32 = 33344;
/// Area fortress_dungeon of refregion.txt.
const REGION: u16 = 0x8011;
/// ENTER_GATE_TARGAET_* of GROUP_SIEGE_DUNGEON in gameworldconfigdata.txt.
const ENTRANCE: Vector3<f32> = Vector3::new(1011., 0., -862.);
/// Local choice, as in a war. A guild change needs a moment to arrive everywhere.
const STRANGER_TIME: Duration = Duration::from_secs(5);

pub(super) static CAVE: Arena = Arena {
    name: "cave-of-discipline", gate: 0, manager: EXIT, party: false, levels: (1, u8::MAX), tomb: None, trial: None, hole: None,
    vault: None, scene: None, shadows: false,
};

/// `[game.dungeons.cave-of-discipline]`.
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "kebab-case", default, deny_unknown_fields)]
pub(crate) struct CaveConfig {
    /// How long a cave stays open.
    pub(crate) minutes: u64,
}

impl Default for CaveConfig {
    /// Local choice. The data has warnings before the end, but not the time itself.
    fn default() -> Self {
        Self { minutes: 120 }
    }
}

/// Whether this region is only there in copies of the cave.
pub(crate) fn in_cave(region: Region) -> bool {
    region.id() == REGION
}

pub(super) fn entrance() -> Position {
    Position::new(LocalPosition(REGION.into(), ENTRANCE).to_global(), Heading::from(0u16))
}

/// What `fortress` asks for, after its own checks.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CaveCall {
    /// The database has counted it.
    Open { player: Entity, fortress: u32, guild: u32 },
    /// `paid` right after the fee was stored.
    Enter { player: Entity, character: u32, fortress: u32, guild: u32, paid: bool },
    /// The guild lost the fortress, or a war begins.
    Close { fortress: u32 },
}

/// The player may enter and has not paid for this cave yet.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CaveFee {
    pub(crate) player: Entity,
    pub(crate) fortress: u32,
}

struct Cave {
    guild: u32,
    copy: u32,
    people: u8,
    /// Characters that need not pay again.
    paid: BTreeSet<u32>,
    strangers: HashMap<Entity, Duration>,
}

#[derive(Resource, Default)]
pub(crate) struct Caves {
    /// None until the map was read, and Some(None) if the cave cannot be opened.
    ground: Option<Option<Arc<Ground>>>,
    open: BTreeMap<u32, Cave>,
}

impl Caves {
    pub(crate) fn ready(&self) -> bool {
        matches!(self.ground, Some(Some(_))) && self.open.len() < MAX_COPIES
    }

    /// Fortress and guild of each open cave.
    pub(crate) fn open(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        self.open.iter().map(|(&fortress, cave)| (fortress, cave.guild))
    }

    /// People inside, while the cave of this guild is open, and whether this character has paid.
    pub(crate) fn window(&self, fortress: u32, guild: Option<u32>, character: u32) -> (Option<u8>, bool) {
        let cave = self.open.get(&fortress).filter(|cave| Some(cave.guild) == guild);
        (cave.map(|cave| cave.people), cave.is_some_and(|cave| cave.paid.contains(&character)))
    }
}

/// The data only has strong monsters and uniques there, which are no ordinary nests outside.
fn lives_here(monster: &RefCharacterData) -> bool {
    monster.common.service && monster.common.id.starts_with("MOB_")
}

struct Nest {
    monster: &'static RefCharacterData,
    rules: Option<NestRules>,
    place: GlobalPosition,
}

/// Everything that stands in a new cave.
pub(super) struct Ground {
    pub(super) lifetime: Duration,
    exit: (GlobalPosition, u16, Agent),
    nests: Vec<Nest>,
}

impl Ground {
    pub(super) fn read(settings: &GameConfig, npcs: &NpcPositionList, navmesh: &Navmesh) -> Result<Self, String> {
        if navmesh.dungeon_floor(entrance().position()).is_none() {
            return Err("its map is not loaded".into());
        }
        let (headings, rules) = (npc_headings(), nest_rules());
        let (mut exit, mut nests) = (None, Vec::new());
        for spawn in npcs.iter().filter(|spawn| in_cave(spawn.region.into())) {
            let Some(model) = WorldData::characters().find_id(spawn.npc_id) else { continue };
            let place = LocalPosition(spawn.region.into(), Vector3::new(spawn.x, spawn.y, spawn.z)).to_global();
            if spawn.npc_id == EXIT {
                let key = npc_spawn_key(spawn.npc_id, spawn.region, spawn.x, spawn.y, spawn.z);
                exit = Some((place, headings.get(&key).copied().unwrap_or_default(), Agent::from_character_data(model)));
            } else if lives_here(model) && model.level <= settings.max_level {
                // DO_NOT_SPAWN_MONSTER_OVER_MAX_SERVICE_LEVEL of its world.
                let key = nest_key(spawn.npc_id, spawn.region, spawn.x, spawn.y, spawn.z);
                nests.push(Nest { monster: model, rules: rules.get(&key).copied(), place });
            }
        }
        let exit = exit.filter(|_| !nests.is_empty()).ok_or("its monsters or its exit are not in the client data")?;
        let minutes = settings.dungeons.cave_of_discipline.minutes;
        let allowed = minutes.clamp(1, LONGEST_MINUTES);
        if minutes != allowed {
            tracing::warn!(minutes, allowed, "The Cave of Discipline cannot stay open for that long");
        }
        Ok(Self { lifetime: Duration::from_secs(allowed * 60), exit, nests })
    }

    /// Puts everything into the copy of this position. None if no unique ID is left.
    pub(super) fn furnish(
        &self, anchor: Position, settings: &GameConfig, ids: &mut EntityIdPool, commands: &mut Commands,
    ) -> Option<()> {
        let (place, heading, agent) = self.exit;
        let there = |place| anchor.beside(place, Heading(0.));
        let mask = 1 << silkroad_protocol::world::NPC_MENU_BIT_TALK_END | 1 << NPC_MENU_BIT_LEAVE_CAVE;
        commands.spawn(NpcBundle::in_copy(ids.request_id()?, EXIT, heading, mask, agent, there(place)));
        for nest in &self.nests {
            let mut spawner = Spawner::new(&settings.spawner, nest.monster, nest.rules);
            if nest.monster.rarity.kind() == EntityRarityType::Unique {
                spawner.target_amount = spawner.target_amount.min(1);
            }
            commands.spawn((spawner, there(nest.place)));
        }
        Some(())
    }
}

pub(super) fn prepare(
    mut caves: ResMut<Caves>, settings: Res<GameConfig>, navmesh: Res<Navmesh>, npcs: Option<Res<NpcPositionList>>,
) {
    if caves.ground.is_some() {
        return;
    }
    let ground = npcs.ok_or_else(|| "its monsters are unknown".to_owned()).and_then(|npcs| Ground::read(&settings, &npcs, &navmesh));
    let ground = ground.inspect_err(|reason| tracing::warn!(%reason, "The Cave of Discipline stays closed"));
    caves.ground = Some(ground.ok().map(Arc::new));
}

fn code(refusal: Refusal) -> u16 {
    match refusal {
        Refusal::Full => codes::CAVE_FULL,
        Refusal::Over | Refusal::Closed => codes::NO_CAVE,
        _ => codes::CAVE_NOT_ALLOWED,
    }
}

pub(super) fn run(
    mut calls: MessageReader<CaveCall>,
    mut requests: MessageReader<PlayerInputEvent<ManageRequest>>,
    mut fees: MessageWriter<CaveFee>,
    mut caves: ResMut<Caves>,
    directory: Res<Directory>,
    mut door: Door,
) {
    let caves = &mut *caves;
    let refuse = |door: &Door, player, kind, error| {
        if let Ok(row) = door.players.get(player) {
            row.client.send(ManageReply::Refused { kind, error });
        }
    };
    let tell = |door: &Door, guild: u32, news: &FortressNews| {
        for row in &door.players {
            let member = directory.0.get(&row.entity).is_some_and(|own| own.0 == guild);
            if member && row.player.character.state == SpawningState::Finished {
                row.client.send(news.clone());
            }
        }
    };
    for call in calls.read() {
        match *call {
            CaveCall::Open { player, fortress, guild } => {
                let ground = caves.ground.clone().flatten().filter(|_| !caves.open.contains_key(&fortress));
                let Some(copy) = ground.and_then(|ground| door.open_cave(&ground)) else {
                    tracing::warn!(fortress, guild, "A counted Cave of Discipline could not be opened");
                    refuse(&door, player, 0x1e, codes::CAVE_FAILED);
                    continue;
                };
                let cave = Cave { guild, copy, people: 0, paid: BTreeSet::new(), strangers: HashMap::new() };
                caves.open.insert(fortress, cave);
                if let Ok(row) = door.players.get(player) {
                    row.client.send(ManageReply::CaveOpened);
                }
                tell(&door, guild, &FortressNews::CaveCreated);
            },
            CaveCall::Enter { player, character, fortress, guild, paid } => {
                let Some(cave) = caves.open.get_mut(&fortress).filter(|cave| cave.guild == guild) else {
                    if paid {
                        tracing::warn!(character, fortress, "The Cave of Discipline closed while somebody paid for it");
                    }
                    refuse(&door, player, 0x1f, codes::NO_CAVE);
                    continue;
                };
                if paid {
                    cave.paid.insert(character);
                }
                if let Some(refusal) = door.cave_refusal(player, cave.copy) {
                    refuse(&door, player, 0x1f, code(refusal));
                } else if cave.paid.contains(&character) {
                    door.enter_cave(player, character, cave.copy);
                } else {
                    fees.write(CaveFee { player, fortress });
                }
            },
            CaveCall::Close { fortress } => {
                if let Some(cave) = caves.open.get(&fortress) {
                    // `keep` sends everybody home and removes the monsters.
                    door.instances.copies.remove(&cave.copy);
                }
            },
        }
    }
    let mut left = BTreeSet::new();
    for request in requests.read().filter(|request| matches!(request.input.action, Manage::LeaveCave { .. })) {
        let Ok(row) = door.players.get(request.player) else { continue };
        if row.recovering || !left.insert(request.player) {
            continue;
        }
        let offered = door.npc_near(request.player, request.input.npc)
            .is_some_and(|npc| npc.option_mask & (1 << NPC_MENU_BIT_LEAVE_CAVE) != 0);
        if offered && !row.health.is_dead() && row.position.copy_number() != 0 {
            door.send_home(request.player, |_| {});
        } else {
            refuse(&door, request.player, 0x20, codes::CAVE_NOT_ALLOWED);
        }
    }
    let now = door.now();
    caves.open.retain(|_, cave| {
        let open = door.instances.copies.get(&cave.copy).is_some_and(|copy| now < copy.closes_at);
        if !open {
            tell(&door, cave.guild, &FortressNews::CaveClosed);
        }
        open
    });
    for cave in caves.open.values_mut() {
        cave.people = door.players.iter().filter(|row| row.stays_in(cave.copy)).count().min(u8::MAX.into()) as u8;
        // Whoever left the guild leaves its cave too.
        let strangers: Vec<Entity> = door.players.iter()
            .filter(|row| !row.recovering && row.position.copy_number() == cave.copy)
            .map(|row| row.entity)
            .filter(|player| directory.0.get(player).is_none_or(|own| own.0 != cave.guild))
            .collect();
        cave.strangers.retain(|player, _| strangers.contains(player));
        for player in strangers {
            if now >= *cave.strangers.entry(player).or_insert(now) + STRANGER_TIME {
                door.send_home(player, |_| {});
            }
        }
    }
}

#[cfg(test)]
impl Caves {
    pub(super) fn prepare_for_test(&mut self, ground: Ground) {
        self.ground = Some(Some(Arc::new(ground)));
    }

    /// Without a copy, for the tests of `fortress`: only the cave of this fortress and guild.
    pub(crate) fn open_for_test(&mut self, open: Option<(u32, u32)>) {
        self.prepare_for_test(Ground::for_test(Duration::from_secs(60)));
        let cave = |guild| Cave { guild, copy: 1, people: 0, paid: BTreeSet::new(), strangers: HashMap::new() };
        self.open = open.map(|(fortress, guild)| (fortress, cave(guild))).into_iter().collect();
    }
}

#[cfg(test)]
impl Ground {
    /// An exit a few steps from the entrance and one nest.
    pub(super) fn for_test(lifetime: Duration) -> Self {
        let place = GlobalPosition(entrance().position().0 + Vector3::new(100., 0., 0.));
        let monster = crate::game::companions::wolf(20);
        Self { lifetime, exit: (place, 0, Agent::default()), nests: vec![Nest { monster, rules: None, place }] }
    }

    pub(super) fn levels(&self) -> impl Iterator<Item = u8> + '_ {
        self.nests.iter().map(|nest| nest.monster.level)
    }

    /// The exit and all nests.
    pub(super) fn places(&self) -> Vec<GlobalPosition> {
        [self.exit.0].into_iter().chain(self.nests.iter().map(|nest| nest.place)).collect()
    }
}
