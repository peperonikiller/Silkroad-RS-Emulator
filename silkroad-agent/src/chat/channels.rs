//! Alliance and academy chat. Alliances belong to the switch `guild_extras`,
//! academies to `academy`. While a switch is off its channel answers with a
//! failure. See docs/systems/guild-extras.md and docs/systems/academy.md.
use super::guild::{Directory, Queue};
use super::limits::CHAT_LIMIT;
use crate::config::GameConfig;
use crate::game::academy::Academies;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use silkroad_protocol::chat::ChatErrorCode;
use silkroad_protocol::guild_extras::CAN_UNION_CHAT;

#[derive(SystemParam)]
pub(super) struct Channels<'w> {
    config: Option<Res<'w, GameConfig>>,
    guilds: Option<Res<'w, Queue>>,
    academies: Option<Res<'w, Academies>>,
}

impl Channels<'_> {
    /// Everybody else who is online in one of the allied guilds, and the line
    /// as they must receive it.
    pub(super) fn allies(
        &self,
        directory: &Directory,
        writer: Entity,
        character: u32,
        text: &str,
    ) -> Result<(Vec<Entity>, String), ChatErrorCode> {
        let on = self.config.as_ref().is_some_and(|config| config.systems.guild_extras);
        let guilds = self.guilds.as_ref().filter(|_| on).ok_or(ChatErrorCode::InvalidTarget)?;
        let (own, name) = directory.0.get(&writer).ok_or(ChatErrorCode::NotAllied)?;
        let alliance = guilds
            .sheet(writer)
            .and_then(|sheet| sheet.alliance.as_ref())
            .filter(|alliance| alliance.guilds.iter().any(|guild| guild.id == *own))
            .ok_or(ChatErrorCode::NotAllied)?;
        if guilds.rights(writer, character) & CAN_UNION_CHAT == 0 {
            return Err(ChatErrorCode::NoUnionChatRight);
        }
        let line = ally_line(name, text).ok_or(ChatErrorCode::InvalidTarget)?;
        let readers = directory
            .0
            .iter()
            .filter(|(reader, (id, _))| **reader != writer && alliance.guilds.iter().any(|guild| guild.id == *id))
            .map(|(&reader, _)| reader)
            .collect();
        Ok((readers, line))
    }

    /// The characters in the academy of this one.
    pub(super) fn academy(&self, character: u32) -> Option<Vec<u32>> {
        self.config.as_ref().filter(|config| config.systems.academy)?;
        self.academies.as_ref()?.classmates(character)
    }
}

/// The client prints "sender(Union" and then the text. The writer's client puts
/// "-guild): " in front of the text to complete that (00A75923). The server
/// writes the name itself, so nobody can speak for another guild.
fn ally_line(guild: &str, text: &str) -> Option<String> {
    let named = |name: &str| name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
    let prefixed = text.strip_prefix('-').and_then(|rest| rest.split_once("): "));
    let said = prefixed.filter(|(name, _)| named(name)).map_or(text, |(_, said)| said);
    let line = format!("-{guild}): {said}");
    (!said.trim().is_empty() && line.encode_utf16().count() <= CHAT_LIMIT).then_some(line)
}

#[cfg(test)]
#[path = "channel_tests.rs"]
mod tests;
