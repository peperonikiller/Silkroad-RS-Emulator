//! Changes of the look: Death Essence turns a player into a monster (`msch` 1),
//! Duplicate copies another player (2) and Illusion makes every viewer see
//! somebody else (3). See docs/systems/transformations.md.
//!
//! A buff with `msch` carries each of them. Its end is the end of the look: the
//! client goes back by itself when B072 takes the buff away (00A22884).
use super::{arena::Contestant, free_pvp::FreePvp, jobs::Dress, recovery::Recovery, status::build_skill_buff, stealth::Sight, toggles};
use crate::{
    agent::state::Dead,
    comp::{
        exp::Leveled, inventory::PlayerInventory, monster::Monster, net::Client, player::Player, pos::Position,
        status::{ActiveSkillBuff, ActiveStatusEffects, Origin}, visibility::Visibility,
        EntityReference, GameEntity,
    },
    event::{DamageOrigin, DamageReceiveEvent},
    ext::ActionIdCounter,
    sync::{SynchronizationCollector, Update as Sync},
    world::WorldData,
};
use bevy::{ecs::system::SystemParam, prelude::*};
use silkroad_data::{characterdata::RefCharacterData, itemdata::RefItemData, skilldata::RefSkillData};
use silkroad_definitions::{
    rarity::EntityRarityType,
    type_id::{ObjectItem, ObjectSummon, ObjectType},
};
use silkroad_game_base::{Item, ItemTypeData, SpawningState};
use silkroad_protocol::{
    dungeon::{FormEnded, FormTaken},
    combat::PerformActionError as Error,
    world::{CopiedBody, JobType, Look, LookChanged},
};
use std::collections::HashSet;

const MONSTER: u32 = 1;
const COPY: u32 = 2;
const ILLUSION: u32 = 3;
const DUNGEON: u32 = 7;

/// "You cannot use the item and the skill under the state of transformation" in B04C (00CDF9E3).
pub(super) const ITEM_REFUSED: u16 = 0x18C3;

/// The kind of change and its highest level (`msch`).
fn change(skill: &RefSkillData) -> Option<(u32, u32)> {
    match toggles::values(skill, "msch") {
        Some(&[kind, level]) => Some((kind, level)),
        // The forms of a Morph Stone name no level.
        Some(&[DUNGEON]) => Some((DUNGEON, 0)),
        _ => None,
    }
}

pub(super) fn changes(skill: &RefSkillData) -> bool {
    change(skill).is_some()
}

pub(super) fn copies(skill: &RefSkillData) -> bool {
    change(skill).is_some_and(|(kind, _)| kind == COPY)
}

/// Highest level of the monster and the item to make (`mcap`).
fn harvest(skill: &RefSkillData) -> Option<(u32, u32)> {
    match toggles::values(skill, "mcap") {
        Some(&[level, item]) => Some((level, item)),
        _ => None,
    }
}

pub(super) fn harvests(skill: &RefSkillData) -> bool {
    harvest(skill).is_some()
}

fn kind_of(buff: &ActiveSkillBuff) -> Option<u32> {
    change(buff.origin.skill?).map(|(kind, _)| kind)
}

fn is(status: &ActiveStatusEffects, kinds: &[u32]) -> bool {
    status.buffs.iter().filter_map(kind_of).any(|kind| kinds.contains(&kind))
}

/// Looks like a monster. Such a player strikes but casts nothing.
pub(crate) fn is_monster(status: &ActiveStatusEffects) -> bool {
    is(status, &[MONSTER, DUNGEON])
}

/// Looks like somebody else. The client refuses the berserk gauge then (00CDAFE8).
pub(super) fn is_disguised(status: &ActiveStatusEffects) -> bool {
    is(status, &[MONSTER, COPY, ILLUSION, DUNGEON])
}

#[cfg(test)]
pub(super) fn monster_look_for_test() -> ActiveSkillBuff {
    use crate::game::status::{build_skill_buff, tests::dummy_skill};
    use silkroad_data::skilldata::SkillParam;
    let look = SkillParam::Extension { tag: "msch".into(), values: vec![MONSTER, 60] };
    let mut skill = dummy_skill(silkroad_data::skilldata::SkillType::Action, vec![SkillParam::Duration(60_000), look]);
    (skill.ref_id, skill.group) = (7126, 7126);
    let skill = Box::leak(Box::new(skill));
    let mut buff = build_skill_buff(skill, 9, 0, 0);
    buff.origin.skill = Some(skill);
    buff
}

/// Why the state of the caster forbids this skill.
pub(super) fn skill_refusal(status: &ActiveStatusEffects, skill: &RefSkillData) -> Option<Error> {
    if forbids(status, skill) {
        Some(Error::Transformed)
    } else if status.is_berserk() && change(skill).is_some_and(|(kind, _)| matches!(kind, COPY | ILLUSION)) {
        Some(Error::Berserk)
    } else {
        None
    }
}

fn end(entity: Entity, status: &mut ActiveStatusEffects, kinds: &[u32], collector: &SynchronizationCollector) {
    let over = toggles::end(status, |buff| kind_of(buff).is_some_and(|kind| kinds.contains(&kind)));
    toggles::ended(entity, over, collector);
}

/// "You return to your original appearance when you use a skill." The second
/// number of `skc` has bit 2 on both families. The buff of the special
/// resurrection has it as well, but no text says that a skill ends that one.
pub(super) fn used_a_skill(entity: Entity, status: &mut ActiveStatusEffects, collector: &SynchronizationCollector) {
    let over = toggles::end(status, |buff| {
        matches!(kind_of(buff), Some(COPY | ILLUSION))
            && buff.origin.skill.and_then(|skill| toggles::values(skill, "skc")?.get(1).copied()).is_some_and(|flags| flags & 2 != 0)
    });
    toggles::ended(entity, over, collector);
}

/// What everybody sees instead of the player. It counts as long as its buff runs.
#[derive(Component, Clone, Debug)]
pub(crate) struct Disguise {
    token: u32,
    look: Look,
}

impl Disguise {
    #[cfg(test)]
    pub(crate) fn for_test(token: u32, model: u32) -> Self {
        Self { token, look: Look { model, person: None } }
    }

    pub(super) fn shown(&self, status: Option<&ActiveStatusEffects>) -> Option<Look> {
        status?.buffs.iter().any(|buff| buff.token == self.token).then(|| self.look.clone())
    }
}

/// What a Death Essence leaves on its user.
#[cfg(test)]
pub(crate) fn monster_for_test() -> ActiveStatusEffects {
    use silkroad_data::skilldata::{SkillParam, SkillType};
    let skill: &'static _ = Box::leak(Box::new(super::status::tests::dummy_skill(SkillType::Action, vec![
        SkillParam::Duration(60_000), SkillParam::Extension { tag: "msch".into(), values: vec![MONSTER, 60] },
    ])));
    let mut buff = build_skill_buff(skill, 9, 0, 0);
    buff.origin.skill = Some(skill);
    ActiveStatusEffects { buffs: vec![buff], ..default() }
}

#[cfg(test)]
pub(crate) fn form_for_test(skill: &'static RefSkillData) -> ActiveStatusEffects {
    let mut buff = build_skill_buff(skill, 9, 0, 0);
    buff.origin.skill = Some(skill);
    ActiveStatusEffects { buffs: vec![buff], ..default() }
}

/// Nothing more to take from this corpse.
#[derive(Component)]
pub(super) struct Drained;

type Model = (
    &'static GameEntity,
    Option<&'static Leveled>,
    Dress,
    Option<&'static FreePvp>,
    Option<&'static Monster>,
    Has<Dead>,
    Has<Drained>,
    Has<Contestant>,
);

/// In a job outfit, a PvP cape or an arena nobody copies anybody or turns into
/// a monster. A guild war does not count: no text names it.
pub(super) fn fights(side: Option<JobType>, pvp: Option<&FreePvp>, contestant: bool) -> bool {
    side.is_some() || pvp.is_some_and(|pvp| pvp.team() != 0) || contestant
}

/// Whom a player may copy and from which corpse the essence comes.
#[derive(SystemParam)]
pub(super) struct Models<'w, 's>(Query<'w, 's, Model>);

impl Models<'_, '_> {
    fn fights(&self, player: Entity) -> bool {
        self.0.get(player).is_ok_and(|(_, _, dress, pvp, .., contestant)| fights(dress.side(), pvp, contestant))
    }

    pub(super) fn copy_refusal(&self, skill: &RefSkillData, caster: Entity, target: (Entity, &ActiveStatusEffects)) -> Option<Error> {
        let (_, most) = change(skill)?;
        let Ok((_, Some(level), ..)) = self.0.get(target.0) else { return Some(Error::InvalidTarget) };
        // Whoever looks like a monster cannot be copied, and behind an illusion
        // nobody knows who it is. Copying would give the true look away.
        if caster == target.0 || is(target.1, &[MONSTER, ILLUSION, DUNGEON]) {
            Some(Error::InvalidTarget)
        } else if self.fights(caster) || self.fights(target.0) {
            Some(Error::Conflict)
        } else if u32::from(level.current_level()) > most {
            Some(Error::TargetLevel)
        } else {
            None
        }
    }

    /// Asked at the request and again at the release. The room in the bag is a
    /// matter of the request alone, see `no_room`.
    pub(super) fn harvest_refusal(&self, skill: &RefSkillData, corpse: EntityReference) -> Option<Error> {
        let (most, _) = harvest(skill)?;
        let Ok((identity, _, _, _, Some(monster), true, false, _)) = self.0.get(corpse.0) else {
            return Some(Error::InvalidTarget);
        };
        let Some(data) = monster_model(corpse.1.ref_id).filter(|_| *identity == corpse.1) else {
            return Some(Error::InvalidTarget);
        };
        if !matches!(monster.rarity.kind(), EntityRarityType::Normal) {
            Some(Error::OnlyGeneralMonsters)
        } else if u32::from(data.level) > most {
            Some(Error::TargetLevel)
        } else {
            None
        }
    }
}

/// No place for an essence, or a trade window or a stall holds the bag. It
/// counts before anything is paid. Later the essence waits for its place.
pub(super) fn no_room(bag: &PlayerInventory) -> Option<Error> {
    (bag.promised() || bag.empty_slot().is_none()).then_some(Error::NotNow)
}

/// Flowers, towers and carts are monsters for the server, but nothing to turn into.
fn monster_model(ref_id: u32) -> Option<&'static RefCharacterData> {
    WorldData::characters().find_id(ref_id).filter(|data| data.common.id.starts_with("MOB_"))
}

fn put_on(
    (entity, uid): (Entity, u32),
    skill: &'static RefSkillData,
    look: Look,
    status: &mut ActiveStatusEffects,
    ids: &ActionIdCounter,
    collector: &SynchronizationCollector,
    cmd: &mut Commands,
) {
    // The client ignores a new look while the old one is on (009D99C5).
    end(entity, status, &[MONSTER, COPY, ILLUSION], collector);
    let token = toggles::next_token(ids);
    let mut buff = build_skill_buff(skill, token, 0, 0);
    buff.origin = Origin { caster: uid, skill: Some(skill), ..default() };
    super::action::apply_buff(entity, uid, status, buff, collector);
    collector.send_update(Sync::update_all(entity, LookChanged { entity: uid, look: look.clone() }));
    cmd.entity(entity).try_insert(Disguise { token, look });
}

/// The skill of a Death Essence and the monster in it.
pub(super) fn essence(item: &Item) -> Option<(&'static RefSkillData, u32)> {
    let skill = WorldData::skills().find_code(item.reference.linked_skill.as_deref()?)?;
    let monster = u32::try_from(item.variance?).ok()?;
    (change(skill)?.0 == MONSTER && monster_model(monster).is_some()).then_some((skill, monster))
}

pub(super) fn essence_kind(reference: &RefItemData) -> bool {
    matches!(ObjectType::from_type_id(&reference.common.type_id),
        Some(ObjectType::Item(ObjectItem::Summon(ObjectSummon::Transfer))))
}

/// Any `msch` buff is in the way, also that of the special resurrection. The
/// essence would replace it and spare the price at its end.
pub(super) fn essence_refused(status: &ActiveStatusEffects) -> bool {
    status.is_berserk() || status.buffs.iter().any(|buff| kind_of(buff).is_some())
}

pub(super) fn become_monster(
    player: (Entity, u32),
    (skill, monster): (&'static RefSkillData, u32),
    status: &mut ActiveStatusEffects,
    ids: &ActionIdCounter,
    collector: &SynchronizationCollector,
    cmd: &mut Commands,
) {
    put_on(player, skill, Look { model: monster, person: None }, status, ids, collector, cmd);
}

/// A finished cast. The action handler has checked everything about it.
#[derive(Message)]
pub(super) enum Finished {
    Copy { caster: Entity, target: Entity, skill: &'static RefSkillData },
    Harvest { caster: Entity, corpse: EntityReference, skill: &'static RefSkillData },
}

/// The clothes that everybody around has in the spawn message anyway.
fn clothes(bag: &PlayerInventory) -> Vec<u32> {
    let worn = bag.equipment_items()
        .filter(|(slot, _)| super::avatars::cell((*slot).into()).is_none())
        .map(|(_, item)| item.reference.common.ref_id);
    worn.chain(super::avatars::visible(bag).into_iter().map(|item| item.item_id)).collect()
}

fn copy(
    mut finished: MessageReader<Finished>,
    mut players: Query<(&GameEntity, &mut ActiveStatusEffects), (With<Player>, Without<Dead>, Without<Recovery>)>,
    models: Query<(&GameEntity, &Player, &PlayerInventory, Option<&Disguise>), Without<Dead>>,
    ids: Res<ActionIdCounter>,
    collector: Res<SynchronizationCollector>,
    mut cmd: Commands,
) {
    for cast in finished.read() {
        let Finished::Copy { caster, target, skill } = *cast else { continue };
        let Ok((identity, player, bag, disguise)) = models.get(target) else { continue };
        // Of somebody in disguise only the disguise is to be seen.
        let status = players.get(target).ok().map(|(_, status)| status);
        let look = disguise.and_then(|disguise| disguise.shown(status)).unwrap_or_else(|| Look {
            model: identity.ref_id,
            person: Some(CopiedBody { scale: player.character.scale, items: clothes(bag) }),
        });
        if let Ok((own, mut status)) = players.get_mut(caster) {
            put_on((caster, own.unique_id), skill, look, &mut status, &ids, &collector, &mut cmd);
        }
    }
}

/// An essence that is paid for. It comes as soon as the bag can take it, however
/// long that is. Only signing out loses it.
struct Waiting {
    player: Entity,
    item: Item,
}

fn collect(
    mut finished: MessageReader<Finished>,
    mut waiting: Local<Vec<Waiting>>,
    mut bags: Query<(&Client, &mut PlayerInventory, Has<Recovery>)>,
    drained: Query<(), With<Drained>>,
    mut cmd: Commands,
) {
    // Commands come after this loop. Two rogues can finish in one frame.
    let mut emptied = HashSet::new();
    for cast in finished.read() {
        let Finished::Harvest { caster, corpse, skill } = *cast else { continue };
        let Some(reference) = harvest(skill).and_then(|(_, item)| WorldData::items().find_id(item)) else { continue };
        if drained.contains(corpse.0) || !emptied.insert(corpse.0) {
            continue;
        }
        cmd.entity(corpse.0).try_insert(Drained);
        waiting.push(Waiting { player: caster, item: essence_of(reference, corpse.1.ref_id) });
    }
    waiting.retain(|gift| {
        let Ok((client, mut bag, travels)) = bags.get_mut(gift.player) else { return false };
        // A client on a loading screen has no bag to put it in.
        travels || bag.busy() || bag.empty_slot().is_none()
            || !crate::agent::system::receive_pickup(client, &mut bag, gift.item)
    });
}

/// The bag keeps the monster where equipment has its variance. So it is saved,
/// traded and stored with the item.
fn essence_of(reference: &'static RefItemData, monster: u32) -> Item {
    Item {
        magic: [0; 11],
        advanced: 0,
        sockets: [-1; 3],
        reference,
        variance: Some(monster.into()),
        type_data: ItemTypeData::Consumable { amount: 1 },
    }
}

/// Drops a skill that was already under way when its player used an essence.
pub(crate) fn forbids(status: &ActiveStatusEffects, skill: &RefSkillData) -> bool {
    is_monster(status) && !is_plain_blow(skill) && !form_grants(status, skill)
}

/// The two attacks of a Morph Stone. The buff `SKILL_MUHAN_A_75_BUFF01` goes with
/// `SKILL_MUHAN_SOLO_A_75_ATTACK01` and `02`.
fn form_skills(buff: &RefSkillData) -> Option<[&'static RefSkillData; 2]> {
    let mut parts = buff.id.strip_prefix("SKILL_MUHAN_")?.strip_suffix("_BUFF01")?.split('_');
    let family = match parts.next()? {
        "A" => "SOLO_A",
        "B" => "SOLO_B",
        "C" => "PARTY_A",
        "D" => "PARTY_B",
        _ => return None,
    };
    let level = parts.next()?;
    let find = |number: u8| WorldData::skills().find_code(&format!("SKILL_MUHAN_{family}_{level}_ATTACK0{number}"));
    Some([find(1)?, find(2)?])
}

/// Whether the form of this player brings this skill along. Nobody learns it.
pub(super) fn form_grants(status: &ActiveStatusEffects, skill: &RefSkillData) -> bool {
    status.buffs.iter().filter(|buff| kind_of(buff) == Some(DUNGEON)).filter_map(|buff| form_skills(buff.origin.skill?))
        .any(|skills| skills.iter().any(|own| own.ref_id == skill.ref_id))
}

/// This player has the skill bar of a form until this buff ends.
#[derive(Component)]
struct FormBar(u32);

/// A Morph Stone. Everybody else sees the look, and the player gets the skills with it.
pub(super) fn take_form(
    (entity, uid): (Entity, u32),
    (skill, model): (&'static RefSkillData, u32),
    status: &mut ActiveStatusEffects,
    ids: &ActionIdCounter,
    collector: &SynchronizationCollector,
    cmd: &mut Commands,
) {
    let Some(skills) = form_skills(skill) else { return };
    let token = toggles::next_token(ids);
    let mut buff = build_skill_buff(skill, token, 0, 0);
    buff.origin = Origin { caster: uid, skill: Some(skill), ..default() };
    super::action::apply_buff(entity, uid, status, buff, collector);
    let look = Look { model, person: None };
    collector.send_update(Sync::others_update(entity, LookChanged { entity: uid, look: look.clone() }));
    // The first one is the ordinary blow and has no place in the bar.
    let skills = std::iter::once(1).chain(skills.map(|skill| skill.ref_id)).collect();
    collector.send_update(Sync::self_update(entity, FormTaken { entity: uid, look: look.clone(), skills }));
    cmd.entity(entity).try_insert((Disguise { token, look }, FormBar(token)));
}

/// Whatever ended the form, the ordinary skill bar comes back once the client is in the world.
fn restore_bar(
    players: Query<(Entity, &Client, &Player, &FormBar, Option<&ActiveStatusEffects>), Without<Recovery>>,
    mut cmd: Commands,
) {
    for (entity, client, player, bar, status) in &players {
        let over = !status.is_some_and(|status| status.buffs.iter().any(|buff| buff.token == bar.0));
        if over && player.character.state == SpawningState::Finished {
            client.send(FormEnded);
            cmd.entity(entity).try_remove::<FormBar>();
        }
    }
}

/// The ordinary blow of a weapon or of bare hands. The one of a weapon has the
/// mastery of the weapon in the data, like a skill.
pub(crate) fn is_plain_blow(skill: &RefSkillData) -> bool {
    skill.ref_id == 1 || skill.id.contains("_BASE_")
}

/// A loading screen, a cape, an arena and a job outfit end the looks of kinds 1
/// and 2, and a skill those of 2 and 3. Death takes every buff away (`handle_damage`).
fn finish(
    mut blows: MessageReader<DamageReceiveEvent>,
    mut players: Query<(Entity, &mut ActiveStatusEffects, Has<Recovery>, Option<&Position>), With<Player>>,
    models: Models,
    collector: Res<SynchronizationCollector>,
) {
    for blow in blows.read() {
        if blow.attack.origin == DamageOrigin::Direct && !is_plain_blow(blow.attack.skill) {
            if let Ok((entity, mut status, ..)) = players.get_mut(blow.source.0) {
                if is_disguised(&status) {
                    used_a_skill(entity, &mut status, &collector);
                }
            }
        }
    }
    for (entity, mut status, travels, place) in &mut players {
        // The form of a Morph Stone stays on its battlefield.
        if is(&status, &[DUNGEON]) && (travels || place.is_none_or(|place| place.copy_number() == 0)) {
            end(entity, &mut status, &[DUNGEON], &collector);
        }
        if is(&status, &[MONSTER, COPY]) && (travels || models.fights(entity)) {
            end(entity, &mut status, &[MONSTER, COPY], &collector);
        }
    }
}

/// A viewer on a loading screen gets no `3207`. A look from before their spawn
/// message is in it, and one from after it comes here. The client ignores a look
/// that it already shows (009D99C5).
fn catch_up(
    mut loading: Local<HashSet<Entity>>,
    viewers: Query<(Entity, &Client, &Player, &Visibility, Has<Recovery>)>,
    disguised: Query<(&GameEntity, &Disguise, &ActiveStatusEffects)>,
    sight: Sight,
) {
    loading.retain(|&viewer| viewers.contains(viewer));
    for (viewer, client, player, view, travels) in &viewers {
        if travels || player.character.state != SpawningState::Finished {
            loading.insert(viewer);
        } else if loading.remove(&viewer) {
            for near in &view.entities_in_radius {
                let Ok((identity, disguise, status)) = disguised.get(near.0) else { continue };
                if let Some(look) = disguise.shown(Some(status)).filter(|_| *identity == near.1 && sight.can_see(viewer, near.0)) {
                    client.send(LookChanged { entity: identity.unique_id, look });
                }
            }
        }
    }
}

pub(super) fn install(app: &mut App) {
    app.add_message::<Finished>()
        .add_systems(Update, (catch_up, restore_bar.after(finish)))
        .add_systems(Update, (finish, copy, collect).chain().after(super::damage::handle_damage).after(super::action::handle_action));
}

#[cfg(test)]
#[path = "disguise_tests.rs"]
mod tests;
