use super::free_pvp::Fighters;
use super::jobs::side_of;
use crate::agent::state::Dead;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::config::GameConfig;
use crate::event::{ClientDisconnectedEvent, DamageOrigin, DamageReceiveEvent};
use crate::input::PlayerInputEvent;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use silkroad_protocol::auth::{CancelLogoutResponse, LogoutFinished, LogoutMode, LogoutResponse, LogoutResult};
use std::collections::HashMap;
use std::time::Duration;

/// Local rule for both jobs, including on foot with no cargo.
const JOB_LOGOUT_SECS: u8 = 60;
/// "Cannot close the game during combat." The client shows it for this code in B005 (00CD88DF).
const IN_COMBAT: u16 = 0x0801;
/// A local choice. The client does not say how long after a blow a combat lasts.
const COMBAT: Duration = Duration::from_secs(10);
/// The texts for boarding, summoning and taking off a job outfit name these 20 seconds
/// (E40B, 1878, 1848). Independent of the logout lock.
const AFTER_FIGHT: Duration = Duration::from_secs(20);

pub(crate) enum ExitCommand {
    Begin(LogoutMode),
    Cancel,
}

#[derive(Component)]
#[component(storage = "SparseSet")]
pub(crate) struct Logout(Timer);

/// A temporary in-world restriction. A lost connection still closes normally.
#[derive(Component)]
pub(crate) struct StaffHold(pub Duration);

impl Logout {
    pub(crate) fn new(logout_duration: Duration) -> Self {
        Logout(Timer::new(logout_duration, TimerMode::Once))
    }

    pub(crate) fn from_seconds(seconds: u64) -> Self {
        Self::new(Duration::from_secs(seconds))
    }
}

/// When each player last gave or took a blow. Damage over time is no blow.
#[derive(Resource, Default)]
pub(crate) struct Combats(HashMap<Entity, Duration>);

impl Combats {
    pub(super) fn just_fought(&self, player: Entity, now: Duration) -> bool {
        self.0.get(&player).is_some_and(|blow| now.saturating_sub(*blow) < AFTER_FIGHT)
    }

    #[cfg(test)]
    pub(super) fn strike_for_test(&mut self, player: Entity, now: Duration) {
        self.0.insert(player, now);
    }

    fn fighting(&self, player: Entity, now: Duration) -> bool {
        self.0.get(&player).is_some_and(|blow| now.saturating_sub(*blow) < COMBAT)
    }
}

/// Whether somebody fought a moment ago. Some tests have no fights.
#[derive(SystemParam)]
pub(crate) struct Fights<'w> {
    combats: Option<Res<'w, Combats>>,
    time: Option<Res<'w, Time>>,
}

impl Fights<'_> {
    /// For 20 seconds after the last blow, given or taken.
    pub(super) fn recent(&self, player: Entity) -> bool {
        self.combats.as_ref().zip(self.time.as_ref()).is_some_and(|(combats, time)| combats.just_fought(player, time.elapsed()))
    }
}

pub(crate) fn note_combat(
    mut blows: MessageReader<DamageReceiveEvent>,
    fighters: Fighters,
    time: Res<Time>,
    mut combats: ResMut<Combats>,
) {
    let now = time.elapsed();
    combats.0.retain(|_, blow| now.saturating_sub(*blow) < COMBAT.max(AFTER_FIGHT));
    for blow in blows.read() {
        if blow.attack.origin == DamageOrigin::Periodic || !fighters.allowed(blow.source.0, blow.target.0) {
            continue;
        }
        for fighter in [blow.source.0, blow.target.0] {
            if fighters.is_player(fighter) {
                combats.0.insert(fighter, now);
            }
        }
    }
}

/// Seconds until the game closes.
fn countdown(settings: &GameConfig, bag: Option<&PlayerInventory>) -> u8 {
    if bag.is_some_and(|bag| side_of(bag).is_some()) {
        JOB_LOGOUT_SECS
    } else {
        settings.logout_duration
    }
}

pub(crate) fn handle_logout(
    query: Query<(Entity, &Client, Option<&PlayerInventory>, Has<Dead>, Option<&StaffHold>)>,
    real: Option<Res<Time<Real>>>,
    settings: Res<GameConfig>,
    combats: Res<Combats>,
    time: Res<Time>,
    mut cmd: Commands,
    mut reader: MessageReader<PlayerInputEvent<ExitCommand>>,
) {
    for event in reader.read() {
        let Ok((entity, client, bag, dead, hold)) = query.get(event.player) else {
            continue;
        };
        match event.input {
            ExitCommand::Begin(_) if hold.is_some_and(|hold| real.as_ref().is_some_and(|now| now.elapsed() < hold.0)) => {
                client.send(LogoutResponse::new(LogoutResult::error(IN_COMBAT)));
            }
            ExitCommand::Begin(_) if !dead && combats.fighting(entity, time.elapsed()) => {
                client.send(LogoutResponse::new(LogoutResult::error(IN_COMBAT)));
            }
            ExitCommand::Begin(mode) => {
                let seconds = countdown(&settings, bag);
                tracing::info!(player = ?entity, seconds, "Exit requested");
                client.send(LogoutResponse::new(LogoutResult::success(seconds.into(), mode)));
                cmd.entity(entity).try_insert(Logout::from_seconds(seconds.into()));
            }
            ExitCommand::Cancel => {
                tracing::info!(player = ?entity, "Exit cancelled");
                // Idempotent, including when both requests are still deferred.
                cmd.entity(entity).try_remove::<Logout>();
                client.send(CancelLogoutResponse::Success);
            }
        }
    }
}

pub(crate) fn tick_logout(
    mut query: Query<(Entity, &Client, &mut Logout)>,
    time: Res<Time>,
    mut writer: MessageWriter<ClientDisconnectedEvent>,
) {
    let delta = time.delta();
    for (entity, client, mut logout) in query.iter_mut() {
        logout.0.tick(delta);
        if logout.0.just_finished() {
            client.send(LogoutFinished);
            writer.write(ClientDisconnectedEvent(entity));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comp::monster::Monster;
    use crate::comp::player::Player;
    use crate::comp::{EntityReference, GameEntity};
    use crate::event::{DamageHitInstance, SkillDefinition};
    use silkroad_definitions::rarity::EntityRarityType;
    use skrillax_server::{Connection, DetachedPeer};

    fn app() -> App {
        let mut app = App::new();
        app.insert_resource(GameConfig { logout_duration: 5, ..Default::default() })
            .init_resource::<Time>()
            .init_resource::<Combats>()
            .add_message::<PlayerInputEvent<ExitCommand>>()
            .add_message::<DamageReceiveEvent>()
            .add_message::<ClientDisconnectedEvent>()
            .add_systems(Update, (note_combat, handle_logout, tick_logout).chain());
        app
    }

    fn join(app: &mut App) -> (Entity, DetachedPeer) {
        let (connection, peer) = Connection::detached();
        let bag = PlayerInventory::for_test(20);
        (app.world_mut().spawn((Client(connection), Player::for_test("Trader"), bag)).id(), peer)
    }

    /// Seconds of the countdown, or the reason against it.
    fn leave(app: &mut App, player: Entity, peer: &DetachedPeer) -> Result<u32, u16> {
        app.world_mut().resource_mut::<Time>().advance_by(Duration::ZERO);
        app.world_mut().write_message(PlayerInputEvent::new(player, ExitCommand::Begin(LogoutMode::Logout)));
        app.update();
        let answers = crate::chat::fixture::received::<LogoutResponse>(peer);
        assert_eq!(answers.len(), 1);
        match answers[0].result {
            LogoutResult::Success { seconds_to_logout, .. } => Ok(seconds_to_logout),
            LogoutResult::Failure { error } => Err(error),
        }
    }

    fn closed(app: &mut App, seconds: u64) -> bool {
        app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(seconds));
        app.update();
        app.world_mut().resource_mut::<Messages<ClientDisconnectedEvent>>().drain().count() > 0
    }

    #[test]
    fn gm_controls_logout_hold_expires_at_deadline() {
        let mut app = app();
        app.init_resource::<Time<Real>>();
        let (player, peer) = join(&mut app);
        let duration = Duration::from_secs(12);
        app.world_mut().entity_mut(player).insert(StaffHold(duration));
        assert_eq!(leave(&mut app, player, &peer), Err(IN_COMBAT));
        assert!(app.world().get::<Logout>(player).is_none());
        app.world_mut().resource_mut::<Time<Real>>().advance_by(duration);
        assert_eq!(leave(&mut app, player, &peer), Ok(5));
    }

    #[test]
    fn equipped_job_outfit_alone_sets_the_one_minute_timer() {
        use crate::game::companions::PetKeeper;
        for (outfit, loaded, seconds) in [
            (None, false, 5), (None, true, 5),
            (Some(2), false, 60), (Some(3), false, 60),
            (Some(7), true, 60), (Some(2), true, 60),
        ] {
            let mut app = app();
            let (player, peer) = join(&mut app);
            if let Some(kind) = outfit {
                crate::game::jobs::dress_for_test(app.world_mut(), player, kind);
            }
            if loaded {
                app.world_mut().entity_mut(player).insert(PetKeeper::loaded_for_test());
            }
            assert_eq!(leave(&mut app, player, &peer), Ok(seconds));
            assert!(!closed(&mut app, u64::from(seconds) - 1));
            assert!(closed(&mut app, 1));
        }
    }

    #[test]
    fn warlock_ticks_do_not_extend_logout_or_job_restrictions() {
        use crate::comp::{Health, pos::Position};
        use crate::game::{party::Parties, pulses};
        use silkroad_data::skilldata::{SkillParam, SkillType};
        use silkroad_game_base::{GlobalPosition, Heading};

        let mut app = app();
        let place = Position::new(GlobalPosition(cgmath::Vector3::new(10_000., 0., 10_000.)), Heading(0.));
        app.init_resource::<Parties>()
            .init_resource::<pulses::Pulses>()
            .insert_resource(crate::ext::Navmesh::flat_for_test(place.position().region()))
            .add_systems(Update, pulses::tick.before(note_combat));
        let (player, peer) = join(&mut app);
        let caster = GameEntity { unique_id: 1, ref_id: 1 };
        let victim = GameEntity { unique_id: 2, ref_id: 2 };
        app.world_mut().entity_mut(player).insert((caster, place, Health::new(100)));
        let mob = app.world_mut().spawn((
            Monster { target: None, rarity: EntityRarityType::Normal.into() }, victim, place, Health::new(100),
        )).id();
        let mut skill = crate::game::status::tests::dummy_skill(
            SkillType::Action, vec![SkillParam::Duration(18_000), SkillParam::Interval(9_000)],
        );
        skill.id = "SKILL_EU_WARLOCK_TEST".into();
        let target = EntityReference(mob, victim);
        let opener = DamageReceiveEvent {
            source: EntityReference(player, caster),
            primary: target,
            target,
            attack: SkillDefinition { origin: DamageOrigin::Direct, skill: Box::leak(Box::new(skill)), instance: 1, prepared: false },
            hits: vec![DamageHitInstance { amount: 5, is_crit: false, is_blocked: false, is_knockdown: false, is_knockback: false }],
            threat_pct: 100,
        };
        app.world_mut().resource_mut::<pulses::Pulses>().damage(Duration::ZERO, &opener, 0);
        app.world_mut().write_message(opener);
        assert_eq!(leave(&mut app, player, &peer), Err(IN_COMBAT));
        assert!(!closed(&mut app, 9));
        assert!(app.world_mut().resource_mut::<Messages<DamageReceiveEvent>>().drain()
            .any(|hit| hit.attack.origin == DamageOrigin::Periodic && hit.hits[0].amount == 5));
        assert_eq!(leave(&mut app, player, &peer), Err(IN_COMBAT));
        assert!(!closed(&mut app, 1));
        assert_eq!(leave(&mut app, player, &peer), Ok(5));
        app.world_mut().entity_mut(player).remove::<Logout>();
        assert!(app.world().resource::<Combats>().just_fought(player, COMBAT));
        assert!(!closed(&mut app, 10));
        assert!(!app.world().resource::<Combats>().just_fought(player, AFTER_FIGHT));
    }

    #[test]
    fn nobody_leaves_during_a_fight() {
        let mut app = app();
        let (player, peer) = join(&mut app);
        let (other, other_peer) = join(&mut app);
        let mob = app.world_mut().spawn(Monster { target: None, rarity: EntityRarityType::Normal.into() }).id();
        let blow = |app: &mut App, source: Entity, target: Entity| {
            let of = |entity| EntityReference(entity, GameEntity { unique_id: 1, ref_id: 1 });
            let skill = Box::leak(Box::new(crate::game::status::tests::dummy_skill(silkroad_data::skilldata::SkillType::Action, vec![])));
            app.world_mut().write_message(DamageReceiveEvent {
                primary: of(target),
                source: of(source),
                target: of(target),
                attack: SkillDefinition { origin: DamageOrigin::Direct, skill, instance: 1, prepared: false },
                hits: vec![],
                threat_pct: 100,
            });
        };
        for (source, target) in [(mob, player), (player, mob)] {
            blow(&mut app, source, target);
            assert_eq!(leave(&mut app, player, &peer), Err(IN_COMBAT));
            assert!(app.world().get::<Logout>(player).is_none());
            assert_eq!(leave(&mut app, other, &other_peer), Ok(5), "only who fights is held");
            app.world_mut().entity_mut(other).remove::<Logout>();
            assert!(!closed(&mut app, COMBAT.as_secs()));
            #[cfg(feature = "riding-horses")]
            {
                let now = app.world().resource::<Time>().elapsed();
                let combats = app.world().resource::<Combats>();
                assert!(combats.just_fought(player, now));
                assert!(!combats.just_fought(other, now));
            }
            assert_eq!(leave(&mut app, player, &peer), Ok(5));
            app.world_mut().entity_mut(player).remove::<Logout>();
        }
        // A blow that is not allowed holds nobody, and the dead may always leave.
        blow(&mut app, other, player);
        assert_eq!(leave(&mut app, player, &peer), Ok(5));
        app.world_mut().entity_mut(player).remove::<Logout>().insert(Dead);
        blow(&mut app, mob, player);
        assert_eq!(leave(&mut app, player, &peer), Ok(5));
    }
}
