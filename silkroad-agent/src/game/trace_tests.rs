use super::*;
use crate::comp::{visibility::Visibility, Health};
use crate::game::stealth::Hidden;
use crate::game::status::tests::dummy_skill;
use silkroad_data::skilldata::SkillType;
use silkroad_game_base::{GlobalPosition, Heading};
use silkroad_protocol::combat::ActionTarget;
use skrillax_server::{Connection, DetachedPeer};
use std::num::NonZeroU32;

fn at(x: f32) -> Position {
    Position::new(GlobalPosition(cgmath::Vector3::new(10_000. + x, 0., 10_000.)), Heading(0.))
}

fn skill(distance: u32, max_links: u8) -> &'static RefSkillData {
    let mut skill = dummy_skill(SkillType::Action, vec![
        SkillParam::Extension { tag: "hntp".into(), values: vec![] },
        SkillParam::Linked { level: 13, distance: NonZeroU32::new(distance), max_links, damage_share: false },
        SkillParam::Duration(60_000),
    ]);
    skill.ref_id = 7949;
    Box::leak(Box::new(skill))
}

struct Field {
    app: App,
    people: Vec<(Entity, DetachedPeer)>,
}

#[derive(Debug, PartialEq)]
enum Told { Start(u32), Place(u32), End(u32) }
use Told::*;

impl Field {
    fn new() -> Self {
        let mut app = App::new();
        app.init_resource::<Time>().init_resource::<ActionIdCounter>().init_resource::<Traces>()
            .add_message::<Put>().add_message::<PlayerInputEvent<PerformAction>>().add_systems(Update, run);
        let people = (1..=4).map(|uid| {
            let (connection, peer) = Connection::detached();
            let id = GameEntity { unique_id: uid, ref_id: 1907 };
            let entity = app.world_mut().spawn((Client(connection), id, Player::for_test("player"), at(uid as f32), Health::new(1),
                Visibility::with_radius(500.))).id();
            (entity, peer)
        }).collect();
        Self { app, people }
    }

    fn mark(&mut self, target: usize, skill: &'static RefSkillData) {
        let [caster, target] = [0, target].map(|i| self.people[i].0);
        self.app.world_mut().write_message(Put { caster, target, skill });
    }

    fn pass(&mut self, ms: u64) -> Vec<Told> {
        self.app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(ms));
        self.app.update();
        for (_, peer) in &self.people[1..] {
            assert!(peer.sent().is_none(), "only the caster hears of it");
        }
        std::iter::from_fn(|| self.people[0].1.sent()).map(|packet| {
            if let Some(start) = packet.as_packet::<TraceStarted>() {
                Start(start.target)
            } else if let Some(place) = packet.as_packet::<TracePosition>() {
                Place(place.entity)
            } else {
                End(packet.as_packet::<SingleBuffRemoved>().unwrap().token)
            }
        }).collect()
    }

    fn go(&mut self, who: usize, x: f32) {
        *self.app.world_mut().get_mut::<Position>(self.people[who].0).unwrap() = at(x);
    }

    fn token(&self) -> u32 {
        self.app.world().resource::<Traces>().0[&self.people[0].0][0].token
    }
}

#[test]
fn the_caster_hears_once_a_second_of_a_target_that_moves() {
    let mut field = Field::new();
    field.mark(1, skill(1_000, 1));
    assert_eq!(field.pass(10), [Start(2), Place(2)]);
    assert_eq!(field.pass(5_000), [], "it stands still");
    field.go(1, 50.);
    assert_eq!(field.pass(10), [Place(2)]);
    field.go(1, 60.);
    assert_eq!(field.pass(900), []);
    assert_eq!(field.pass(100), [Place(2)]);
    let token = field.token();
    assert_eq!(field.pass(53_990), [End(token)], "after the time of the skill");
    field.go(1, 70.);
    assert_eq!(field.pass(5_000), []);
}

#[test]
fn a_trace_ends_out_of_range_at_death_and_when_somebody_is_gone() {
    for case in ["range", "copy", "target dead", "target gone", "caster dead", "caster loads", "cancel link", "cancel buff", "caster gone"] {
        let mut field = Field::new();
        field.mark(1, skill(1_000, 1));
        assert_eq!(field.pass(10).len(), 2);
        let (token, [caster, target]) = (field.token(), [0, 1].map(|i| field.people[i].0));
        let world = field.app.world_mut();
        let cancel = |action| PlayerInputEvent::new(caster, PerformAction::Do(action));
        match case {
            "range" => *world.get_mut::<Position>(target).unwrap() = at(1_002.),
            "target dead" => { world.entity_mut(target).insert(Dead); },
            "target gone" => { world.despawn(target); },
            "caster dead" => { world.entity_mut(caster).insert(Dead); },
            "caster loads" => { world.entity_mut(caster).insert(Recovery::for_test()); },
            "caster gone" => { world.despawn(caster); },
            "cancel link" => { world.write_message(cancel(DoActionType::CancelLink { ref_id: 7949, token })); },
            "cancel buff" => { world.write_message(cancel(DoActionType::CancelBuff { ref_id: 7949, target: ActionTarget::None })); },
            _ => continue,
        }
        if case == "caster gone" {
            field.app.update();
        } else {
            assert_eq!(field.pass(10), [End(token)], "{case}");
        }
        assert!(field.app.world().resource::<Traces>().0.is_empty(), "{case}");
    }
}

#[test]
fn hiding_and_loading_give_no_place_away() {
    let mut field = Field::new();
    field.mark(1, skill(1_000, 1));
    field.pass(10);
    let target = field.people[1].0;
    field.app.world_mut().entity_mut(target).insert(Hidden::for_test());
    field.go(1, 50.);
    assert_eq!(field.pass(2_000), []);
    // A caster who finds the hidden player sees the place as well.
    let seen = EntityReference(target, *field.app.world().get::<GameEntity>(target).unwrap());
    field.app.world_mut().get_mut::<Visibility>(field.people[0].0).unwrap().entities_in_radius.insert(seen);
    assert_eq!(field.pass(10), [Place(2)]);
    field.app.world_mut().entity_mut(target).remove::<Hidden>().insert(Recovery::for_test());
    field.go(1, 60.);
    assert_eq!(field.pass(2_000), []);
    field.app.world_mut().entity_mut(target).remove::<Recovery>();
    assert_eq!(field.pass(10), [Place(2)]);
}

#[test]
fn a_new_mark_renews_the_old_one_or_ends_the_oldest() {
    let mut field = Field::new();
    let skill = skill(1_000, 2);
    field.mark(1, skill);
    field.pass(10);
    let first = field.token();
    field.mark(1, skill);
    assert_eq!(field.pass(10), [End(first), Start(2), Place(2)]);
    let second = field.token();
    field.mark(2, skill);
    assert_eq!(field.pass(10), [Start(3), Place(3)]);
    field.mark(3, skill);
    assert_eq!(field.pass(10), [End(second), Start(4), Place(4)]);
}

/// The mark carries a name. After a change of the outfit it would tell which
/// player stands behind an alias, or which alias a player has.
#[test]
fn putting_an_outfit_on_or_off_ends_the_mark_before_any_place() {
    use crate::comp::inventory::PlayerInventory;
    use crate::game::jobs::dress_for_test;
    for undresses in [false, true] {
        let mut field = Field::new();
        let target = field.people[1].0;
        let dress = |field: &mut Field, on: bool| {
            let world = field.app.world_mut();
            world.entity_mut(target).insert(PlayerInventory::for_test(20));
            if on {
                dress_for_test(world, target, 3);
            }
        };
        dress(&mut field, undresses);
        field.mark(1, skill(1_000, 1));
        assert_eq!(field.pass(10), [Start(2), Place(2)]);
        let token = field.token();
        // The change comes with a loading screen.
        dress(&mut field, !undresses);
        field.app.world_mut().entity_mut(target).insert(Recovery::for_test());
        field.go(1, 50.);
        assert_eq!(field.pass(2_000), [End(token)], "undresses: {undresses}");
        field.app.world_mut().entity_mut(target).remove::<Recovery>();
        assert_eq!(field.pass(2_000), []);
        assert!(field.app.world().resource::<Traces>().0.is_empty());
    }
}
