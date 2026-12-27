use super::super::spend_item::{bag, ticket};
use super::*;
use crate::chat::fixture::{player, received};
use crate::comp::exp::Leveled;
use crate::comp::mastery::MasteryKnowledge;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::visibility::Visibility;
use crate::comp::{EntityReference, GameEntity, Health, Mana};
use crate::game::block_list::BlockList;
use crate::game::party;
use crate::game::recovery::Recovery;
use crate::world::EntityLookup;
use silkroad_game_base::{GlobalPosition, Heading, SpawningState};
use silkroad_protocol::block_list::BlockKind;
use silkroad_protocol::party::*;
use skrillax_server::{Connection, DetachedPeer};
use std::sync::Arc;
use tokio::runtime::Runtime;
use tokio::sync::oneshot;

struct Game {
    app: App,
    people: Vec<(Entity, DetachedPeer)>,
    _runtime: Arc<Runtime>,
}

/// Players 0 to 7. Everybody sees everybody. The pool points at a closed port.
fn game() -> Game {
    let runtime = Arc::new(Runtime::new().unwrap());
    let _guard = runtime.enter();
    let pool = sqlx::postgres::PgPoolOptions::new()
        .acquire_timeout(Duration::from_millis(100))
        .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
    let mut config = GameConfig::default();
    config.systems.party_extras = true;
    let mut app = App::new();
    app.insert_resource(TaskCreator::from(runtime.clone()))
        .insert_resource::<DbPool>(pool.into())
        .insert_resource(config)
        .init_resource::<ProgressionWrites>()
        .init_resource::<Parties>()
        .init_resource::<Directory>()
        .init_resource::<EntityLookup>()
        .init_resource::<Time>()
        .init_resource::<Time<Real>>()
        .init_resource::<super::super::revival::Offers>()
        .init_resource::<super::super::exchange::Exchanges>()
        .add_message::<Reply>()
        .add_message::<ClientDisconnectedEvent>()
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
        .add_systems(Update, (party::appoint, party::matching, party::matching_joins).chain())
        .add_systems(PostUpdate, party::refresh)
        .add_systems(Last, party::departures);
    install(&mut app);
    let ids: Vec<_> = (0..8).map(|i| GameEntity { unique_id: 100 + i, ref_id: 1907 }).collect();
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
                    bag(&[(20, ticket(40760, TICKETS[0], 2))]),
                ))
                .id();
            app.world_mut().resource_mut::<EntityLookup>().add_entity(id.unique_id, entity);
            (entity, peer)
        })
        .collect();
    for (own, _) in &people {
        let mut near = Visibility::with_radius(100.0);
        near.entities_in_radius =
            people.iter().zip(&ids).filter(|((e, _), _)| e != own).map(|((e, _), id)| EntityReference(*e, *id)).collect();
        app.world_mut().entity_mut(*own).insert(near);
    }
    Game { app, people, _runtime: runtime }
}

impl Game {
    fn e(&self, i: usize) -> Entity {
        self.people[i].0
    }

    fn form(&mut self, members: &[usize]) -> u32 {
        let members: Vec<_> = members.iter().map(|&i| self.e(i)).collect();
        self.app.world_mut().resource_mut::<Parties>().form_for_test(&members, SHARED)
    }

    /// Parties 0+1 and 2+3 with everything already announced.
    fn union(&mut self) -> (u32, u32) {
        let parties = (self.form(&[0, 1]), self.form(&[2, 3]));
        let invite = Invite {
            host: self.e(0),
            guest: self.e(2),
            parties: [parties.0, parties.1],
            options: Some(1),
        };
        self.app.world_mut().resource_mut::<Unions>().join(invite);
        self.app.update();
        self.quiet();
        parties
    }

    fn quiet(&self) {
        self.people.iter().for_each(|(_, peer)| while peer.sent().is_some() {});
    }

    fn send<T: Send + Sync + 'static>(&mut self, i: usize, input: T) {
        let player = self.e(i);
        self.app.world_mut().write_message(PlayerInputEvent::new(player, input));
    }

    fn reply(&mut self, i: usize, input: InvitationAnswer) {
        let player = self.e(i);
        self.app.world_mut().write_message(Reply { player, owner: Owner::Union, input });
    }

    fn state(&mut self, i: usize, state: SpawningState) {
        let player = self.e(i);
        self.app.world_mut().get_mut::<Player>(player).unwrap().character.state = state;
    }

    /// Union messages in order. Moves are left out.
    fn seen(&self, i: usize) -> Vec<String> {
        std::iter::from_fn(|| self.people[i].1.sent())
            .filter_map(|packet| match packet.into_packet::<GroupUpdate>() {
                Ok(GroupUpdate::Union(UnionUpdate::MemberMoved { .. })) | Ok(GroupUpdate::Party(_)) => None,
                Ok(GroupUpdate::Union(update)) => Some(match update {
                    UnionUpdate::Dissolve { reason, .. } => format!("closed {reason:x}"),
                    UnionUpdate::PartyJoined { party } => format!("party {} +{}", party.party, party.members.len()),
                    UnionUpdate::MemberJoined { party, member, .. } => format!("{party} +{}", member.uid),
                    UnionUpdate::PartyLeft { party, .. } => format!("party {party} left"),
                    UnionUpdate::MemberLeft { party, uid, reason, .. } => format!("{party} -{uid} {reason}"),
                    UnionUpdate::HostChanged { leader_uid, .. } => format!("host {leader_uid}"),
                    UnionUpdate::LeaderChanged { party, leader_uid, .. } => format!("{party} led by {leader_uid}"),
                    UnionUpdate::MemberMoved { .. } => unreachable!(),
                }),
                Err(packet) => packet.into_packet::<UnionSnapshot>().ok().map(|snapshot| {
                    let sizes: Vec<_> = snapshot.parties.iter().map(|party| party.members.len()).collect();
                    format!("list {sizes:?}")
                }),
            })
            .collect()
    }

    fn unions(&self) -> usize {
        self.app.world().resource::<Unions>().groups.len()
    }

    fn created(&self, i: usize) -> Vec<UnionResult> {
        received::<UnionCreateResponse>(&self.people[i].1).into_iter().map(|reply| reply.0).collect()
    }

    fn busy(&self, i: usize) -> bool {
        self.app.world().get::<PlayerInventory>(self.e(i)).unwrap().busy()
    }
}

fn failure(reason: u16) -> UnionResult {
    UnionResult::Failure { reason }
}

const CREATE: UnionCreateRequest = UnionCreateRequest { target: 102, options: 1 };

#[test]
fn everything_is_silent_while_the_switch_is_off() {
    let mut game = game();
    game.form(&[0, 1]);
    game.form(&[2, 3]);
    game.app.world_mut().resource_mut::<GameConfig>().systems.party_extras = false;
    game.send(0, CREATE);
    game.app.update();
    game.app.world_mut().resource_mut::<GameConfig>().systems.party_extras = true;
    game.app.update();
    assert!(game.created(0).is_empty());
    assert!(received::<PartyInvitation>(&game.people[2].1).is_empty());
}

#[test]
fn requests_name_the_reason_they_fail() {
    let mut game = game();
    let ask = |game: &mut Game, who, request| {
        game.send(who, request);
        game.app.update();
        game.created(who)
    };
    assert_eq!(ask(&mut game, 0, CREATE), [failure(reason::NOT_IN_PARTY)]);
    game.form(&[0, 1]);
    assert_eq!(ask(&mut game, 0, CREATE), [failure(reason::LEADER_ONLY)], "the target has no party");
    game.form(&[2, 3]);
    assert_eq!(ask(&mut game, 1, CREATE), [failure(reason::LEADER_ONLY)], "not the own leader");
    for target in [103, 101] {
        let request = UnionCreateRequest { target, ..CREATE };
        assert_eq!(ask(&mut game, 0, request), [failure(reason::LEADER_ONLY)]);
    }
    for target in [100, 999] {
        let request = UnionCreateRequest { target, ..CREATE };
        assert_eq!(ask(&mut game, 0, request), [failure(reason::INVALID_USER)]);
    }
    let options = UnionCreateRequest { options: 4, ..CREATE };
    assert_eq!(ask(&mut game, 0, options), [failure(reason::INVALID_OPTION)]);
    let (four, five) = (game.e(4), game.e(5));
    game.app.world_mut().resource_mut::<Parties>().form_for_test(&[four, five], 1);
    let unshared = UnionCreateRequest { target: 104, ..CREATE };
    assert_eq!(ask(&mut game, 0, unshared), [failure(reason::NOT_SHARED)]);
    let host = game.e(0);
    super::super::jobs::dress_for_test(game.app.world_mut(), host, 2);
    assert_eq!(ask(&mut game, 0, CREATE), [failure(reason::INVALID_USER)], "a thief and a player without outfit");
    game.app.world_mut().entity_mut(host).remove::<super::super::jobs::Career>();
    game.app.world_mut().entity_mut(host).insert(bag(&[]));
    assert_eq!(ask(&mut game, 0, CREATE), [failure(reason::NO_TICKET)]);
    game.send(0, UnionInviteRequest { target: 102 });
    game.app.update();
    let answers = received::<UnionInviteResponse>(&game.people[0].1);
    assert_eq!(answers, [UnionInviteResponse(failure(reason::NO_UNION))]);
    assert_eq!(game.unions(), 0);
}

#[test]
fn a_declined_or_abandoned_invitation_changes_nothing() {
    let mut game = game();
    game.form(&[0, 1]);
    game.form(&[2, 3]);
    game.send(0, CREATE);
    game.send(0, CREATE);
    game.app.update();
    assert_eq!(game.created(0), [failure(reason::IN_PROGRESS)], "only the repeated request fails");
    let prompts = received::<PartyInvitation>(&game.people[2].1);
    assert!(matches!(prompts[..], [PartyInvitation::UnionCreate { inviter: 100, options: 1 }]));
    let guest = game.e(2);
    assert!(game.app.world().resource::<Parties>().has_prompt(guest));
    game.reply(2, InvitationAnswer::Decline { reason: 0 });
    game.app.update();
    assert_eq!(game.created(0), [failure(reason::DECLINED)]);
    assert!(!game.app.world().resource::<Parties>().has_prompt(guest));
    // An answer without a question does nothing.
    game.reply(2, InvitationAnswer::Accept { answer: 1 });
    game.send(0, CREATE);
    game.app.update();
    game.quiet();
    game.app.world_mut().get_mut::<Health>(guest).unwrap().reduce(1000);
    game.app.update();
    assert_eq!(game.created(0), [failure(reason::IGNORED)]);
    assert_eq!(game.unions(), 0);
    assert!(!game.busy(0));
}

#[test]
fn a_ticket_that_cannot_be_stored_forms_no_union() {
    let mut game = game();
    game.form(&[0, 1]);
    game.form(&[2, 3]);
    game.send(0, CREATE);
    game.app.update();
    game.reply(2, InvitationAnswer::Accept { answer: 1 });
    game.app.update();
    assert!(game.busy(0), "the bag is locked while the ticket is stored");
    let started = std::time::Instant::now();
    while game.busy(0) {
        assert!(started.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(5));
        game.app.update();
    }
    assert_eq!(game.created(0), [failure(reason::NO_TICKET)]);
    let host = game.e(0);
    let bag = game.app.world().get::<PlayerInventory>(host).unwrap();
    let kept = bag.items().map(|(_, item)| item.stack_size()).sum::<u16>();
    assert_eq!((kept, game.unions()), (2, 0));
}

/// Start with a payment whose result is already known.
fn paid(game: &mut Game, outcome: WriteOutcome) {
    let (host, guest) = (game.e(0), game.e(2));
    let world = game.app.world_mut();
    let invite = world
        .resource::<Unions>()
        .check(world.resource::<Parties>(), host, guest, Some(1))
        .unwrap();
    let mut bag = world.get_mut::<PlayerInventory>(host).unwrap();
    bag.quest_pending = true;
    let ticket = Spend::find(&bag, is_ticket).unwrap();
    let (send, result) = oneshot::channel();
    assert!(send.send(outcome).is_ok());
    world.resource_mut::<Unions>().paying.push(Payment { invite, character: 100, ticket, result });
}

#[test]
fn a_stored_ticket_links_the_parties() {
    let mut game = game();
    game.form(&[0, 1]);
    game.form(&[2, 3]);
    paid(&mut game, WriteOutcome::Stored);
    game.app.update();
    assert_eq!(game.unions(), 1);
    assert!(!game.busy(0));
    for member in 0..4 {
        assert_eq!(game.seen(member), ["list [2, 2]"], "member {member}");
    }
    assert!(game.seen(4).is_empty());
    game.app.update();
    assert!(game.seen(0).is_empty(), "nothing is repeated");
    // The guest may not invite, and the host may not create a second one.
    game.form(&[4, 5]);
    game.send(2, UnionInviteRequest { target: 104 });
    game.send(0, UnionCreateRequest { target: 104, options: 1 });
    game.app.update();
    let refused = received::<UnionInviteResponse>(&game.people[2].1);
    assert_eq!(refused, [UnionInviteResponse(failure(reason::NOT_HOST))]);
    assert_eq!(game.created(0), [failure(reason::IN_ANOTHER_UNION)]);
    game.send(0, UnionInviteRequest { target: 102 });
    game.app.update();
    let refused = received::<UnionInviteResponse>(&game.people[0].1);
    assert_eq!(refused, [UnionInviteResponse(failure(reason::SAME_UNION))]);
}

#[test]
fn an_unknown_result_keeps_the_bag_locked_and_reloads() {
    let mut game = game();
    game.form(&[0, 1]);
    game.form(&[2, 3]);
    paid(&mut game, WriteOutcome::Uncertain);
    game.app.world_mut().run_system_cached(finish).unwrap();
    assert!(game.busy(0));
    let host = game.e(0);
    let gone: Vec<_> = game.app.world_mut().resource_mut::<Messages<ClientDisconnectedEvent>>().drain().collect();
    assert_eq!(gone.iter().map(|event| event.0).collect::<Vec<_>>(), [host]);
    assert_eq!(game.unions(), 0);
}

#[test]
fn members_and_leaders_change_for_everybody() {
    let mut game = game();
    let (host, guest) = game.union();
    let four = game.e(4);
    game.app.world_mut().resource_mut::<Parties>().join_for_test(guest, four);
    game.app.update();
    assert_eq!(game.seen(0), [format!("{guest} +104")]);
    assert_eq!(game.seen(1), [format!("{guest} +104")]);
    for member in 2..5 {
        assert_eq!(game.seen(member), ["list [2, 3]"]);
    }
    // The leader of the guests logs out. The others have their own message.
    let two = game.e(2);
    game.app.world_mut().write_message(ClientDisconnectedEvent(two));
    game.app.update();
    assert_eq!(game.seen(0), [format!("{guest} -102 1"), format!("{guest} led by 103")]);
    assert_eq!(game.seen(3), [format!("{guest} led by 103")]);
    game.quiet();
    // The host leader changes.
    game.send(0, PartyAppointRequest { target: 101 });
    game.app.update();
    assert_eq!(game.seen(4), [format!("{host} led by 101"), "host 101".to_owned()]);
    assert_eq!(game.seen(0), [format!("{host} led by 101"), "host 101".to_owned()]);
}

#[test]
fn the_third_party_leaves_and_the_host_closes_the_union() {
    let mut game = game();
    let (host, _) = game.union();
    let third = game.form(&[4, 5]);
    let invite = Invite { host: game.e(0), guest: game.e(4), parties: [host, third], options: None };
    game.app.world_mut().resource_mut::<Unions>().join(invite);
    game.app.update();
    assert_eq!(game.seen(2), [format!("party {third} +2")]);
    assert_eq!(game.seen(5), ["list [2, 2, 2]"]);
    game.quiet();
    game.send(5, UnionLeaveRequest);
    game.app.update();
    assert!(game.seen(5).is_empty(), "only a leader can leave with the party");
    game.send(4, UnionLeaveRequest);
    game.app.update();
    for member in [0, 3, 4, 5] {
        assert_eq!(game.seen(member), [format!("party {third} left")]);
    }
    game.quiet();
    game.send(0, UnionLeaveRequest);
    game.app.update();
    for member in 0..4 {
        assert_eq!(game.seen(member), ["closed 2c8d"]);
    }
    assert_eq!(game.unions(), 0);
    game.app.update();
    assert!(game.seen(0).is_empty());
}

#[test]
fn a_dissolved_party_ends_a_union_of_two() {
    let mut game = game();
    game.union();
    game.send(3, PartyLeaveRequest);
    game.app.update();
    assert_eq!(game.seen(0), ["closed 2c8c"]);
    assert!(game.seen(2).is_empty(), "the end of the own party has cleared the window");
    assert!(game.app.world().resource::<Unions>().watch.shown.is_empty());

    let mut game = self::game();
    game.union();
    game.send(0, PartyLeaveRequest);
    game.app.update();
    assert_eq!(game.seen(3), ["closed 2c8e"]);
}

#[test]
fn a_loading_client_gets_a_fresh_list_instead_of_missed_changes() {
    let mut game = game();
    let (_, guest) = game.union();
    game.state(1, SpawningState::Loading);
    game.app.update();
    game.state(1, SpawningState::Finished);
    game.app.update();
    assert!(game.seen(1).is_empty(), "nothing was missed");
    game.state(1, SpawningState::Loading);
    let four = game.e(4);
    game.app.world_mut().resource_mut::<Parties>().join_for_test(guest, four);
    game.app.update();
    assert!(game.seen(1).is_empty());
    game.state(1, SpawningState::Finished);
    game.app.update();
    let own = game.app.world().resource::<Parties>().formed(game.e(1)).unwrap().0;
    assert_eq!(game.seen(1), [format!("party {own} left"), "list [2, 3]".to_owned()]);
    // The union ends while the client is loading.
    game.state(1, SpawningState::Loading);
    game.send(0, UnionLeaveRequest);
    game.app.update();
    assert!(game.seen(1).is_empty());
    game.state(1, SpawningState::Finished);
    game.app.update();
    assert_eq!(game.seen(1), [format!("party {own} left")]);
}

#[test]
fn a_member_removed_while_loading_is_told_afterwards() {
    let mut game = game();
    let (four, two) = (game.e(4), game.e(2));
    let (_, guest) = game.union();
    game.app.world_mut().resource_mut::<Parties>().join_for_test(guest, four);
    game.app.world_mut().entity_mut(four).insert(Recovery::for_test());
    game.app.update();
    game.state(4, SpawningState::Loading);
    game.app.world_mut().write_message(PlayerInputEvent::new(two, PartyKickRequest { target: 104 }));
    game.app.update();
    game.quiet();
    game.state(4, SpawningState::Finished);
    game.app.world_mut().entity_mut(four).remove::<Recovery>();
    game.app.update();
    let told = received::<GroupUpdate>(&game.people[4].1);
    assert!(matches!(told[..], [GroupUpdate::Party(PartyUpdate::Disband { .. })]));
}

#[test]
fn only_other_parties_are_told_about_moves() {
    let mut game = game();
    game.union();
    let place = GlobalPosition(cgmath::Vector3::new(2100.0, 0.0, 2000.0));
    let zero = game.e(0);
    game.app.world_mut().entity_mut(zero).insert(Position::new(place, Heading(0.0)));
    game.app.world_mut().resource_mut::<Unions>().watch.next_refresh = Duration::ZERO;
    game.app.update();
    let moves = |game: &Game, i: usize| {
        received::<GroupUpdate>(&game.people[i].1)
            .into_iter()
            .filter(|update| matches!(update, GroupUpdate::Union(UnionUpdate::MemberMoved { uid: 100, mask: 0x22, .. })))
            .count()
    };
    assert_eq!([moves(&game, 1), moves(&game, 2), moves(&game, 3)], [0, 1, 1]);
}

#[test]
fn a_blocked_player_cannot_apply_to_a_listed_party() {
    let mut game = game();
    let zero = game.e(0);
    let details = PartyMatchingSettings { settings: 3, purpose: 0, min_level: 1, max_level: 100, title: "T".into() };
    game.send(0, PartyMatchingPublish { form: PartyMatchingForm { listing: 0, party: 0, details } });
    game.app.update();
    game.app
        .world_mut()
        .entity_mut(zero)
        .insert(BlockList::for_test(BlockKind::PartyMatching, 104, "P104"));
    game.quiet();
    for applicant in [4, 5] {
        game.send(applicant, PartyMatchingApply { listing: 1 });
    }
    game.app.update();
    let refused = received::<PartyMatchingResult>(&game.people[4].1);
    assert!(matches!(refused[..], [PartyMatchingResult::Failure { reason: 0x2c2d }]));
    let prompts = received::<PartyMatchingPrompt>(&game.people[0].1);
    assert_eq!(prompts.iter().map(|prompt| prompt.applicant_uid).collect::<Vec<_>>(), [105]);
}

/// The window at 00C08D50 fills the guild only if the byte before the member
/// is zero. A job outfit shows an alias, so the guild stays hidden there.
#[test]
fn a_join_request_shows_the_guild_unless_the_applicant_wears_a_job_outfit() {
    for (working, expected) in [(false, ("P104", "Boobast", 0)), (true, ("*Al", "", 1))] {
        let mut game = game();
        if working {
            for worker in [game.e(0), game.e(4)] {
                crate::game::jobs::dress_for_test(game.app.world_mut(), worker, 3);
                game.app.world_mut().get_mut::<crate::game::jobs::Career>(worker).unwrap()
                    .wear_for_test(Some(silkroad_protocol::world::JobType::Hunter));
            }
        }
        let details = PartyMatchingSettings { settings: 3, purpose: 0, min_level: 1, max_level: 100, title: "T".into() };
        game.send(0, PartyMatchingPublish { form: PartyMatchingForm { listing: 0, party: 0, details } });
        let applicant = game.e(4);
        game.app.world_mut().resource_mut::<Directory>().0.insert(applicant, (7, "Boobast".into()));
        game.app.update();
        game.quiet();
        game.send(4, PartyMatchingApply { listing: 1 });
        game.app.update();
        let prompts = received::<PartyMatchingPrompt>(&game.people[0].1);
        let told: Vec<_> =
            prompts.iter().map(|p| (p.applicant.name.as_str(), p.applicant.guild.as_str(), p.status)).collect();
        assert_eq!(told, [expected]);
    }
}

#[test]
fn the_options_decide_who_shares() {
    let mut game = game();
    let (host, _) = game.union();
    let everybody: Vec<_> = (0..4).map(|i| game.e(i)).collect();
    let set = |game: &mut Game, options| {
        game.app.world_mut().resource_mut::<Unions>().groups.values_mut().for_each(|union| union.options = options);
        game.app.update();
    };
    let gets = |game: &mut Game, may: &[Entity]| {
        game.app.world_mut().resource_mut::<Parties>().assign_shared_item(host, |member| may.contains(&member))
    };
    // Experience only. Quests still see the own party.
    let parties = game.app.world().resource::<Parties>();
    assert_eq!(parties.exp_pool(everybody[3]).unwrap(), everybody);
    assert_eq!(parties.exp_share_members(everybody[3]).unwrap(), &everybody[2..]);
    assert_eq!(gets(&mut game, &everybody[2..]), None);
    // Items in turn.
    set(&mut game, 2);
    assert_eq!(game.app.world().resource::<Parties>().exp_pool(everybody[3]).unwrap(), &everybody[2..]);
    for turn in [0, 1, 2, 3, 0] {
        assert_eq!(gets(&mut game, &everybody), Some(everybody[turn]));
    }
    assert_eq!(gets(&mut game, &everybody[3..]), Some(everybody[3]), "the others are out of range or full");
    // At random.
    set(&mut game, 8);
    let lucky: std::collections::HashSet<_> = (0..200).filter_map(|_| gets(&mut game, &everybody)).collect();
    assert_eq!(lucky.len(), 4);
    set(&mut game, 0);
    assert_eq!(gets(&mut game, &everybody[2..]), None);
    // Nothing is shared any more after the union has ended.
    set(&mut game, 1 | 2);
    game.send(2, UnionLeaveRequest);
    game.app.update();
    assert_eq!(game.unions(), 0);
    assert_eq!(game.app.world().resource::<Parties>().exp_pool(everybody[0]).unwrap(), &everybody[..2]);
    assert_eq!(gets(&mut game, &everybody[2..]), None);
}
