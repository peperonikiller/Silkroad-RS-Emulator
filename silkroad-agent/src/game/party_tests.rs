//! Every refusal of an invitation or a listing names its reason.
use super::*;
use crate::chat::fixture::{player, received};
use crate::comp::EntityReference;
use crate::game::exchange::Exchanges;
use crate::game::prompts::{Owner, Reply};
use crate::game::revival::Offers;
use silkroad_game_base::{GlobalPosition, Heading};
use skrillax_server::{Connection, DetachedPeer};

struct Game {
    app: App,
    people: Vec<(Entity, DetachedPeer)>,
}

/// Players 0 to 9 with the IDs 100 to 109. Everybody sees everybody but 9.
fn game() -> Game {
    let mut app = App::new();
    app.init_resource::<Parties>()
        .init_resource::<Directory>()
        .init_resource::<EntityLookup>()
        .init_resource::<Time>()
        .init_resource::<Time<Real>>()
        .init_resource::<Offers>()
        .init_resource::<Exchanges>()
        .add_message::<Reply>()
        .add_message::<ClientDisconnectedEvent>()
        .add_message::<PlayerInputEvent<PartyCreateRequest>>()
        .add_message::<PlayerInputEvent<PartyInviteRequest>>()
        .add_message::<PlayerInputEvent<PartyLeaveRequest>>()
        .add_message::<PlayerInputEvent<PartyKickRequest>>()
        .add_message::<PlayerInputEvent<PartyAppointRequest>>()
        .add_message::<PlayerInputEvent<PartyMatchingApply>>()
        .add_message::<PlayerInputEvent<PartyMatchingAnswer>>()
        .add_message::<PlayerInputEvent<PartyMatchingPublish>>()
        .add_message::<PlayerInputEvent<PartyMatchingEdit>>()
        .add_message::<PlayerInputEvent<PartyMatchingDelete>>()
        .add_message::<PlayerInputEvent<PartyMatchingListRequest>>()
        .add_message::<PlayerInputEvent<PartyMatchingInspect>>()
        .add_systems(Update, (invitations, appoint, matching, matching_joins).chain())
        .add_systems(Last, departures);
    let ids: Vec<_> = (0..10).map(|i| GameEntity { unique_id: 100 + i, ref_id: 1907 }).collect();
    let people: Vec<_> = ids
        .iter()
        .map(|&id| {
            let (connection, peer) = Connection::detached();
            let place = GlobalPosition(cgmath::Vector3::new(2000.0, 0.0, 2000.0));
            let entity = app
                .world_mut()
                .spawn((
                    Client(connection),
                    player(id.unique_id, &format!("P{}", id.unique_id)),
                    id,
                    Leveled::new(20, 20),
                    Health::new(100),
                    Mana::with_max(100),
                    Position::new(place, Heading(0.0)),
                    MasteryKnowledge::new(&[]),
                ))
                .id();
            app.world_mut().resource_mut::<EntityLookup>().add_entity(id.unique_id, entity);
            (entity, peer)
        })
        .collect();
    for (own, _) in &people {
        let mut near = Visibility::with_radius(100.0);
        near.entities_in_radius = people[..9]
            .iter()
            .zip(&ids)
            .filter(|((e, _), _)| e != own)
            .map(|((e, _), id)| EntityReference(*e, *id))
            .collect();
        app.world_mut().entity_mut(*own).insert(near);
    }
    Game { app, people }
}

impl Game {
    fn send<T: Send + Sync + 'static>(&mut self, i: usize, input: T) {
        let player = self.people[i].0;
        self.app.world_mut().write_message(PlayerInputEvent::new(player, input));
        self.app.update();
    }

    fn form(&mut self, members: &[usize], settings: u8) -> u32 {
        let members: Vec<_> = members.iter().map(|&i| self.people[i].0).collect();
        self.app.world_mut().resource_mut::<Parties>().form_for_test(&members, settings)
    }

    fn level(&mut self, i: usize, level: u8) {
        self.app.world_mut().entity_mut(self.people[i].0).insert(Leveled::new(level, level));
    }

    fn reply(&mut self, i: usize, input: InvitationAnswer) {
        let player = self.people[i].0;
        self.app.world_mut().write_message(Reply { player, owner: Owner::Party, input });
        self.app.update();
    }

    fn wait(&mut self, seconds: u64) {
        self.app.world_mut().resource_mut::<Time<Real>>().advance_by(Duration::from_secs(seconds));
        self.app.update();
    }

    fn create(&mut self, i: usize, target: u32, settings: u8) -> Vec<PartyCreateResponse> {
        self.send(i, PartyCreateRequest { target, settings });
        received(&self.people[i].1)
    }

    fn invite(&mut self, i: usize, target: u32) -> Option<u16> {
        self.send(i, PartyInviteRequest { target });
        received(&self.people[i].1).into_iter().find_map(|answer| match answer {
            PartyInviteResponse::Failure { reason } => Some(reason),
            PartyInviteResponse::Success => None,
        })
    }

    fn publish(&mut self, i: usize, settings: u8, min_level: u8, max_level: u8) -> Result<u32, u16> {
        let details = PartyMatchingSettings { settings, purpose: 0, min_level, max_level, title: "Hunt".into() };
        self.send(i, PartyMatchingPublish { form: PartyMatchingForm { listing: 0, party: 0, details } });
        match received::<PartyMatchingPublished>(&self.people[i].1).remove(0).result {
            PartyMatchingFormResult::Success { form } => Ok(form.listing),
            PartyMatchingFormResult::Failure { reason } => Err(reason),
        }
    }

    fn apply(&mut self, i: usize, listing: u32) -> Option<u16> {
        self.send(i, PartyMatchingApply { listing });
        received(&self.people[i].1).into_iter().find_map(|answer| match answer {
            PartyMatchingResult::Failure { reason } => Some(reason),
            _ => None,
        })
    }

    fn delete(&mut self, i: usize, listing: u32) -> Option<u16> {
        self.send(i, PartyMatchingDelete { listing });
        received(&self.people[i].1).into_iter().find_map(|answer| match answer {
            PartyMatchingDeleted::Failure { reason } => Some(reason),
            _ => None,
        })
    }

    fn join_failures(&self, i: usize) -> Vec<u16> {
        received(&self.people[i].1)
            .into_iter()
            .filter_map(|answer| match answer {
                PartyJoinResponse::Failure { reason } => Some(reason),
                _ => None,
            })
            .collect()
    }
}

const fn no(reason: u16) -> PartyCreateResponse {
    PartyCreateResponse::Failure { reason }
}

#[test]
fn only_a_founder_from_level_five_creates_or_lists_a_party() {
    let mut game = game();
    game.level(0, 4);
    assert_eq!(game.create(0, 101, 3), [no(0x2c0a)]);
    assert_eq!(game.invite(0, 101), Some(0x2c0a), "the short way founds a party too");
    assert_eq!(game.publish(0, 3, 1, 90), Err(0x2c1e));
    assert!(received::<PartyInvitation>(&game.people[1].1).is_empty());
    game.level(0, 5);
    // The rule is about who creates it. A beginner may join.
    game.level(1, 1);
    assert_eq!(game.create(0, 101, 3), []);
    assert!(matches!(
        received(&game.people[1].1)[..],
        [PartyInvitation::Create { inviter: 100, settings: 3 }]
    ));
    game.reply(1, InvitationAnswer::Accept { answer: 1 });
    assert_eq!(received::<PartyCreateResponse>(&game.people[0].1), [PartyCreateResponse::Success { own_uid: 100 }]);
}

#[test]
fn a_refused_invitation_names_the_reason() {
    let mut game = game();
    game.form(&[1, 2], 3);
    for (target, reason) in [(101, 0x2c18), (109, 0x0004), (999, 0x2c0f), (100, 0x2c0f)] {
        assert_eq!(game.create(0, target, 3), [no(reason)], "{target}");
    }
    assert_eq!(game.publish(3, 3, 1, 90).map(|_| ()), Ok(()));
    assert_eq!(game.create(0, 103, 3), [no(0x2c25)]);
    assert_eq!(game.create(0, 104, 8), [no(0x0005)]);
    assert_eq!(game.create(1, 104, 3), [no(0x2c1b)]);
    // Only the leader, without the option for all members.
    assert_eq!(game.invite(2, 104), Some(0x2c1d));
    assert_eq!(game.create(0, 104, 3), []);
    // One question at a time, for both sides.
    assert_eq!(game.create(0, 105, 3), [no(0x2c06)]);
    assert_eq!(game.invite(1, 104), Some(0x2c06));
}

#[test]
fn a_full_party_says_how_many_fit() {
    let mut game = game();
    game.form(&[0, 1, 2, 3], 2);
    assert_eq!(game.invite(0, 104), Some(0x2c14));
    let mut game = self::game();
    game.form(&[0, 1, 2, 3, 4, 5, 6, 7], 1);
    assert_eq!(game.invite(0, 108), Some(0x2c13));
}

#[test]
fn declined_and_unanswered_invitations_differ() {
    let mut game = game();
    assert_eq!(game.create(0, 101, 3), []);
    game.reply(1, InvitationAnswer::Decline { reason: 0 });
    assert_eq!(received::<PartyCreateResponse>(&game.people[0].1), [no(0x2c0c)]);
    assert_eq!(game.create(0, 101, 3), []);
    game.wait(31);
    assert_eq!(received::<PartyCreateResponse>(&game.people[0].1), [no(0x2c10)]);
    // The question of the other client closes with it.
    assert_eq!(game.join_failures(1), [0x2c10]);

    game.form(&[2, 3], 3);
    assert_eq!(game.invite(2, 104), None);
    game.reply(4, InvitationAnswer::Decline { reason: 0 });
    let answers: Vec<PartyInviteResponse> = received(&game.people[2].1);
    assert!(matches!(answers[..], [PartyInviteResponse::Failure { reason: 0x2c17 }]));
}

#[test]
fn an_inviter_who_leaves_takes_the_question_along() {
    let mut game = game();
    assert_eq!(game.create(0, 101, 3), []);
    let inviter = game.people[0].0;
    game.app.world_mut().write_message(ClientDisconnectedEvent(inviter));
    game.app.update();
    assert_eq!(game.join_failures(1), [0x2c10]);
    assert_eq!(game.create(2, 101, 3), [], "the player can be asked again");
}

#[test]
fn an_answer_checks_the_party_again() {
    let mut game = game();
    game.form(&[0, 1, 2], 2);
    assert_eq!(game.invite(0, 104), None);
    let (id, late) = (1, game.people[3].0);
    game.app.world_mut().resource_mut::<Parties>().join_for_test(id, late);
    game.reply(4, InvitationAnswer::Accept { answer: 1 });
    let answers: Vec<PartyInviteResponse> = received(&game.people[0].1);
    assert!(matches!(answers[..], [PartyInviteResponse::Failure { reason: 0x2c14 }]));
    assert_eq!(game.join_failures(4), [0x2c14]);
}

#[test]
fn party_matching_names_the_reason() {
    let mut game = game();
    assert_eq!(game.publish(0, 3, 30, 20), Err(0x0005));
    let listing = game.publish(0, 2, 15, 25).unwrap();
    assert_eq!(game.publish(0, 2, 15, 25), Err(0x2c1b));
    game.level(1, 30);
    assert_eq!(game.apply(1, listing), Some(0x2c1e));
    assert_eq!(game.apply(1, 77), Some(0x2c1c));
    game.form(&[2, 3], 3);
    assert_eq!(game.apply(3, listing), Some(0x2c18));
    assert_eq!(game.publish(3, 3, 1, 90), Err(0x2c1d));
    assert_eq!(game.delete(4, listing), Some(0x2c1d));
    assert_eq!(game.delete(4, 77), Some(0x2c1c));
    assert_eq!(game.apply(4, listing), None);
    assert_eq!(game.apply(4, listing), Some(0x2c1f));
    assert_eq!(game.apply(5, listing), Some(0x2c06), "the leader has a question open");
    for i in [6, 7, 8] {
        let member = game.people[i].0;
        game.app.world_mut().resource_mut::<Parties>().join_for_test(listing, member);
    }
    assert_eq!(game.apply(5, listing), Some(0x2c14));
}

#[test]
fn appointing_a_leader_names_the_reason() {
    let mut game = game();
    game.form(&[0, 1], 3);
    for (actor, target, code) in [(1, 100, 0x2c1d), (2, 100, 0x2c1c), (0, 102, 0x2c0f)] {
        game.send(actor, PartyAppointRequest { target });
        let answers: Vec<PartyAppointResponse> = received(&game.people[actor].1);
        assert!(matches!(answers[..], [PartyAppointResponse::Failure { reason }] if reason == code), "{actor}");
    }
}

/// The client asks for neither in there, so the server decides it too.
#[test]
fn nobody_leaves_the_party_inside_the_dungeon_of_shadows() {
    use silkroad_protocol::dungeon::{BattlefieldNews, BattlefieldNotice, ShadowsNotice};
    let mut game = game();
    game.form(&[0, 1, 2], 0);
    let size = |game: &Game| game.app.world().resource::<Parties>().members(game.people[0].0).map_or(0, <[Entity]>::len);
    let town = *game.app.world().get::<Position>(game.people[1].0).unwrap();
    let there = silkroad_game_base::LocalPosition(0x801a.into(), cgmath::Vector3::new(958., -134., 1213.)).to_global();
    let copy = crate::comp::pos::Copied::new(std::num::NonZeroU32::new(1).unwrap(), town.position());
    let inside = Position::new(there, Heading(0.)).inside(copy);
    game.app.world_mut().entity_mut(game.people[1].0).insert(inside);
    game.send(1, PartyLeaveRequest);
    assert_eq!(received::<ShadowsNotice>(&game.people[1].1), [ShadowsNotice::CannotLeaveParty]);
    game.send(0, PartyKickRequest { target: 101 });
    assert_eq!(received::<ShadowsNotice>(&game.people[0].1), [ShadowsNotice::CannotDismiss]);
    assert_eq!(size(&game), 3);
    // A battlefield has one text for both.
    let there = silkroad_game_base::LocalPosition(27091.into(), cgmath::Vector3::new(800., 800., 950.)).to_global();
    game.app.world_mut().entity_mut(game.people[1].0).insert(Position::new(there, Heading(0.)).inside(copy));
    game.send(1, PartyLeaveRequest);
    game.send(0, PartyKickRequest { target: 101 });
    for person in [0, 1] {
        assert_eq!(received::<BattlefieldNotice>(&game.people[person].1), [BattlefieldNotice::new(BattlefieldNews::PartyIsFixed)]);
    }
    assert_eq!(size(&game), 3);
    // Outside everything is as before, and a lost connection always ends it.
    game.send(2, PartyLeaveRequest);
    assert_eq!(size(&game), 2);
    game.app.world_mut().write_message(ClientDisconnectedEvent(game.people[1].0));
    game.app.update();
    assert_eq!(size(&game), 0);
}
