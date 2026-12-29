use super::super::spend_item::bag;
use super::store::{Recruiting, Refusal, Seat};
use super::*;
use crate::chat::fixture::{player, received};
use crate::comp::exp::Leveled;
use crate::comp::mastery::MasteryKnowledge;
use crate::comp::net::Client;
use crate::comp::npc::NpcMenu;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::visibility::Visibility;
use crate::comp::{Health, Mana};
use crate::game::party::Parties;
use crate::game::prompts::{Owner, Reply};
use crate::world::EntityLookup;
use chrono::DateTime;
use silkroad_game_base::{GlobalPosition, Heading};
use silkroad_protocol::community::MentorPageResponse;
use silkroad_protocol::party::{InvitationAnswer, PartyInvitation};
use silkroad_protocol::world::NPC_MENU_BIT_STORAGE;
use skrillax_server::{Connection, DetachedPeer};
use std::sync::Arc;
use tokio::runtime::Runtime;
use tokio::sync::oneshot;

const KEEPER: u32 = 900;

pub(super) struct Game {
    pub(super) app: App,
    pub(super) people: Vec<(Entity, DetachedPeer)>,
    _runtime: Arc<Runtime>,
}

/// Characters 100 to 105 with these levels, next to a storage keeper. The
/// pool points at a closed port.
fn game(levels: [u8; 6]) -> Game {
    let runtime = Arc::new(Runtime::new().unwrap());
    let _guard = runtime.enter();
    let pool = sqlx::postgres::PgPoolOptions::new()
        .acquire_timeout(Duration::from_millis(100))
        .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
    let mut config = GameConfig::default();
    config.systems.academy = true;
    let mut app = App::new();
    app.insert_resource(TaskCreator::from(runtime.clone()))
        .insert_resource::<DbPool>(pool.into())
        .insert_resource(config)
        .init_resource::<ProgressionWrites>()
        .init_resource::<VitalWrites>()
        .init_resource::<Parties>()
        .init_resource::<crate::chat::guild::Directory>()
        .init_resource::<EntityLookup>()
        .init_resource::<crate::ext::ActionIdCounter>()
        .init_resource::<crate::sync::SynchronizationCollector>()
        .init_resource::<Time>()
        .init_resource::<Time<Real>>()
        .init_resource::<super::super::revival::Offers>()
        .init_resource::<super::super::exchange::Exchanges>()
        .add_message::<crate::game::exp::LevelUpEvent>()
        .add_message::<Reply>()
        .add_message::<ClientDisconnectedEvent>();
    super::super::union::install(&mut app);
    install(&mut app);
    let place = || Position::new(GlobalPosition(cgmath::Vector3::new(2000.0, 0.0, 2000.0)), Heading(0.0));
    let keeper = app
        .world_mut()
        .spawn((
            GameEntity { unique_id: KEEPER, ref_id: 1 },
            place(),
            NPC {
                raw_heading: 0,
                menu: NpcMenu::Special,
                option_mask: 1 << NPC_MENU_BIT_STORAGE,
                travel: None,
            },
        ))
        .id();
    app.world_mut().resource_mut::<EntityLookup>().add_entity(KEEPER, keeper);
    let ids: Vec<_> = (0..6).map(|i| GameEntity { unique_id: 500 + i, ref_id: 1907 }).collect();
    let people: Vec<_> = ids
        .iter()
        .zip(levels)
        .map(|(&id, level)| {
            let (connection, peer) = Connection::detached();
            let character = id.unique_id - 400;
            let entity = app
                .world_mut()
                .spawn((
                    Client(connection),
                    player(character, &format!("P{character}")),
                    id,
                    Leveled::new(level, level),
                    Health::new(100),
                    Mana::with_max(100),
                    place(),
                    MasteryKnowledge::new(&[]),
                    bag(&[]),
                    GoldPouch::new(150_000),
                    Target::for_test(keeper),
                ))
                .id();
            app.world_mut().resource_mut::<Academies>().known.insert(entity, character);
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

pub(super) fn group(revision: i32, seats: &[(u32, AcademyRole)]) -> Group {
    Group {
        id: 7,
        revision,
        founded: DateTime::UNIX_EPOCH,
        notice: AcademyNotice { title: "Hello".into(), body: "World".into() },
        recruiting: None,
        seats: seats
            .iter()
            .map(|&(character, role)| Seat {
                character,
                name: format!("P{character}"),
                model: 1907,
                role,
                level: 20,
                max_level: 20,
                joined: DateTime::UNIX_EPOCH,
                entry: 10, honor: 0, graduates: 0,
            })
            .collect(),
    }
}

use AcademyRole::{Apprentice, Assistant, Guardian};

/// Guardian 100, assistant 101, apprentice 102.
fn trio(revision: i32) -> Group {
    group(revision, &[(100, Guardian), (101, Assistant), (102, Apprentice)])
}

fn failure(reason: u16) -> AcademyResult {
    AcademyResult::Failure { reason }
}

impl Game {
    pub(super) fn e(&self, i: usize) -> Entity {
        self.people[i].0
    }

    pub(super) fn academies(&mut self) -> Mut<'_, Academies> {
        self.app.world_mut().resource_mut::<Academies>()
    }

    pub(super) fn quiet(&self) {
        self.people.iter().for_each(|(_, peer)| while peer.sent().is_some() {});
    }

    pub(super) fn with(levels: [u8; 6], group: Group) -> Game {
        let mut game = game(levels);
        game.academies().learn(Report { groups: vec![group], ..default() });
        game.app.update();
        game.quiet();
        game
    }

    pub(super) fn send<T: Send + Sync + 'static>(&mut self, i: usize, input: T) {
        let player = self.e(i);
        self.app.world_mut().write_message(PlayerInputEvent::new(player, input));
        self.app.update();
    }

    fn reply(&mut self, i: usize, input: InvitationAnswer) {
        let player = self.e(i);
        self.app.world_mut().write_message(Reply { player, owner: Owner::Academy, input });
        self.app.update();
    }

    /// End the only open job with a result of the test's choice.
    fn stored(&mut self, report: Report) {
        let (send, result) = oneshot::channel();
        assert!(send.send(Ok(report)).is_ok());
        let mut academies = self.academies();
        assert_eq!(academies.jobs.len(), 1);
        academies.jobs[0].result = result;
        self.app.update();
    }

    pub(super) fn got<T: 'static>(&self, i: usize) -> Vec<T> {
        received(&self.people[i].1)
    }

    fn gold(&self, i: usize) -> u64 {
        self.app.world().get::<GoldPouch>(self.e(i)).unwrap().amount()
    }
}

fn refused(reason: u16) -> Report {
    Report { refusal: Some(reason.into()), ..default() }
}

#[test]
fn nothing_happens_while_switched_off() {
    let mut game = Game::with([60, 50, 20, 20, 20, 20], trio(1));
    game.app.world_mut().resource_mut::<GameConfig>().systems.academy = false;
    game.send(0, AcademyDisband);
    game.send(1, AcademyLeave);
    game.send(0, AcademyInvite { target: 503 });
    game.send(3, AcademyFound { npc: KEEPER });
    game.send(3, AcademyApply { listing: 7 });
    game.send(3, MentorPageRequest { page: 0 });
    assert!(game.academies().jobs.is_empty() && game.academies().foundings.is_empty());
    for (_, peer) in &game.people {
        assert!(peer.sent().is_none());
    }
}

#[test]
fn members_are_shown_their_academy_once_they_are_in_the_world() {
    let mut game = game([60, 50, 20, 20, 20, 20]);
    let second = game.e(1);
    game.app.world_mut().get_mut::<Player>(second).unwrap().character.state = SpawningState::Loading;
    game.academies().learn(Report { groups: vec![group(1, &[(100, Guardian), (101, Assistant), (77, Apprentice)])], ..default() });
    game.app.update();
    let shown = game.got::<AcademyInfo>(0);
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].0.honor_grade, 5);
    let offline: Vec<_> = shown[0].0.members.iter().map(|member| (member.id, member.offline)).collect();
    assert_eq!(offline, [(100, false), (101, false), (77, true)]);
    assert!(game.people[1].1.sent().is_none() && game.people[2].1.sent().is_none());
    game.app.world_mut().get_mut::<Player>(second).unwrap().character.state = SpawningState::Finished;
    game.app.update();
    assert_eq!(game.got::<AcademyInfo>(1).len(), 1);
    assert!(game.people[0].1.sent().is_none(), "nothing is repeated");
}

#[test]
fn levels_and_absence_are_announced() {
    let mut game = Game::with([60, 50, 20, 20, 20, 20], trio(1));
    let (assistant, apprentice) = (game.e(1), game.e(2));
    game.app.world_mut().get_mut::<Leveled>(apprentice).unwrap().level_up();
    game.app.world_mut().despawn(assistant);
    game.app.update();
    let updates = game.got::<AcademyUpdate>(0);
    use AcademyMemberChange::*;
    for change in [(101, Offline { offline: true }), (102, Level { level: 21 }), (102, MaxLevel { level: 21 })] {
        assert!(updates.contains(&AcademyUpdate::Changed { id: change.0, change: change.1.clone() }), "{change:?}");
    }
}

#[test]
fn a_new_guardian_resends_the_whole_list() {
    let mut game = Game::with([60, 50, 20, 20, 20, 20], trio(1));
    let report = Report {
        groups: vec![group(2, &[(101, Guardian), (102, Apprentice)])],
        exits: vec![(100, Exit::Gone)],
        ..default()
    };
    game.academies().learn(report);
    game.app.update();
    assert_eq!(game.got::<AcademyInfo>(2)[0].0.members[0].role, Guardian);
    let left = game.got::<AcademyUpdate>(0);
    assert_eq!(left, [AcademyUpdate::Removed { id: 100, reason: REMOVED }]);
}

#[test]
fn only_the_guardian_invites_and_only_who_fits() {
    let mut game = Game::with([60, 50, 20, 20, 60, 20], trio(1));
    for (from, target, reason) in [
        (1, 503, reason::FAILED),
        (3, 505, reason::NOT_A_MEMBER),
        (0, 500, reason::FAILED),
        (0, 999, reason::FAILED),
        (0, 502, reason::OTHER_ACADEMY),
        (0, 504, reason::FAILED),
    ] {
        game.send(from, AcademyInvite { target });
        assert_eq!(game.got::<AcademyInviteResponse>(from), [AcademyInviteResponse(failure(reason))], "{from} {target}");
    }
    assert!(game.academies().invites.is_empty());
}

#[test]
fn an_invited_player_joins_after_the_change_is_stored() {
    let mut game = Game::with([60, 50, 20, 20, 20, 20], trio(1));
    game.send(0, AcademyInvite { target: 503 });
    let prompts = game.got::<PartyInvitation>(3);
    assert!(matches!(&prompts[..], [PartyInvitation::Academy { inviter: 500, name }] if name == "P100"));
    let guest = game.e(3);
    assert!(game.app.world().resource::<Parties>().has_prompt(guest));
    // A second question must wait.
    game.send(0, AcademyInvite { target: 505 });
    assert_eq!(game.got::<AcademyInviteResponse>(0), [AcademyInviteResponse(failure(reason::FAILED))]);

    game.reply(3, InvitationAnswer::Accept { answer: 1 });
    assert!(!game.app.world().resource::<Parties>().has_prompt(guest));
    assert!(game.people[0].1.sent().is_none() && game.people[3].1.sent().is_none(), "not stored yet");
    let mut joined = trio(2);
    joined.seats.extend(group(1, &[(103, Apprentice)]).seats);
    game.stored(Report { groups: vec![joined], ..default() });
    let entered = game.got::<AcademyUpdate>(3);
    assert!(matches!(&entered[..], [AcademyUpdate::Entered(AcademyEntered::Success { academy })] if academy.members.len() == 4));
    assert!(matches!(&game.got::<AcademyUpdate>(2)[..], [AcademyUpdate::Joined { member }] if member.id == 103));
    assert_eq!(game.got::<AcademyInviteResponse>(0), [AcademyInviteResponse(AcademyResult::Success)]);
}

#[test]
fn a_declined_or_late_invitation_changes_nothing() {
    let mut game = Game::with([60, 50, 20, 20, 20, 20], trio(1));
    let declined = [AcademyInviteResponse(failure(reason::DECLINED))];
    game.send(0, AcademyInvite { target: 503 });
    game.reply(3, InvitationAnswer::Decline { reason: 0 });
    assert_eq!(game.got::<AcademyInviteResponse>(0), declined);
    // An answer without a question does nothing.
    game.reply(3, InvitationAnswer::Accept { answer: 1 });
    assert!(game.academies().jobs.is_empty());
    game.send(0, AcademyInvite { target: 503 });
    let guest = game.e(3);
    game.academies().invites.get_mut(&guest).unwrap().expires_at = Duration::ZERO;
    game.reply(3, InvitationAnswer::Accept { answer: 1 });
    assert_eq!(game.got::<AcademyInviteResponse>(0), declined);
    assert!(game.academies().jobs.is_empty());
    assert!(!game.app.world().resource::<Parties>().has_prompt(guest));
}

#[test]
fn a_member_leaves_only_when_the_store_agrees() {
    let mut game = Game::with([60, 50, 20, 20, 20, 20], trio(1));
    game.send(2, AcademyLeave);
    game.send(2, AcademyLeave);
    assert_eq!(game.got::<AcademyLeaveResponse>(2), [AcademyLeaveResponse(failure(reason::FAILED))], "one at a time");
    game.stored(refused(reason::LEAVING_LOCKED));
    assert_eq!(game.got::<AcademyLeaveResponse>(2), [AcademyLeaveResponse(failure(reason::LEAVING_LOCKED))]);
    game.send(2, AcademyLeave);
    let left = Report {
        groups: vec![group(2, &[(100, Guardian), (101, Assistant)])],
        exits: vec![(102, Exit::Left)],
        ..default()
    };
    game.stored(left);
    let update = AcademyUpdate::Removed { id: 102, reason: LEFT };
    assert_eq!(game.got::<AcademyUpdate>(0), [update.clone()]);
    assert_eq!(game.got::<AcademyUpdate>(2), [update]);
    // An older answer does not bring the member back.
    game.academies().learn(Report { groups: vec![trio(1)], ..default() });
    game.app.update();
    assert!(game.people[0].1.sent().is_none() && game.people[2].1.sent().is_none());
}

#[test]
fn members_cannot_use_the_guardians_requests() {
    let mut game = Game::with([60, 50, 20, 20, 20, 20], trio(1));
    let form = AcademyForm { listing: 0, academy: 0, kind: RECRUIT_APPRENTICES, text: "Join".into() };
    for (sender, reason) in [(1, reason::FAILED), (3, reason::NOT_A_MEMBER)] {
        game.send(sender, AcademyBan { name: "P102".into() });
        game.send(sender, AcademyForceGraduate { name: "P102".into() });
        game.send(sender, AcademyNotice { title: "a".into(), body: "b".into() });
        game.send(sender, AcademyPublish(form.clone()));
        let sent: Vec<_> = std::iter::from_fn(|| game.people[sender].1.sent()).collect();
        assert_eq!(sent.len(), 4);
        game.send(sender, AcademyDisband);
        assert_eq!(game.got::<AcademyDisbandResponse>(sender), [AcademyDisbandResponse::Failure { reason, remaining: None }]);
    }
    assert!(game.academies().jobs.is_empty());
}

#[test]
fn the_guardian_may_not_send_unusable_text() {
    let mut game = Game::with([60, 50, 20, 20, 20, 20], trio(1));
    game.send(0, AcademyNotice { title: "a".into(), body: "b".repeat(rules::BODY_LIMIT + 1) });
    assert_eq!(game.got::<AcademyNoticeResponse>(0), [AcademyNoticeResponse(failure(reason::FAILED))]);
    let text = "x".repeat(rules::RECRUIT_TEXT_LIMIT + 1);
    game.send(0, AcademyPublish(AcademyForm { listing: 0, academy: 0, kind: 1, text }));
    assert_eq!(game.got::<AcademyPublished>(0), [AcademyPublished::Failure { reason: reason::FAILED }]);
    game.send(0, AcademyUnpublish { listing: 8 });
    assert_eq!(game.got::<AcademyUnpublished>(0), [AcademyUnpublished::Failure { reason: reason::NOT_LISTED }]);
    assert!(game.academies().jobs.is_empty());
}

/// The field of the client takes 50 letters of any script and sends UTF-8 (00BA1AC2).
#[test]
fn the_length_of_a_recruiting_text_counts_letters() {
    let mut game = Game::with([60, 50, 20, 20, 20, 20], trio(1));
    let text = "\u{44F}".repeat(rules::RECRUIT_TEXT_LIMIT);
    game.send(0, AcademyPublish(AcademyForm { listing: 0, academy: 0, kind: 1, text }));
    assert_eq!(game.got::<AcademyPublished>(0), []);
    assert_eq!(game.academies().jobs.len(), 1);
}

/// 00DE68B0 stores the number beside the own listing, where other rows keep
/// their graduates.
#[test]
fn a_new_listing_shows_the_graduates_of_the_guardian() {
    let mut led = trio(1);
    led.seats[0].graduates = 3;
    let mut game = Game::with([60, 50, 20, 20, 20, 20], led.clone());
    game.send(0, AcademyPublish(AcademyForm { listing: 0, academy: 0, kind: RECRUIT_APPRENTICES, text: "Join".into() }));
    // The answer comes with the newer state of the academy.
    (led.revision, led.seats[0].graduates) = (2, 4);
    game.stored(Report { groups: vec![led], ..default() });
    let form = AcademyForm { listing: 7, academy: 7, kind: RECRUIT_APPRENTICES, text: "Join".into() };
    assert_eq!(game.got::<AcademyPublished>(0), [AcademyPublished::Success { form, graduates: 4 }]);
    // A refused one says nothing about graduates.
    game.send(0, AcademyPublish(AcademyForm { listing: 0, academy: 0, kind: RECRUIT_APPRENTICES, text: "Join".into() }));
    game.stored(refused(reason::FAILED));
    assert_eq!(game.got::<AcademyPublished>(0), [AcademyPublished::Failure { reason: reason::FAILED }]);
}

#[test]
fn a_disbanded_academy_stays_closed() {
    let mut game = Game::with([60, 50, 20, 20, 20, 20], trio(1));
    game.send(0, AcademyDisband);
    game.stored(Report {
        refusal: Some(Refusal { reason: DISBANDING_LOCKED, remaining: Some(90) }),
        ..default()
    });
    let locked = AcademyDisbandResponse::Failure { reason: DISBANDING_LOCKED, remaining: Some(90) };
    assert_eq!(game.got::<AcademyDisbandResponse>(0), [locked]);
    game.send(0, AcademyDisband);
    // Another request started before that and its answer comes later.
    let (late, result) = oneshot::channel();
    let (player, third) = (game.e(1), game.e(2));
    game.app.world_mut().get_mut::<Player>(third).unwrap().character.state = SpawningState::Loading;
    let (send, closed) = oneshot::channel();
    assert!(send.send(Ok(Report { closed: vec![7], ..default() })).is_ok());
    let mut academies = game.academies();
    academies.jobs[0].result = closed;
    academies.jobs.push(Job { player, character: 101, ask: Ask::Look, result });
    game.app.update();
    for i in 0..2 {
        assert_eq!(game.got::<AcademyUpdate>(i), [AcademyUpdate::Disbanded], "member {i}");
    }
    game.app.update();
    assert!(game.academies().closed.contains(&7));
    assert!(late.send(Ok(Report { groups: vec![trio(9)], ..default() })).is_ok());
    game.app.update();
    game.app.update();
    assert!(game.academies().groups.is_empty());
    // A client that is loading still has to hear the reason.
    assert!(game.academies().closed.contains(&7));
    game.app.world_mut().get_mut::<Player>(third).unwrap().character.state = SpawningState::Finished;
    game.app.update();
    assert_eq!(game.got::<AcademyUpdate>(2), [AcademyUpdate::Disbanded]);
    game.app.update();
    assert!(game.academies().closed.is_empty() && game.academies().exits.is_empty(), "nothing is kept for good");
}

#[test]
fn an_unknown_result_reads_the_academy_again() {
    let mut game = Game::with([60, 50, 20, 20, 20, 20], trio(1));
    game.send(2, AcademyLeave);
    let (send, result) = oneshot::channel();
    drop(send);
    game.academies().jobs[0].result = result;
    game.app.update();
    assert_eq!(game.got::<AcademyLeaveResponse>(2), [AcademyLeaveResponse(failure(reason::FAILED))]);
    assert!(matches!(game.academies().jobs[..], [Job { ask: Ask::Look, .. }]));
}

fn listed(kind: u8) -> Group {
    Group { recruiting: Some(Recruiting { kind, text: "Join".into() }), ..trio(2) }
}

fn page(game: &mut Game, viewer: usize) -> (u8, u8, usize) {
    game.send(viewer, MentorPageRequest { page: 9 });
    let page = game.got::<MentorPageResponse>(viewer).remove(0);
    (page.pages, page.page, page.rows.len())
}

#[test]
fn listings_are_shown_while_the_guardian_is_here() {
    let mut game = Game::with([60, 50, 20, 20, 20, 20], listed(RECRUIT_APPRENTICES));
    game.send(3, MentorPageRequest { page: 0 });
    assert_eq!(game.got::<MentorPageResponse>(3)[0].rows[0].honor_grade, 5);
    assert_eq!(page(&mut game, 3), (1, 0, 1));
    assert_eq!(page(&mut game, 0), (0, 0, 1), "the own listing is not counted in the pages");
    let guardian = game.e(0);
    game.app.world_mut().despawn(guardian);
    assert_eq!(page(&mut game, 3), (0, 0, 0));
}

#[test]
fn an_application_is_decided_by_the_guardian() {
    let mut game = Game::with([60, 50, 20, 20, 45, 20], listed(RECRUIT_APPRENTICES));
    game.send(4, AcademyApply { listing: 7 });
    assert_eq!(game.got::<AcademyApplyResponse>(4), [AcademyApplyResponse::Failure { reason: reason::OTHER_KIND }]);
    game.send(3, AcademyApply { listing: 8 });
    assert_eq!(game.got::<AcademyApplyResponse>(3), [AcademyApplyResponse::Failure { reason: reason::NOT_LISTED }]);

    let answered = |outcome| [AcademyApplyResponse::Answered { outcome }];
    game.send(3, AcademyApply { listing: 7 });
    let asked = game.got::<AcademyApplicant>(0).remove(0);
    assert_eq!((asked.applicant, asked.character, asked.name.as_str()), (503, 103, "P103"));
    // The guardian answers one at a time.
    game.send(5, AcademyApply { listing: 7 });
    assert_eq!(game.got::<AcademyApplyResponse>(5), answered(APPLICATION_UNANSWERED));
    // Only the guardian who was asked can answer, and only this request.
    let answer = |request, accepted| AcademyApplicantAnswer { request, applicant: 503, accepted };
    game.send(1, answer(asked.request, 1));
    game.send(0, answer(asked.request + 1, 1));
    assert!(game.academies().jobs.is_empty());
    game.send(0, answer(asked.request, 0));
    assert_eq!(game.got::<AcademyApplyResponse>(3), answered(APPLICATION_DECLINED));

    game.send(3, AcademyApply { listing: 7 });
    let asked = game.got::<AcademyApplicant>(0).remove(0);
    game.send(0, answer(asked.request, 1));
    let mut joined = listed(RECRUIT_APPRENTICES);
    joined.revision = 3;
    joined.seats.extend(group(1, &[(103, Apprentice)]).seats);
    game.stored(Report { groups: vec![joined], ..default() });
    assert_eq!(game.got::<AcademyApplyResponse>(3), answered(APPLICATION_ACCEPTED));
    assert_eq!(game.academies().groups[&7].seats.len(), 4);
}

/// Give the open founding a result of the test's choice.
fn founded(game: &mut Game, outcome: Founded) {
    let (send, result) = oneshot::channel();
    assert!(send.send(outcome).is_ok());
    let mut academies = game.academies();
    assert_eq!(academies.foundings.len(), 1);
    academies.foundings[0].write.result = result;
    game.app.update();
}

#[test]
fn founding_needs_a_level_gold_and_a_storage_keeper() {
    let mut game = game([60, 59, 60, 60, 60, 60]);
    let answer = |reason| [AcademyFoundResponse(AcademyFounded::Failure { reason, remaining: None })];
    game.send(0, AcademyFound { npc: KEEPER + 1 });
    assert_eq!(game.got::<AcademyFoundResponse>(0), answer(reason::FAILED));
    game.send(1, AcademyFound { npc: KEEPER });
    assert_eq!(game.got::<AcademyFoundResponse>(1), answer(reason::LEVEL));
    let poor = game.e(2);
    game.app.world_mut().get_mut::<GoldPouch>(poor).unwrap().spend(50_001);
    game.send(2, AcademyFound { npc: KEEPER });
    assert_eq!(game.got::<AcademyFoundResponse>(2), answer(reason::GOLD));
    let far = game.e(3);
    let place = GlobalPosition(cgmath::Vector3::new(4000.0, 0.0, 2000.0));
    game.app.world_mut().entity_mut(far).insert(Position::new(place, Heading(0.0)));
    game.send(3, AcademyFound { npc: KEEPER });
    assert_eq!(game.got::<AcademyFoundResponse>(3), answer(reason::FAILED));
    assert!(game.academies().foundings.is_empty());
}

#[test]
fn founding_charges_only_after_it_is_stored() {
    let mut game = game([60, 20, 20, 20, 20, 20]);
    let founder = game.e(0);
    let busy = |game: &Game| game.app.world().get::<PlayerInventory>(founder).unwrap().busy();
    game.send(0, AcademyFound { npc: KEEPER });
    assert!(busy(&game) && game.gold(0) == 150_000);
    founded(&mut game, Founded::RolledBack);
    assert!(!busy(&game) && game.gold(0) == 150_000);
    game.quiet();
    game.send(0, AcademyFound { npc: KEEPER });
    let refusal = Refusal { reason: FOUNDING_LOCKED, remaining: Some(60) };
    founded(&mut game, Founded::Refused(refusal));
    let locked = AcademyFounded::Failure { reason: FOUNDING_LOCKED, remaining: Some(60) };
    assert_eq!(game.got::<AcademyFoundResponse>(0), [AcademyFoundResponse(locked)]);
    game.send(0, AcademyFound { npc: KEEPER });
    let report = Report { groups: vec![group(1, &[(100, Guardian)])], ..default() };
    founded(&mut game, Founded::Created(report));
    assert!(!busy(&game) && game.gold(0) == 50_000);
    let answers = game.got::<AcademyFoundResponse>(0);
    assert!(matches!(&answers[..], [AcademyFoundResponse(AcademyFounded::Success { academy })] if academy.academy == 7 && academy.honor_grade == 5));
    game.app.update();
    assert!(game.people[0].1.sent().is_none(), "the answer already showed the academy");
    game.send(0, AcademyFound { npc: KEEPER });
    let again = AcademyFounded::Failure { reason: reason::ALREADY_FOUNDED, remaining: None };
    assert_eq!(game.got::<AcademyFoundResponse>(0), [AcademyFoundResponse(again)]);
}

#[test]
fn an_unknown_payment_ends_the_session_with_the_bag_locked() {
    let mut game = game([60, 20, 20, 20, 20, 20]);
    let founder = game.e(0);
    game.send(0, AcademyFound { npc: KEEPER });
    founded(&mut game, Founded::Reload);
    let events = game.app.world().resource::<Messages<ClientDisconnectedEvent>>();
    assert_eq!(events.iter_current_update_messages().count(), 1);
    assert!(game.app.world().get::<PlayerInventory>(founder).unwrap().busy());
    assert!(game.people[0].1.sent().is_none());
    game.app.world_mut().despawn(founder);
    game.app.update();
    assert!(game.academies().foundings.is_empty());
}

#[tokio::test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL, uses a schema that is rolled back"]
async fn rules_hold_in_the_database() -> Result<(), sqlx::Error> {
    use store::{execute, try_found};
    let pool = sqlx::PgPool::connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap()).await?;
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(
        "CREATE SCHEMA academy_test; SET LOCAL search_path TO academy_test;
         CREATE TABLE characters(id int PRIMARY KEY,user_id int,charname text,deletion_end timestamptz,
           level smallint DEFAULT 20,max_level smallint DEFAULT 20,gold bigint DEFAULT 150000,character_type int DEFAULT 1907);
         INSERT INTO characters(id,user_id,charname) SELECT n,n,'P'||n FROM generate_series(1,20) n;",
    )
    .execute(&mut *tx)
    .await?;
    sqlx::raw_sql(include_str!("../../../../migrations/20261227000007_academy.sql")).execute(&mut *tx).await?;

    sqlx::raw_sql(include_str!("../../../../migrations/20261228000003_academy_rewards.sql")).execute(&mut *tx).await?;
    // The mail table and the guilds as far as the last migration and the ranking need them.
    sqlx::raw_sql(
        "CREATE TABLE personal_mail(kind smallint CHECK (kind IN (1,2)));
         CREATE TABLE local_guild(id int PRIMARY KEY,name text);
         CREATE TABLE local_guild_member(character_id int PRIMARY KEY,guild_id int);
         INSERT INTO local_guild VALUES(1,'Rose'); INSERT INTO local_guild_member VALUES(1,1);",
    )
    .execute(&mut *tx)
    .await?;
    sqlx::raw_sql(include_str!("../../../../migrations/20261230130000_academy_honor.sql")).execute(&mut *tx).await?;
    sqlx::raw_sql("INSERT INTO personal_mail VALUES(3)").execute(&mut *tx).await?;

    assert!(matches!(try_found(&mut tx, 1, 1, 149_999).await?, Founded::Reload));
    let Founded::Created(report) = try_found(&mut tx, 1, 1, 150_000).await? else { panic!() };
    let id = report.groups[0].id;
    assert!(matches!(try_found(&mut tx, 1, 1, 50_000).await?, Founded::Reload), "less than the fee");
    let gold: i64 = sqlx::query_scalar("SELECT gold FROM characters WHERE id=1").fetch_one(&mut *tx).await?;
    assert_eq!(gold, 50_000);

    macro_rules! run {
        ($actor:expr, $command:expr) => {
            execute(&mut tx, $actor, $command, true).await?
        };
    }
    macro_rules! refusal {
        ($actor:expr, $command:expr) => {
            run!($actor, $command).refusal.map(|refusal| refusal.reason)
        };
    }
    let join = |candidate, level, listed| Command::Join { academy: id, candidate, level, listed };
    let ban = |name: &str| Command::Ban { name: name.into() };
    for candidate in 2..=6 {
        assert_eq!(refusal!(1, join(candidate, 20, None)), None);
    }
    assert_eq!(refusal!(1, join(7, 39, None)), Some(reason::APPRENTICES_FULL));
    assert_eq!(refusal!(1, join(2, 20, None)), Some(reason::OTHER_ACADEMY));
    assert_eq!(refusal!(2, join(7, 40, None)), Some(reason::FAILED));
    assert_eq!(refusal!(1, join(7, 40, Some(2))), Some(reason::NOT_LISTED));
    let wanted = Recruiting { kind: 2, text: "Help".into() };
    assert_eq!(refusal!(1, Command::Edit(wanted.clone())), Some(reason::NOT_LISTED));
    assert_eq!(refusal!(1, Command::Publish(wanted)), None);
    assert_eq!(refusal!(1, join(7, 40, Some(2))), None);
    assert_eq!(refusal!(1, join(8, 59, None)), None);
    assert_eq!(refusal!(1, join(9, 50, None)), Some(reason::ASSISTANTS_FULL));
    assert_eq!(refusal!(1, join(9, 60, None)), Some(reason::FAILED));

    // Waiting times.
    assert_eq!(refusal!(2, Command::Leave), Some(reason::LEAVING_LOCKED));
    assert_eq!(refusal!(1, Command::Leave), Some(reason::FAILED));
    assert_eq!(refusal!(1, ban("P2")), Some(reason::LISTED_BAN));
    assert_eq!(refusal!(1, Command::Disband), Some(reason::LISTED_DISBAND));
    assert_eq!(refusal!(1, Command::Unpublish), None);
    assert_eq!(refusal!(1, ban("P2")), Some(reason::BANNING_LOCKED));
    let locked = run!(1, Command::Disband).refusal.unwrap();
    assert!(locked.reason == DISBANDING_LOCKED && locked.remaining.is_some_and(|s| s > 6 * 86_400));
    sqlx::raw_sql("UPDATE local_academy_member SET joined=joined-interval '25 hours'").execute(&mut *tx).await?;
    assert_eq!(run!(2, Command::Leave).exits, [(2, Exit::Left)]);
    assert_eq!(refusal!(1, join(2, 20, None)), Some(reason::JOINING_LOCKED));
    assert_eq!(run!(1, ban("p3")).exits, [(3, Exit::Banned)]);
    assert_eq!(refusal!(1, join(10, 20, None)), Some(reason::RECRUITING_LOCKED));

    // Graduation.
    assert_eq!(refusal!(4, Command::Graduate { level: 39, rating: 4 }), Some(reason::GRADUATION_LEVEL));
    let result = run!(4, Command::Graduate { level: 40, rating: 4 });
    assert_eq!(result.exits, [(4, Exit::Graduated { forced: false })]);
    assert_eq!(result.reward, Some(4));
    assert_eq!(result.groups[0].guardian().unwrap().honor, 20);
    assert_eq!(result.groups[0].seat(7).unwrap().honor, 2);
    assert_eq!(result.groups[0].seat(8).unwrap().honor, 2);
    assert_eq!(refusal!(4, Command::Graduate { level: 40, rating: 4 }), Some(reason::NOT_A_MEMBER));
    let member_since = "UPDATE local_academy_member SET joined=joined-interval '25 hours'";
    let force = |level| Command::ForceGraduate { name: "P5".into(), level };
    assert_eq!(refusal!(1, force(Some(40))), Some(reason::FORCE_LEVEL));
    assert_eq!(run!(1, force(Some(41))).exits, [(5, Exit::Graduated { forced: true })]);

    let paid: (i64, i64) = sqlx::query_as("SELECT count(*),sum(pending_xp) FROM local_academy_graduation")
        .fetch_one(&mut *tx).await?;
    assert_eq!(paid, (2, 4_000_000));
    let reload = run!(1, Command::Look);
    assert_eq!(reload.groups[0].guardian().unwrap().graduates, 2);
    assert_eq!(reload.groups[0].guardian().unwrap().honor, 40);
    assert_eq!(reload.groups[0].seat(8).unwrap().honor, 4);
    standings_hold(&mut tx, id).await?;
    // An assistant pays for leaving. The last apprentice graduates without the
    // local reward, which still counts for the guardian.
    sqlx::raw_sql(member_since).execute(&mut *tx).await?;
    assert_eq!(run!(8, Command::Leave).exits, [(8, Exit::Left)]);
    let left: i32 = sqlx::query_scalar("SELECT honor FROM local_academy_standing WHERE character_id=8")
        .fetch_one(&mut *tx).await?;
    assert_eq!(left, 0);
    let report = execute(&mut tx, 6, Command::Graduate { level: 40, rating: 3 }, false).await?;
    assert_eq!((report.reward, report.groups[0].guardian().unwrap().graduates), (None, 3));
    let kept: (i32, i64) = sqlx::query_as(
        "SELECT evaluation,(SELECT pending_xp FROM local_academy_graduation WHERE apprentice=6)::bigint
           FROM local_academy_standing WHERE character_id=1").fetch_one(&mut *tx).await?;
    assert_eq!(kept, (7, 0));

    // The assistant who joined first follows a deleted guardian.
    sqlx::raw_sql("UPDATE characters SET deletion_end=now()+interval '1 day' WHERE id=1").execute(&mut *tx).await?;
    assert!(run!(20, Command::Look).groups.is_empty());
    sqlx::raw_sql("UPDATE characters SET deletion_end=now() WHERE id=1").execute(&mut *tx).await?;
    let report = run!(20, Command::Look);
    assert_eq!(report.exits, [(1, Exit::Gone)]);
    assert_eq!(report.groups[0].guardian().unwrap().character, 7);

    // Nobody left who could follow.
    sqlx::raw_sql("DELETE FROM characters WHERE id=7").execute(&mut *tx).await?;
    assert_eq!(run!(6, Command::Look).closed, [id]);

    let Founded::Created(report) = try_found(&mut tx, 11, 11, 150_000).await? else { panic!() };
    sqlx::raw_sql("UPDATE local_academy SET founded=now()-interval '8 days'").execute(&mut *tx).await?;
    sqlx::raw_sql(
        "INSERT INTO local_academy_standing VALUES(11,50,30,2);
         DELETE FROM local_academy_ranking;
         INSERT INTO local_academy_ranking VALUES(1,11)",
    )
    .execute(&mut *tx)
    .await?;
    assert_eq!(run!(11, Command::Disband).closed, [report.groups[0].id]);
    // The honor and the place are gone, the graduates stay.
    let reset: (i32, i32, i32, i64) = sqlx::query_as(
        "SELECT honor,evaluation,graduates,(SELECT count(*) FROM local_academy_ranking)
           FROM local_academy_standing WHERE character_id=11").fetch_one(&mut *tx).await?;
    assert_eq!(reset, (0, 0, 2, 0));
    sqlx::raw_sql("UPDATE characters SET gold=150000 WHERE id=11").execute(&mut *tx).await?;
    assert!(matches!(
        try_found(&mut tx, 11, 11, 150_000).await?,
        Founded::Refused(Refusal { reason: FOUNDING_LOCKED, remaining: Some(_) })
    ));
    tx.rollback().await
}

/// Buying with honor, the daily ranking and the two buffs, for the academy of
/// the test above: guardian 1, apprentice 6, assistants 7 and 8.
async fn standings_hold(db: &mut sqlx::PgConnection, academy: u32) -> Result<(), sqlx::Error> {
    use chrono::{NaiveDate, TimeDelta, Utc};
    use training::{save, Change};
    async fn honor(db: &mut sqlx::PgConnection, id: i32) -> Result<i32, sqlx::Error> {
        sqlx::query_scalar("SELECT honor FROM local_academy_standing WHERE character_id=$1").bind(id).fetch_one(db).await
    }
    let revision = "SELECT revision FROM local_academy WHERE id=$1";
    let before: i32 = sqlx::query_scalar(revision).bind(academy as i32).fetch_one(&mut *db).await?;
    assert!(!spend_honor(db, 1, 41).await? && !spend_honor(db, 20, 1).await?, "too much, and no member");
    assert_eq!(honor(db, 1).await?, 40);
    assert!(spend_honor(db, 1, 15).await?);
    assert_eq!(honor(db, 1).await?, 25);
    let after: i32 = sqlx::query_scalar(revision).bind(academy as i32).fetch_one(&mut *db).await?;
    assert!(after > before);

    // More than ten evaluation points are needed. An assistant has no place.
    let day = |day| NaiveDate::from_ymd_opt(2026, 12, day).unwrap();
    let points = |points: i32| format!("UPDATE local_academy_standing SET evaluation={points} WHERE character_id IN (1,7)");
    sqlx::raw_sql(&points(10)).execute(&mut *db).await?;
    assert!(ranking::settle(db, day(26)).await?.is_empty());
    sqlx::raw_sql(&points(11)).execute(&mut *db).await?;
    assert!(ranking::settle(db, day(26)).await?.is_empty(), "once a day");
    let rows = ranking::settle(db, day(27)).await?;
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].character, rows[0].row.rank, rows[0].row.grade), (1, 1, 1));
    assert_eq!((rows[0].row.guild.as_str(), rows[0].row.graduates), ("Rose", 2));
    assert_eq!(ranking::settle(db, day(26)).await?, rows, "a clock that was set back");
    sqlx::raw_sql(&points(4)).execute(&mut *db).await?;

    // The apprentice hunts for two hours, then passes the buff on.
    let now = chrono::DateTime::from_timestamp(Utc::now().timestamp(), 0).unwrap();
    let hour = TimeDelta::hours(1);
    let gain = |gained, begun| Change { gained, begun: Some(begun), ..Default::default() };
    let none = Change::default();
    let first = save(db, 6, &gain(100, now - hour * 2), false, now).await?;
    assert_eq!(first.held.own.unwrap().points, 100);
    let second = save(db, 6, &gain(50, now), false, now).await?.held.own.unwrap();
    assert_eq!((second.points, second.started), (150, now - hour * 2));
    assert!(save(db, 7, &gain(100, now), false, now).await?.held.own.is_none(), "only apprentices");
    let passed = save(db, 6, &none, true, now).await?;
    assert!(passed.passed && passed.held.own.is_none());
    let share = |held: &training::Held| held.shares.iter().map(|share| (share.source, share.points)).collect::<Vec<_>>();
    assert_eq!(share(&passed.held), [(6, 120)]);
    assert_eq!(passed.held.shares[0].expires, now + hour * 24);
    assert_eq!(share(&save(db, 1, &none, false, now).await?.held), [(6, 30)]);
    assert!(!save(db, 6, &none, true, now).await?.passed, "nothing is left to pass on");
    save(db, 6, &gain(10, now), false, now).await?;
    assert!(!save(db, 6, &none, true, now + hour / 2).await?.passed, "less than an hour old");
    // A second share joins the first.
    assert!(save(db, 6, &none, true, now + hour).await?.passed);
    assert_eq!(share(&save(db, 6, &none, false, now + hour).await?.held), [(6, 128)]);
    let used = |points| Change { spent: [(6, points)].into(), ..Default::default() };
    assert_eq!(share(&save(db, 1, &used(20), false, now).await?.held), [(6, 12)]);
    assert_eq!(share(&save(db, 1, &used(20), false, now).await?.held), []);
    assert_eq!(share(&save(db, 6, &none, false, now + hour * 26).await?.held), [], "over after a day");
    Ok(())
}

#[test]
fn the_ranking_is_shown_at_a_storage_keeper() {
    let mut game = Game::with([60, 50, 20, 20, 20, 20], trio(1));
    // Not read yet.
    game.send(3, AcademyRankingRequest { npc: KEEPER });
    assert_eq!(game.got::<AcademyRanking>(3), [AcademyRanking::Failure { reason: reason::FAILED }]);
    let row = |rank, grade, name: &str| AcademyRank {
        rank, grade, name: name.into(), level: 60, max_level: 60, graduates: 4, guild: String::new(),
    };
    let ranked = |character, rank: usize| ranking::Ranked {
        character,
        row: row(rank as u32, ranking::grade(rank), &format!("P{character}")),
    };
    let ranking = ranking::Ranking::for_test(vec![ranked(999, 1), ranked(100, 6)]);
    game.app.insert_resource(ranking);
    game.app.update();
    for i in [0, 1, 2] {
        assert_eq!(game.got::<AcademyUpdate>(i), [AcademyUpdate::Grade { grade: 2 }]);
    }
    let player = game.e(3);
    for npc in [1, KEEPER] {
        game.app.world_mut().write_message(PlayerInputEvent::new(player, AcademyRankingRequest { npc }));
    }
    game.app.update();
    let rows = vec![row(1, 1, "P999"), row(6, 2, "P100")];
    assert_eq!(game.got::<AcademyRanking>(3), [AcademyRanking::Success { rows }], "one answer for each frame");
    game.send(3, AcademyRankingRequest { npc: 1 });
    assert_eq!(game.got::<AcademyRanking>(3), [AcademyRanking::Failure { reason: reason::FAILED }]);
    // Losing a place replaces the medal with a star without resending the roster.
    game.quiet();
    game.app.insert_resource(ranking::Ranking::for_test(vec![]));
    game.app.update();
    for i in [0, 1, 2] {
        assert_eq!(game.got::<AcademyUpdate>(i), [AcademyUpdate::Grade { grade: 5 }]);
        assert!(game.got::<AcademyInfo>(i).is_empty());
    }
    assert_eq!(game.app.world().resource::<ranking::Ranking>().rank_of(100), 0);
    let grades = [0, 1, 5, 6, 15, 16, 30, 31, 50, 51].map(ranking::grade);
    assert_eq!(grades, [5, 1, 1, 2, 2, 3, 3, 4, 4, 5]);
}

#[test]
fn storage_keepers_offer_the_academy_entries_only_while_it_runs() {
    for on in [true, false] {
        let mut game = game([60, 50, 20, 20, 20, 20]);
        game.app.world_mut().resource_mut::<GameConfig>().systems.academy = on;
        game.app.update();
        let world = game.app.world_mut();
        let npc = world.query::<&NPC>().single(world).unwrap();
        for bit in [NPC_MENU_BIT_ACADEMY, NPC_MENU_BIT_HONOR_RANKING] {
            assert_eq!(npc.option_mask & 1 << bit != 0, on);
        }
    }
}

#[test]
fn honor_buys_only_what_the_member_can_pay() {
    use silkroad_protocol::inventory::InventoryOperationError::{InsufficientHonor, InvalidTarget};
    let mut group = trio(1);
    group.seats[2].honor = 100;
    let mut game = Game::with([60, 50, 20, 20, 20, 20], group);
    let academies = game.academies();
    assert_eq!(academies.afford(102, 50, 2).ok(), Some(100));
    assert!(matches!(academies.afford(102, 50, 3), Err(InsufficientHonor)));
    assert!(matches!(academies.afford(102, 65_538, u16::MAX), Err(InsufficientHonor)), "no overflow");
    assert!(matches!(academies.afford(102, 50, 0), Err(InvalidTarget)));
    assert!(matches!(academies.afford(105, 10, 1), Err(InsufficientHonor)), "no member");
    assert_eq!(academies.afford(105, 0, 1).ok(), Some(0));
    // The points shown to every member fall with the purchase.
    game.app.world_mut().resource_mut::<HonorSpent>().0.push((102, 65));
    game.app.update();
    let change = AcademyUpdate::Changed { id: 102, change: AcademyMemberChange::Honor { points: 35 } };
    for i in [0, 1, 2] {
        assert_eq!(game.got::<AcademyUpdate>(i), [change.clone()]);
    }
}
