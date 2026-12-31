//! Asking another guild into the alliance.
use super::rules::*;
use super::store::{self, Change};
use super::{Job, Offer, Request, Saves, Work, PROMPT_TIMEOUT};
use crate::chat::guild::{Directory, Queue};
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::{GameEntity, Health};
use crate::game::prompts::{Owner, Reply};
use crate::game::target::MAX_TARGET_DISTANCE;
use crate::input::PlayerInputEvent;
use crate::world::EntityLookup;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use silkroad_game_base::SpawningState;
use silkroad_protocol::guild_extras::{AllianceDeparture, AllianceInvite};
use silkroad_protocol::local_guild::GuildChange;
use silkroad_protocol::party::{InvitationAnswer, PartyInvitation};

/// Before the new roster arrives, 1.696 resolves the name in its old map.
/// 0070BB90 returns null for an unknown guild and neither caller checks it.
pub(super) fn notify(
    queue: &mut Queue,
    entity: Entity,
    client: &Client,
    current_guild: u32,
    alliance: u32,
    change: AllianceDeparture,
) {
    if queue.is_local(entity) {
        return;
    }
    let Some(sheet) = queue.sheet(entity) else { return };
    let Some(known) = &sheet.alliance else { return };
    if known.id != alliance || sheet.guild != current_guild {
        return;
    }
    if let AllianceDeparture::Left { guild } | AllianceDeparture::Expelled { guild } = change {
        if !known.guilds.iter().any(|entry| entry.id == guild) {
            return;
        }
    }
    client.send(GuildChange::Alliance { change });
    if change == AllianceDeparture::Breakup {
        // 00DBB149 clears the map. Another transaction may finish this frame.
        queue.forget_alliance(entity);
    }
}

#[derive(SystemParam)]
pub(in crate::chat) struct Prompts<'w> {
    parties: Res<'w, crate::game::party::Parties>,
    exchanges: Res<'w, crate::game::exchange::Exchanges>,
    revivals: Res<'w, crate::game::revival::Offers>,
    time: Res<'w, Time>,
}

impl Prompts<'_> {
    pub(in crate::chat) fn open(&self, directory: &Directory, player: Entity) -> bool {
        directory.has_prompt(player)
            || self.parties.has_prompt(player)
            || self.exchanges.busy(player)
            || self.revivals.has_prompt(player, self.time.elapsed())
    }

    /// Like `open`, but an exchange that is under way is not a question.
    pub(in crate::chat) fn asked(&self, directory: &Directory, player: Entity) -> bool {
        directory.has_prompt(player)
            || self.parties.has_prompt(player)
            || self.exchanges.has_prompt(player)
            || self.revivals.has_prompt(player, self.time.elapsed())
    }

    pub(in crate::chat) fn now(&self) -> std::time::Duration {
        self.time.elapsed()
    }
}

/// Whether the guild fights against a guild of this alliance.
fn hostile(queue: &Queue, leader: Entity, guild: u32, other: u32) -> bool {
    let alliance = queue.sheet(leader).and_then(|sheet| sheet.alliance.as_ref());
    let allied = alliance.into_iter().flat_map(|alliance| &alliance.guilds).any(|ally| queue.at_war(ally.id, other));
    allied || queue.at_war(guild, other)
}

type Master = (
    &'static Client,
    &'static Player,
    &'static GameEntity,
    &'static Position,
    &'static Health,
);

/// The asking guild leads the alliance. Both masters stand near each other,
/// because the client shows the prompt only for a visible player.
pub(super) fn alliances(
    mut invites: MessageReader<PlayerInputEvent<AllianceInvite>>,
    mut answers: MessageReader<Reply>,
    mut directory: ResMut<Directory>,
    queue: Res<Queue>,
    mut work: ResMut<Work>,
    mut saves: Saves,
    players: Query<Master>,
    lookup: Res<EntityLookup>,
    sight: crate::game::stealth::Sight,
    prompts: Prompts,
) {
    let now = prompts.time.elapsed();
    let refuse = |player: Entity, error: u16| {
        if let Ok((client, ..)) = players.get(player) {
            Request::Ally.refuse(client, error);
        }
    };
    let leads = |directory: &Directory, player: Entity| {
        directory.0.get(&player).map(|guild| guild.0).filter(|_| queue.is_master(player))
    };
    let near = |a: Entity, b: Entity| {
        matches!((players.get(a), players.get(b)), (Ok(a), Ok(b))
            if [&a, &b].iter().all(|p| p.1.character.state == SpawningState::Finished && !p.4.is_dead())
                && a.3.gap_to(b.3) < MAX_TARGET_DISTANCE)
    };
    for reply in answers.read().filter(|reply| reply.owner == Owner::Guild) {
        let Some(offer) = directory.2.remove(&reply.player) else { continue };
        if !matches!(reply.input, InvitationAnswer::Accept { answer: 1 }) {
            refuse(offer.inviter, REFUSED);
            continue;
        }
        // Everything can have changed while the prompt was open.
        if leads(&directory, offer.inviter) != Some(offer.inviter_guild)
            || leads(&directory, reply.player) != Some(offer.guild)
            || !near(offer.inviter, reply.player)
            || hostile(&queue, offer.inviter, offer.inviter_guild, offer.guild)
            || work.busy(offer.inviter)
        {
            refuse(offer.inviter, NOT_DONE);
            continue;
        }
        let (Ok((_, inviter, ..)), Ok((_, master, ..))) = (players.get(offer.inviter), players.get(reply.player)) else {
            continue;
        };
        let (account, character) = (inviter.user.id, inviter.character.id);
        let change = Change::Ally { master: master.character.id as i32, guild: offer.guild as i32 };
        let run = store::run((**saves.pool).clone(), character as i32, offer.inviter_guild as i32, change);
        let result = saves.progression.enqueue(&saves.tasks, account, run);
        work.jobs.push(Job {
            player: offer.inviter,
            character,
            guild: offer.inviter_guild,
            request: Request::Ally,
            title: String::new(),
            result,
        });
    }
    directory.2.retain(|player, offer| {
        let open = now < offer.expires_at && players.contains(*player) && players.contains(offer.inviter);
        if !open {
            refuse(offer.inviter, REFUSED);
        }
        open
    });
    for event in invites.read() {
        let Ok((_, player, model, ..)) = players.get(event.player) else { continue };
        let target = lookup.get_entity_for_id(event.input.target)
            .filter(|&target| players.contains(target) && sight.can_see(event.player, target));
        let checked = (|| {
            let target = target.ok_or(NO_MEMBER)?;
            let guild = leads(&directory, event.player).ok_or(DENIED)?;
            let other = directory.0.get(&target).ok_or(NO_GUILD)?.0;
            if other == guild {
                return Err(OWN_GUILD);
            }
            if hostile(&queue, event.player, guild, other) {
                return Err(HOSTILE);
            }
            leads(&directory, target).ok_or(TARGET_DENIED)?;
            if !near(event.player, target) {
                return Err(TOO_FAR);
            }
            if work.busy(event.player)
                || prompts.open(&directory, target)
                || directory.2.values().any(|offer| offer.inviter == event.player)
                || !work.attempts.allow(player.user.id, now)
            {
                return Err(BUSY);
            }
            Ok((target, guild, other))
        })();
        match checked {
            Ok((target, inviter_guild, guild)) => {
                if let Ok((client, ..)) = players.get(target) {
                    client.send(PartyInvitation::Alliance { uid: model.unique_id });
                }
                let expires_at = now + PROMPT_TIMEOUT;
                directory.2.insert(target, Offer { inviter: event.player, inviter_guild, guild, expires_at });
            },
            Err(error) => refuse(event.player, error),
        }
    }
}
