use super::super::fixture::{join, received};
use super::super::guild_extras::sheet::Sheet;
use super::super::system::handle_chat;
use super::*;
use crate::comp::visibility::Visibility;
use crate::comp::GameEntity;
use crate::game::party::Parties;
use crate::input::PlayerInputEvent;
use crate::world::EntityLookup;
use silkroad_protocol::chat::{
    ChatMessage, ChatMessageResponse, ChatMessageResult, ChatSource, ChatTarget, ChatUpdate,
};
use silkroad_protocol::guild_extras::{AllianceGuild, AllianceInfo};
use silkroad_protocol::local_guild::{GuildState, Member};
use skrillax_server::DetachedPeer;

struct Game {
    app: App,
    people: Vec<(Entity, DetachedPeer)>,
}

/// Characters 1 to 6. The guilds 10 (1, 2) and 20 (3) are allied, 30 (4) is
/// not, 5 has no guild. Only 1 and 3 may write. The academy has 1, 4 and 5.
fn game(on: bool) -> Game {
    let mut config = GameConfig::default();
    config.systems.guild_extras = on;
    config.systems.academy = on;
    let mut app = App::new();
    app.insert_resource(config)
        .init_resource::<Time>()
        .init_resource::<EntityLookup>()
        .init_resource::<Parties>()
        .init_resource::<Directory>()
        .init_resource::<Queue>()
        .init_resource::<Academies>()
        .add_message::<PlayerInputEvent<ChatMessage>>()
        .add_systems(Update, handle_chat);
    let people: Vec<_> = (1..=6).map(|id| join(&mut app, id, &format!("P{id}"))).collect();
    let ally = |id, name: &str| AllianceGuild {
        id,
        name: name.into(),
        level: 2,
        master: String::new(),
        model: 0,
        members: 1,
    };
    let alliance = AllianceInfo { id: 7, emblem: 0, leader: 10, guilds: vec![ally(10, "Dawn"), ally(20, "Dusk")] };
    for (index, guild, name, rights, allied) in
        [(0, 10, "Dawn", 4, true), (1, 10, "Dawn", 27, true), (2, 20, "Dusk", 31, true), (3, 30, "Noon", 31, false)]
    {
        let entity = people[index].0;
        let world = app.world_mut();
        world.resource_mut::<Directory>().0.insert(entity, (guild, name.into()));
        let member = Member { id: index as u32 + 1, rights, ..Default::default() };
        let mut queue = world.resource_mut::<Queue>();
        queue.remember(entity, GuildState { guild, members: vec![member], ..Default::default() });
        let alliance = allied.then(|| alliance.clone());
        queue.remember_sheet(entity, Sheet { guild, alliance, ..Default::default() });
    }
    app.world_mut().resource_mut::<Academies>().admit_for_test(&[1, 4, 5, 99]);
    for (index, (entity, _)) in people.iter().enumerate() {
        let id = index as u32 + 1;
        app.world_mut().entity_mut(*entity).insert((GameEntity { unique_id: id, ref_id: 1907 }, Visibility::with_radius(100.0)));
    }
    Game { app, people }
}

impl Game {
    /// What the client of this character is told about the line.
    fn say(&mut self, id: usize, target: ChatTarget, text: &str) -> Result<(), ChatErrorCode> {
        let (entity, peer) = &self.people[id - 1];
        let message = ChatMessage {
            target,
            index: 7,
            contains_link: false,
            unknown: 0,
            recipient: None,
            message: text.into(),
        };
        self.app.world_mut().write_message(PlayerInputEvent::new(*entity, message));
        self.app.update();
        let replies = received::<ChatMessageResponse>(peer);
        let [reply] = &replies[..] else { panic!("one reply, not {replies:?}") };
        assert_eq!((reply.target, reply.index), (target, 7));
        match reply.result {
            ChatMessageResult::Success => Ok(()),
            ChatMessageResult::Failure { code } => Err(code),
        }
    }

    /// Who heard something since the last call.
    fn heard(&self) -> Vec<(usize, ChatUpdate)> {
        let lines = self.people.iter().enumerate();
        lines.flat_map(|(index, (_, peer))| received(peer).into_iter().map(move |line| (index + 1, line))).collect()
    }

    fn lines(&self) -> Vec<(usize, String)> {
        self.heard().into_iter().map(|(id, line)| (id, line.message)).collect()
    }
}

#[test]
fn allied_guilds_hear_the_line_and_nobody_else() {
    let mut game = game(true);
    assert!(game.say(1, ChatTarget::Union, "-Dawn): hello\nall").is_ok());
    let heard = game.heard();
    assert_eq!(heard.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [2, 3], "the writer sees the own line anyway");
    for (_, line) in heard {
        assert!(matches!(line.source, ChatSource::Union { sender } if sender == "P1"));
        assert_eq!(line.message, "-Dawn): hello all");
    }
    assert!(game.say(3, ChatTarget::Union, "-Dusk): hi").is_ok());
    assert_eq!(game.lines(), [(1, "-Dusk): hi".into()), (2, "-Dusk): hi".into())]);
}

#[test]
fn alliance_chat_needs_an_alliance_and_the_right() {
    let mut game = game(true);
    assert!(matches!(game.say(2, ChatTarget::Union, "-Dawn): hi"), Err(ChatErrorCode::NoUnionChatRight)));
    for outsider in [4, 5] {
        assert!(matches!(game.say(outsider, ChatTarget::Union, "-Dawn): hi"), Err(ChatErrorCode::NotAllied)));
    }
    // The player moved to another guild, but the alliance was not read again yet.
    let mover = game.people[2].0;
    game.app.world_mut().resource_mut::<Directory>().0.insert(mover, (30, "Noon".into()));
    assert!(matches!(game.say(3, ChatTarget::Union, "-Dusk): hi"), Err(ChatErrorCode::NotAllied)));
    assert_eq!(game.lines(), []);
}

#[test]
fn nobody_speaks_for_another_guild() {
    for (text, line) in [
        ("-Dusk): hi", Some("-Dawn): hi")),
        ("hi", Some("-Dawn): hi")),
        ("-): hi", Some("-Dawn): hi")),
        ("-1 is less (or not): yes", Some("-Dawn): -1 is less (or not): yes")),
        ("a (b): c", Some("-Dawn): a (b): c")),
        ("-Dawn): ", None),
        ("-Dawn):  ", None),
    ] {
        assert_eq!(ally_line("Dawn", text).as_deref(), line, "{text}");
    }
    assert!(ally_line("Dawn", &"x".repeat(CHAT_LIMIT - 8)).is_some());
    assert!(ally_line("Dawn", &"x".repeat(CHAT_LIMIT - 7)).is_none());
}

#[test]
fn the_academy_hears_the_line_and_nobody_else() {
    let mut game = game(true);
    assert!(game.say(4, ChatTarget::Academy, "hello").is_ok());
    let heard = game.heard();
    assert_eq!(heard.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [1, 5]);
    assert!(heard.iter().all(|(_, line)| {
        matches!(&line.source, ChatSource::Academy { sender } if sender == "P4") && line.message == "hello"
    }));
    assert!(matches!(game.say(2, ChatTarget::Academy, "hello"), Err(ChatErrorCode::InvalidTarget)));
    assert_eq!(game.lines(), []);
}

#[test]
fn both_channels_share_the_rate_and_are_closed_without_their_switch() {
    let mut open = game(true);
    for round in 0..7 {
        let target = if round % 2 == 0 { ChatTarget::Union } else { ChatTarget::Academy };
        assert_eq!(open.say(1, target, "hi").is_ok(), round < 6);
    }
    let mut closed = game(false);
    for target in [ChatTarget::Union, ChatTarget::Academy] {
        assert!(matches!(closed.say(1, target, "hi"), Err(ChatErrorCode::InvalidTarget)));
    }
    assert_eq!(closed.lines(), []);
}
