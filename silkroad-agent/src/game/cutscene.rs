//! Scenes that the client plays from its own files (`q_script` in Media.pk2). Only the player who
//! gets `PlayScene` sees one. The server just counts the time, because the client reports nothing
//! at the end. It sends an empty `EndScene` when the player skips it.
use crate::comp::net::Client;
use crate::comp::pos::Position;
use crate::comp::GameEntity;
use silkroad_protocol::movement::EntityMovementInterrupt;
use silkroad_protocol::quest::{EndScene, PlayScene};
use std::time::Duration;

/// Local choice: how much later than the script the server goes on.
const SPARE: Duration = Duration::from_secs(1);

/// A script of the client and the time of its `S_End`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Film {
    pub(super) name: &'static str,
    pub(super) seconds: u64,
}

/// A scene that one player watches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Cutscene {
    until: Duration,
}

impl Cutscene {
    pub(super) fn play(client: &Client, name: impl Into<String>, seconds: u64, now: Duration) -> Self {
        client.send(PlayScene { name: name.into(), unused: 0 });
        Self { until: now + Duration::from_secs(seconds) + SPARE }
    }

    pub(super) fn lasts(&self, now: Duration) -> bool {
        now < self.until
    }

    /// Also at its end, in case it began late. Without a scene the client does nothing.
    pub(super) fn end(client: &Client) {
        client.send(EndScene);
    }
}

/// A scene moves the character on the screen of the player. The server never moved it.
pub(super) fn put_back(client: &Client, object: &GameEntity, position: &Position) {
    client.send(EntityMovementInterrupt { entity_id: object.unique_id, position: position.as_protocol() });
}

/// The script of a film in the client: the time of its end, and the lines of this conversation in it.
#[cfg(test)]
pub(super) fn script(film: Film, code: &str) -> (u64, Vec<u8>) {
    use std::io::Read;
    let media = std::env::var_os("SILKROAD_MEDIA_PK2").unwrap();
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(media, crate::world::BLOWFISH_KEY).unwrap();
    let mut raw = Vec::new();
    media.open_file(&format!("/script/q_script/{}.txt", film.name)).unwrap().read_to_end(&mut raw).unwrap();
    // Only ASCII matters here, in one or two bytes.
    let text = String::from_utf8_lossy(&raw.into_iter().filter(|&byte| byte != 0).collect::<Vec<_>>()).into_owned();
    let mut ends = None;
    let mut lines = Vec::new();
    for line in text.lines().map(str::trim).filter(|line| !line.starts_with("//")) {
        if line.contains("S_End") {
            ends = line.split_whitespace().next().and_then(|time| time.parse::<f32>().ok());
        }
        if let Some((_, number)) = line.split_once(&format!("SN_TALK_{code}_")) {
            lines.extend(number.get(..2).and_then(|number| number.parse::<u8>().ok()));
        }
    }
    (ends.unwrap().ceil() as u64, lines)
}
