//! The two job instruments call transports without an inventory scroll.
use super::{Companions, GameConfig, Kind, PetKeeper, commands::town_blocks_transport, pet::Pet};
use crate::comp::{GameEntity, inventory::PlayerInventory, player::Player, pos::Position};
use crate::ext::EntityIdPool;
use crate::game::{
    exchange::Exchanges,
    jobs::{Career, job_type, side_of},
    recovery::Recovery,
};
use crate::world::WorldData;
use bevy::{ecs::system::SystemParam, prelude::*};
use silkroad_data::skilldata::{RefSkillData, SkillParam};
use silkroad_definitions::TypeId;
use silkroad_game_base::SpawningState;
use silkroad_protocol::combat::PerformActionError;

// A real scroll always has a nonzero pet id. This slot is owner-local,
// shared by both job skills. Only recovered goods survive dismissal.
pub(super) const CALLED: u64 = 0;

fn model_id(skill: &RefSkillData, level: u8) -> Option<u32> {
    let param = |name: &str| {
        skill.params.iter().find_map(|p| match p {
            SkillParam::Extension { tag, values } if tag == name => values.first().copied(),
            _ => None,
        })
    };
    if !(1..=u32::from(level)).contains(&param("jobs")?) {
        return None;
    }
    // csum indices follow skill order, but the target vehicles precede
    // the quest vehicles in 1.696 characterdata.
    let rank = u32::from(skill.level);
    match (skill.group, param("csum")?) {
        (983, n @ 1..=7) if rank == n && skill.ref_id == 33_046 + n => Some(35_754 + n),
        (984, n @ 8..=10) if rank + 7 == n && skill.ref_id == 33_046 + n => Some(35_752 + (n - 8)),
        _ => None,
    }
}

#[derive(SystemParam)]
pub(in crate::game) struct Summons<'w, 's> {
    owners: Query<
        'w,
        's,
        (&'static Career, &'static mut PetKeeper),
        (Without<Recovery>, Without<crate::agent::state::PerformingSkill>),
    >,
    companions: ResMut<'w, Companions>,
    ids: ResMut<'w, EntityIdPool>,
    settings: Res<'w, GameConfig>,
    exchanges: Res<'w, Exchanges>,
    fights: crate::game::logout::Fights<'w>,
}

impl Summons<'_, '_> {
    pub(in crate::game) fn in_transport_range(
        &self, owner: Entity, from: &Position, target: silkroad_game_base::GlobalLocation,
    ) -> bool {
        self.companions.tether_limit(owner, from, target).is_none()
    }

    pub(in crate::game) fn call(
        &mut self,
        entity: Entity,
        actor: GameEntity,
        player: &Player,
        pos: &Position,
        bag: &PlayerInventory,
        skill: &RefSkillData,
    ) -> Result<(), PerformActionError> {
        let fought = self.fights.recent(entity);
        self.lead(entity, actor, player, pos, bag, skill, fought).unwrap_or(Err(PerformActionError::InvalidTarget))
    }

    /// `None` for every reason without a text of its own.
    fn lead(
        &mut self,
        entity: Entity,
        actor: GameEntity,
        player: &Player,
        pos: &Position,
        bag: &PlayerInventory,
        skill: &RefSkillData,
        fought: bool,
    ) -> Option<Result<(), PerformActionError>> {
        let (career, mut keeper) = self.owners.get_mut(entity).ok()?;
        let side = side_of(bag)?;
        if !self.settings.systems.jobs
            || !self.settings.systems.companions
            || player.character.state != SpawningState::Finished
            || side != job_type(player.user.job)
            || career.alias().is_none()
            || keeper.locked
            || keeper.leading
            || (career.target_trade && skill.group != 984)
            || !keeper.resume.is_empty()
            || bag.busy()
            || self.exchanges.busy(entity)
            || pos.copy_number() != 0
            || pos.location().region().is_dungeon()
            || crate::game::fortress::catalog::at(pos.location().region()).is_some()
            || town_blocks_transport(side, pos.location().region())
        {
            return None;
        }
        let id = model_id(skill, career.level())?;
        if fought {
            return Some(Err(PerformActionError::InBattle));
        }
        let model = WorldData::characters().find_id(id)?;
        if !model.common.service || model.common.type_id != TypeId(1, 2, 3, 2) {
            return None;
        }
        if keeper.unreadable.contains(&CALLED) {
            return None;
        }
        let mut pet = Pet::new(CALLED, 0, Kind::Transport, model, i64::MAX);
        if let Some(previous) = keeper.get(CALLED) {
            for (slot, item) in previous.bag.items() {
                if career.target_trade || !super::is_trade_goods(item.reference) || !pet.bag.restore(slot, *item) {
                    return None;
                }
            }
        }
        if !self.companions.summon(entity, actor, *pos, &pet, &mut self.ids) {
            return None;
        }
        keeper.put(pet);
        keeper.leading = true;
        tracing::info!(
            owner = actor.unique_id,
            skill = skill.ref_id,
            model = id,
            "job transport called"
        );
        Some(Ok(()))
    }
}

#[test]
#[ignore = "run alone with SILKROAD_MEDIA_PK2 pointing to 1.696 media"]
fn job_transport_skills_match_media_and_preserve_scroll_cargo() {
    use super::{
        cargo_tests::{CART, cart, cart_scroll, goods},
        tests::{Game, Sent, sent},
    };
    use crate::comp::{EntityReference, skill::SkillBook, status::ActiveStatusEffects, visibility::Visibility};
    use crate::event::DamageReceiveEvent;
    use crate::ext::{ActionIdCounter, Navmesh};
    use crate::game::jobs::dress_for_test;
    use crate::input::PlayerInputEvent;
    use crate::sync::SynchronizationCollector;
    use silkroad_protocol::combat::{ActionTarget, DoActionType, PerformAction};
    use silkroad_protocol::companions::PetReleaseRequest;
    use std::time::Duration;

    let media = pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841")
        .unwrap();
    WorldData::load_data_from(&media).unwrap();
    for (index, required) in [1, 20, 40, 60, 70, 100, 120, 1, 40, 70].into_iter().enumerate() {
        let skill = WorldData::skills().find_id(33_047 + index as u32).unwrap();
        let expected = [35755, 35756, 35757, 35758, 35759, 35760, 35761, 35752, 35753, 35754][index];
        assert_eq!(model_id(skill, required - 1), None);
        assert_eq!(model_id(skill, required), Some(expected));
        let model = WorldData::characters().find_id(expected).unwrap();
        assert!(model.common.type_id == TypeId(1, 2, 3, 2));
        assert_eq!(
            model.hp,
            [4063, 13141, 24857, 43104, 83169, 175657, 307628, 83169, 175657, 307628][index]
        );
        assert_eq!(Pet::new(CALLED, 0, Kind::Transport, model, i64::MAX).bag.size(), 28);
    }

    let mut game = Game::new();
    let mut settings = GameConfig::default();
    settings.systems.jobs = true;
    settings.systems.companions = true;
    game.app
        .insert_resource(settings)
        .insert_resource(Navmesh::from(silkroad_navmesh::GlobalNavmesh::default()))
        .init_resource::<ActionIdCounter>()
        .init_resource::<SynchronizationCollector>()
        .init_resource::<crate::game::revival::Offers>()
        .init_resource::<crate::chat::guild::Directory>()
        .init_resource::<crate::game::pulses::Pulses>()
        .add_message::<DamageReceiveEvent>()
        .add_message::<PlayerInputEvent<PerformAction>>()
        .add_message::<crate::game::stealth::MarkAround>()
        .add_message::<crate::game::hostility::Strike>()
        .add_message::<crate::game::ground::Plant>()
        .add_message::<crate::game::trace::Put>()
        .add_message::<crate::game::disguise::Finished>()
        .add_systems(Update, crate::game::action::handle_action);
    #[cfg(feature = "riding-horses")]
    {
        game.app.add_message::<PlayerInputEvent<silkroad_protocol::movement::PlayerMovementRequest>>();
        crate::game::mounts::install(&mut game.app);
    }
    let (owner, peer) = game.join(1, &[(17, cart_scroll())]);
    let (viewer, other) = game.join(2, &[]);
    let object = *game.app.world().get::<GameEntity>(owner).unwrap();
    game.app
        .world_mut()
        .get_mut::<Visibility>(viewer)
        .unwrap()
        .entities_in_radius
        .insert(EntityReference(owner, object));
    let mut loaded = cart(3);
    loaded.bag.set(0, Some(goods(30, 40)));
    game.app.world_mut().entity_mut(owner).insert((
        PetKeeper::new([loaded]),
        ActiveStatusEffects::default(),
        SkillBook::new(&[(983, 1), (984, 1)]),
    ));
    game.app.world_mut().get_mut::<Player>(owner).unwrap().user.job = 1;
    let cast = |ref_id| {
        PerformAction::Do(DoActionType::UseSkill {
            ref_id,
            target: ActionTarget::None,
        })
    };
    game.send(owner, cast(33047));
    assert!(!game.app.world().get::<PetKeeper>(owner).unwrap().leads_transport());
    dress_for_test(game.app.world_mut(), owner, 3);
    game.send(owner, cast(33048));
    assert!(!game.app.world().get::<PetKeeper>(owner).unwrap().leads_transport());
    let refusals = |peer: &skrillax_server::DetachedPeer| {
        std::iter::from_fn(|| peer.sent()).filter_map(|packet| packet.into_packet().ok())
            .filter_map(|update| match update {
                silkroad_protocol::combat::PerformActionUpdate::Failure(error, 0x30) => Some(error),
                _ => None,
            }).collect::<Vec<_>>()
    };
    refusals(&peer);
    game.last_blow(owner);
    game.send(owner, cast(33047));
    assert_eq!(refusals(&peer), [PerformActionError::InBattle]);
    assert!(!game.app.world().get::<PetKeeper>(owner).unwrap().leads_transport());
    game.wait(20_000);
    for (skill, model) in [(33047, 35755), (33054, 35752)] {
        game.send(owner, cast(skill));
        let pets = game.app.world().resource::<Companions>();
        let uid = pets
            .shown_pet(owner, CALLED)
            .expect("instrument summoned a visible vehicle");
        assert_eq!(pets.usable_transport(owner).unwrap().0, CALLED);
        if skill == 33047 {
            let mut keeper = game.app.world_mut().get_mut::<PetKeeper>(owner).unwrap();
            let mut called = keeper.get(CALLED).unwrap().clone();
            called.bag.set(3, Some(goods(31, 12)));
            keeper.put(called);
        } else {
            let keeper = game.keeper(owner);
            assert!(keeper.get(CALLED).unwrap().bag.get(3).is_none());
            assert!(keeper.has_bugle_cart());
        }
        assert!(
            sent(&peer)
                .iter()
                .any(|p| matches!(p, Sent::Window(w) if w.vehicle == uid
            && w.reference == model && w.source.is_none() && w.inventory_slots == 28))
        );
        assert!(
            sent(&other)
                .iter()
                .any(|p| matches!(p, Sent::Transport(id) if *id == uid))
        );
        game.app
            .world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs(2));
        game.send(owner, cast(if skill == 33047 { 33054 } else { 33047 }));
        assert_eq!(
            game.app.world().resource::<Companions>().shown_pet(owner, CALLED),
            Some(uid)
        );
        #[cfg(feature = "riding-horses")]
        {
            use crate::agent::goal::GoalTracker;
            use silkroad_protocol::mounts::RideRequest;
            game.app.world_mut().entity_mut(owner).insert(GoalTracker::default());
            game.send(owner, RideRequest { vehicle: uid, mounted: true });
            assert!(game.app.world().resource::<crate::game::mounts::Rides>().on_transport(owner));
            let pickup = |id| PerformAction::Do(DoActionType::PickupItem { target: ActionTarget::Entity(id) });
            let id = 100_000 + skill;
            game.drop_item(id, 1000.0, cart_scroll(), None);
            game.send(owner, pickup(id));
            assert!(!game.app.world().get::<GoalTracker>(owner).unwrap().has_goal());
            game.drop_item(id + 1, 1000.0, goods(30, 40), None);
            game.send(owner, pickup(id + 1));
            assert!(game.app.world().get::<GoalTracker>(owner).unwrap().should_notify());
            game.app.world_mut().get_mut::<GoalTracker>(owner).unwrap().reset();
            game.send(owner, RideRequest { vehicle: uid, mounted: false });
            game.send(owner, pickup(id + 1));
            assert!(game.app.world().get::<GoalTracker>(owner).unwrap().should_notify());
            game.app.world_mut().get_mut::<GoalTracker>(owner).unwrap().reset();
        }
        game.send(owner, PetReleaseRequest { pet: uid });
        if skill == 33047 {
            game.answer(crate::persistence::WriteOutcome::Stored);
        }
        let keeper = game.app.world().get::<PetKeeper>(owner).unwrap();
        assert!(!keeper.leads_transport());
        assert!(keeper.get(CALLED).is_none());
        assert_eq!(keeper.get(CART).unwrap().bag.get(0).unwrap().stack_size(), 40);
        assert!(
            sent(&other)
                .iter()
                .any(|p| matches!(p, Sent::Despawn(id) if *id == uid))
        );
    }
}
