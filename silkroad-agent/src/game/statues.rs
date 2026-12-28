//! Qin-Shi Tomb. npcpos lists alternatives at each trap, not six monster nests.
use super::{
    action::apply_buff,
    recovery::Recovery,
    status::{build_skill_buff, extract_skill_debuffs, roll_states},
};
use crate::{
    agent::{
        component::{Agent, MovementState},
        goal::{AgentGoal, GoalTracker},
        state::AgentStateQueue,
    },
    comp::{
        damage::DamageReceiver,
        monster::{Monster, MonsterAiBundle, MonsterBundle, RandomStroll, SpawnedBy},
        player::Player,
        pos::Position,
        status::{ActiveSkillBuff, ActiveStatusEffects},
        visibility::Visibility,
        Despawn, GameEntity, Health, Mana,
    },
    config::GameConfig,
    event::EntityDeath,
    ext::{ActionIdCounter, EntityIdPool, Navmesh, NpcPositionList},
    sync::{SynchronizationCollector, Update as Sync},
    world::WorldData,
};
use bevy::prelude::*;
use cgmath::Vector3;
use silkroad_data::{
    characterdata::RefCharacterData,
    npc_pos::NpcPosition,
    skilldata::{RefSkillData, SkillParam},
    DataEntry,
};
use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
use silkroad_game_base::{Heading, LocalPosition};
use silkroad_protocol::world::SingleBuffRemoved;
use std::time::Duration;

const RESPAWN: Duration = Duration::from_secs(15 * 60);
pub(crate) fn trap(id: u32) -> bool {
    matches!(id,14840..=14845|14862..=14867)
}

fn first(region: u16) -> Option<u32> {
    match region {
        0x8007 | 0x8006 => Some(14840),
        0x8005 | 0x8004 => Some(14862),
        _ => None,
    }
}

// Two B4 variants differ from the other five by up to 8.05 game units.
// Group only within one metre on the same floor and select the modal coordinates.
fn sites(rows: &[NpcPosition]) -> Vec<&NpcPosition> {
    let mut groups: Vec<Vec<&NpcPosition>> = Vec::new();
    for row in rows.iter().filter(|s| trap(s.npc_id)) {
        let Some(base) = first(row.region) else { continue };
        if !(base..base + 6).contains(&row.npc_id) {
            continue;
        }
        if let Some(group) = groups.iter_mut().find(|g| {
            let a = g[0];
            a.region == row.region && (a.x - row.x).powi(2) + (a.y - row.y).powi(2) + (a.z - row.z).powi(2) <= 100.
        }) {
            group.push(row)
        } else {
            groups.push(vec![row]);
        }
    }
    groups
        .iter()
        .map(|g| {
            *g.iter()
                .max_by_key(|a| g.iter().filter(|b| (a.x, a.y, a.z) == (b.x, b.y, b.z)).count())
                .unwrap()
        })
        .collect()
}

#[derive(Component)]
struct Node {
    at: Position,
    base: u32,
    live: Option<Entity>,
    ready: Duration,
}
impl Node {
    fn broken(&mut self, actor: Entity, now: Duration) -> bool {
        if self.live != Some(actor) {
            return false;
        }
        self.live = None;
        self.ready = now + RESPAWN;
        true
    }
    fn available(&self, now: Duration) -> bool {
        self.live.is_none() && now >= self.ready
    }
}
#[derive(Component)]
struct Statue(Entity);

fn node(row: &NpcPosition, nav: &Navmesh) -> Option<Node> {
    let at = LocalPosition(row.region.into(), Vector3::new(row.x, row.y, row.z)).to_global();
    let height = nav.dungeon_floor(at)?;
    Some(Node {
        at: Position::new(at.to_location().with_y(height), Heading(0.)),
        base: first(row.region)?,
        live: None,
        ready: Duration::ZERO,
    })
}

fn place(rows: Res<NpcPositionList>, settings: Res<GameConfig>, nav: Res<Navmesh>, mut cmd: Commands) {
    if settings.spawner.amount == 0 {
        return;
    }
    for row in sites(&rows) {
        if settings.disabled_regions.contains(&row.region) {
            continue;
        }
        if let Some(site) = node(row, &nav) {
            cmd.spawn(site);
        }
    }
}

fn body(reference: &RefCharacterData, at: Position, unique_id: u32) -> MonsterBundle {
    MonsterBundle {
        monster: Monster {
            target: None,
            rarity: EntityRarity::new(false, EntityRarityType::Normal),
        },
        health: Health::new(reference.hp),
        position: at,
        entity: GameEntity {
            ref_id: reference.ref_id(),
            unique_id,
        },
        visibility: Visibility::with_radius(500.),
        spawner: SpawnedBy::None,
        navigation: Agent::from_character_data(reference),
        state_queue: AgentStateQueue::default(),
        movement_state: MovementState::default_monster(),
        damage_receiver: DamageReceiver::default(),
        status: ActiveStatusEffects::default(),
    }
}

// At most 92 stationary actors. Keep the roll and the deadline even in an empty room.
fn populate(
    mut sites: Query<(Entity, &mut Node)>,
    statues: Query<(), With<Statue>>,
    time: Res<Time>,
    mut ids: ResMut<EntityIdPool>,
    mut cmd: Commands,
) {
    for (key, mut n) in &mut sites {
        if let Some(live) = n.live.filter(|&actor| !statues.contains(actor)) {
            n.broken(live, time.elapsed());
        }
        if !n.available(time.elapsed()) {
            continue;
        }
        let Some(reference) = WorldData::characters().find_id(n.base + rand::random_range(0..6)) else {
            continue;
        };
        let Some(id) = ids.request_id() else { continue };
        // No patrol, chase, attack goal or ordinary monster pack.
        n.live = Some(cmd.spawn((body(reference, n.at, id), Statue(key))).id());
    }
}

#[derive(Clone, Copy)]
enum Outcome {
    Curse,
    Blessing,
    Ambush,
}
impl Outcome {
    fn roll() -> Self {
        // Server choice. No odds are encoded in the client's attack rows.
        [Self::Curse, Self::Blessing, Self::Ambush][rand::random_range(0..3)]
    }
    fn skill(self, id: u32) -> Option<&'static RefSkillData> {
        let model = WorldData::characters().find_id(id)?;
        let index = match self {
            Self::Curse => 0,
            Self::Blessing => 1,
            Self::Ambush => 2,
        };
        WorldData::skills().find_id(*model.skills.get(index)?)
    }
}

fn summons(skill: &RefSkillData) -> Option<&'static RefCharacterData> {
    let id = skill.params.iter().find_map(|p| match p {
        SkillParam::SummonMonster { rows, .. } => rows.first().map(|r| r.ref_id),
        _ => None,
    })?;
    WorldData::characters()
        .find_id(id)
        .filter(|v| !trap(id) && v.common.id.starts_with("MOB_TQ_"))
}

fn ambush(skill: &RefSkillData, target: Entity, at: Position, ids: &mut EntityIdPool, cmd: &mut Commands) {
    let Some(model) = summons(skill) else { return };
    // ATTACK03 identifies one normal guard. Rusty uses three of those guards per group.
    for _ in 0..3 {
        let Some(id) = ids.request_id() else { break };
        let mut goal = GoalTracker::default();
        goal.switch_goal(AgentGoal::attacking(target));
        let mut stroll = RandomStroll::new(at.location(), 300., 10..60);
        stroll.home_floor = Some(at.position().0.y);
        cmd.spawn((
            body(model, at, id),
            MonsterAiBundle { goal, stroll },
            Despawn::despawn_after_seconds(300),
        ));
    }
}

pub(crate) fn blessing(skill: &RefSkillData, token: u32, hp: u32, mp: u32) -> ActiveSkillBuff {
    let mut buff = build_skill_buff(skill, token, hp, mp);
    for p in &skill.params {
        match p {
            SkillParam::Extension { tag, values } if tag == "defr" && values.len() == 2 => {
                buff.mods.phy_def_pct = values[0] as f32;
                buff.mods.mag_def_pct = values[1] as f32;
            },
            SkillParam::IncreaseHitRate { attack_rate, hit_rate } => {
                buff.mods.hit_rate_flat = *attack_rate as f32;
                buff.mods.hit_rate_pct = *hit_rate as f32;
            },
            SkillParam::IncreaseEvasion { evasion, parry } => {
                buff.mods.parry_rate_flat = *evasion as f32;
                buff.mods.parry_rate_pct = *parry as f32;
            },
            _ => {},
        }
    }
    buff
}

#[derive(Component)]
struct Blessed {
    region: u16,
    copy: u32,
}
impl Blessed {
    fn here(pos: &Position) -> Self {
        Self {
            region: pos.location().region().id(),
            copy: pos.copy_number(),
        }
    }
    fn ended(&self, here: &Position, recovering: bool, dead: bool) -> bool {
        recovering || dead || self.copy != here.copy_number() || self.region != here.location().region().id()
    }
}
fn is_blessing(id: u32) -> bool {
    (25050..=25072).contains(&id) && id % 2 == 0
}

fn broken(
    mut deaths: MessageReader<EntityDeath>,
    time: Res<Time>,
    statues: Query<(&Statue, &GameEntity)>,
    mut sites: Query<&mut Node>,
    mut players: Query<
        (&GameEntity, &Position, &Health, &Mana, &mut ActiveStatusEffects),
        (With<Player>, Without<Recovery>),
    >,
    ids: Res<ActionIdCounter>,
    mut pool: ResMut<EntityIdPool>,
    collector: Res<SynchronizationCollector>,
    mut cmd: Commands,
) {
    for death in deaths.read() {
        let Ok((statue, actor)) = statues.get(death.died.0) else {
            continue;
        };
        let Ok(mut n) = sites.get_mut(statue.0) else { continue };
        if *actor != death.died.1 || !n.broken(death.died.0, time.elapsed()) {
            continue;
        }
        // EntityDeath tracks the lethal hit, including a pet's owner and damage over time.
        let Some(killer) = death.killer else { continue };
        let Ok((identity, here, hp, mp, mut status)) = players.get_mut(killer.0) else {
            continue;
        };
        if *identity != killer.1 || Blessed::here(&n.at).ended(here, false, hp.is_dead()) {
            continue;
        }
        let outcome = Outcome::roll();
        let Some(skill) = outcome.skill(actor.ref_id) else {
            continue;
        };
        match outcome {
            Outcome::Ambush => ambush(skill, killer.0, n.at, &mut pool, &mut cmd),
            Outcome::Curse => {
                // The statue is gone. Don't charge a later occupant of its runtime ID for poison.
                roll_states(extract_skill_debuffs(skill), skill, 0, &mut status);
            },
            Outcome::Blessing => {
                let buff = blessing(skill, super::toggles::next_token(&ids), hp.max_health, mp.max_mana);
                apply_buff(killer.0, identity.unique_id, &mut status, buff, &collector);
                cmd.entity(killer.0).try_insert(Blessed::here(here));
            },
        }
    }
}

// Ordinary expiry and death use the shared status path. A same-floor teleport
// also starts Recovery. Never strip unrelated player buffs on a map change.
fn maintain(
    mut players: Query<(
        Entity,
        &Blessed,
        &Position,
        &mut Health,
        &mut Mana,
        &mut ActiveStatusEffects,
        Has<Recovery>,
    )>,
    time: Res<Time>,
    collector: Res<SynchronizationCollector>,
    mut cmd: Commands,
) {
    for (e, origin, pos, mut hp, mut mp, mut status, recovering) in &mut players {
        if origin.ended(pos, recovering, hp.is_dead()) {
            status.buffs.retain(|b| {
                if !is_blessing(b.skill_id) {
                    return true;
                }
                collector.send_update(Sync::update_all(
                    e,
                    SingleBuffRemoved {
                        count: 1,
                        token: b.token,
                    },
                ));
                false
            });
        }
        if !status.buffs.iter().any(|b| is_blessing(b.skill_id)) {
            cmd.entity(e).try_remove::<Blessed>();
            continue;
        }
        for b in status.buffs.iter().filter(|b| matches!(b.skill_id, 25060 | 25072)) {
            let Some(skill) = WorldData::skills().find_id(b.skill_id) else {
                continue;
            };
            if let Some(step) = skill.params.iter().find_map(|p| match p {
                SkillParam::Interval(ms) if *ms > 0 => Some(*ms),
                _ => None,
            }) {
                let elapsed = time.delta().as_millis().min(u32::MAX.into()) as u32;
                if b.remaining_ms.div_ceil(step) != b.remaining_ms.saturating_sub(elapsed).div_ceil(step) {
                    super::flowers::restore(&mut hp, Some(&mut mp), skill, &status);
                }
            }
        }
    }
}

pub(super) fn install(app: &mut App) {
    app.add_systems(Startup, place).add_systems(
        Update,
        (
            populate,
            maintain.before(super::status::tick_status_and_buffs),
            broken.after(super::damage::handle_damage),
        ),
    );
}

#[cfg(test)]
mod tests;
