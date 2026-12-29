//! Requests of members and guardians, and the answers once they are stored.
use super::*;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::game::party::{Parties, PartyPeerItem};
use crate::game::prompts::{Owner, Reply};
use cgmath::MetricSpace;
use rules::*;
use silkroad_protocol::party::{InvitationAnswer, PartyInvitation};
use silkroad_protocol::world::NPC_MENU_BIT_STORAGE;
use store::{Recruiting, Refusal};
use tokio::sync::oneshot::error::TryRecvError;

fn plain(refusal: Option<Refusal>) -> AcademyResult {
    refusal.map_or(AcademyResult::Success, |refusal| AcademyResult::Failure { reason: refusal.reason })
}

impl Ask {
    /// Tell the one who asked. The changes themselves follow at the end of the frame.
    fn reply(self, client: &Client, refusal: Option<Refusal>, graduates: u32) {
        let failure = refusal.map(|refusal| refusal.reason);
        match self {
            Ask::Look | Ask::Apply { .. } => {},
            Ask::Invite { .. } => client.send(AcademyInviteResponse(plain(refusal))),
            Ask::Leave => client.send(AcademyLeaveResponse(plain(refusal))),
            Ask::Ban => client.send(AcademyBanResponse(plain(refusal))),
            Ask::Graduate => client.send(AcademyGraduateResponse(plain(refusal))),
            Ask::ForceGraduate => client.send(AcademyForceGraduateResponse(plain(refusal))),
            Ask::Notice => client.send(AcademyNoticeResponse(plain(refusal))),
            Ask::Publish(form) => client.send(match failure {
                None => AcademyPublished::Success { form, graduates },
                Some(reason) => AcademyPublished::Failure { reason },
            }),
            Ask::Edit(form) => client.send(match failure {
                None => AcademyEdited::Success { form },
                Some(reason) => AcademyEdited::Failure { reason },
            }),
            Ask::Unpublish(listing) => client.send(match failure {
                None => AcademyUnpublished::Success { listing },
                Some(reason) => AcademyUnpublished::Failure { reason },
            }),
            Ask::Disband => client.send(match refusal {
                None => AcademyDisbandResponse::Success,
                Some(Refusal { reason, remaining }) => AcademyDisbandResponse::Failure { reason, remaining },
            }),
        }
    }
}

pub(super) fn settle(
    mut academies: ResMut<Academies>,
    players: Query<(&Client, &Player)>,
    mut xp: MessageWriter<graduation::GraduationXp>,
    mut ranking: ResMut<ranking::Ranking>,
) {
    let academies = &mut *academies;
    for mut job in std::mem::take(&mut academies.jobs) {
        let report = match job.result.try_recv() {
            Err(TryRecvError::Empty) => {
                academies.jobs.push(job);
                continue;
            },
            Ok(Ok(report)) => Some(report),
            Ok(Err(error)) => {
                tracing::error!(%error, character = job.character, ask = ?job.ask, "Academy request failed");
                None
            },
            Err(TryRecvError::Closed) => None,
        };
        let session = |entity, character| {
            players.get(entity).ok().filter(|(_, player): &(&Client, &Player)| player.character.id == character)
        };
        let asked = session(job.player, job.character);
        let mut refusal = Some(Refusal::from(reason::FAILED));
        match report {
            Some(report) => {
                if let Some(character) = report.reward {
                    xp.write(graduation::GraduationXp(character));
                }
                refusal = report.refusal;
                if matches!(job.ask, Ask::Disband) && refusal.is_none() {
                    ranking.forget(job.character);
                }
                academies.learn(report);
                if asked.is_some() {
                    academies.known.insert(job.player, job.character);
                }
            },
            // The change may be stored all the same. Look again, but do not
            // repeat a failed look in every frame.
            None if !matches!(job.ask, Ask::Look) => {
                academies.known.remove(&job.player);
            },
            None => {
                if asked.is_some() {
                    academies.known.insert(job.player, job.character);
                }
            },
        }
        if let Ask::Invite { candidate, character } | Ask::Apply { candidate, character } = job.ask {
            if let Some((client, _)) = session(candidate, character) {
                match (&job.ask, refusal) {
                    (Ask::Apply { .. }, None) => {
                        client.send(AcademyApplyResponse::Answered { outcome: APPLICATION_ACCEPTED });
                    },
                    (Ask::Apply { .. }, Some(refusal)) => {
                        client.send(AcademyApplyResponse::Failure { reason: refusal.reason });
                    },
                    (_, Some(Refusal { reason, .. })) => {
                        client.send(AcademyUpdate::Entered(AcademyEntered::Failure { reason }));
                    },
                    _ => {},
                }
                if refusal.is_none() {
                    academies.watch.entered(candidate);
                }
            }
        }
        if let Some((client, _)) = asked {
            let led = academies.led_by(job.character).ok().and_then(Group::guardian);
            job.ask.reply(client, refusal, led.map_or(0, |seat| seat.graduates));
        }
    }
}

#[derive(SystemParam)]
pub(super) struct Commands<'w, 's> {
    leaves: MessageReader<'w, 's, PlayerInputEvent<AcademyLeave>>,
    bans: MessageReader<'w, 's, PlayerInputEvent<AcademyBan>>,
    graduations: MessageReader<'w, 's, PlayerInputEvent<AcademyGraduate>>,
    forced: MessageReader<'w, 's, PlayerInputEvent<AcademyForceGraduate>>,
    notices: MessageReader<'w, 's, PlayerInputEvent<AcademyNotice>>,
    listings: MessageReader<'w, 's, PlayerInputEvent<AcademyPublish>>,
    edits: MessageReader<'w, 's, PlayerInputEvent<AcademyEdit>>,
    removals: MessageReader<'w, 's, PlayerInputEvent<AcademyUnpublish>>,
    endings: MessageReader<'w, 's, PlayerInputEvent<AcademyDisband>>,
}

impl Commands<'_, '_> {
    fn read(&mut self, enabled: bool) -> Vec<(Entity, Ask, Command)> {
        let mut wanted = Vec::new();
        for event in self.leaves.read() {
            wanted.push((event.player, Ask::Leave, Command::Leave));
        }
        for event in self.bans.read() {
            wanted.push((event.player, Ask::Ban, Command::Ban { name: event.input.name.clone() }));
        }
        for event in self.graduations.read() {
            let command = Command::Graduate { level: 0, rating: event.input.rating };
            wanted.push((event.player, Ask::Graduate, command));
        }
        for event in self.forced.read() {
            let command = Command::ForceGraduate { name: event.input.name.clone(), level: None };
            wanted.push((event.player, Ask::ForceGraduate, command));
        }
        for event in self.notices.read() {
            wanted.push((event.player, Ask::Notice, Command::Notice(event.input.clone())));
        }
        for event in self.listings.read() {
            let form = event.input.0.clone();
            let recruiting = Recruiting { kind: form.kind, text: form.text.clone() };
            wanted.push((event.player, Ask::Publish(form), Command::Publish(recruiting)));
        }
        for event in self.edits.read() {
            let form = event.input.0.clone();
            let recruiting = Recruiting { kind: form.kind, text: form.text.clone() };
            wanted.push((event.player, Ask::Edit(form), Command::Edit(recruiting)));
        }
        for event in self.removals.read() {
            wanted.push((event.player, Ask::Unpublish(event.input.listing), Command::Unpublish));
        }
        for event in self.endings.read() {
            wanted.push((event.player, Ask::Disband, Command::Disband));
        }
        if !enabled {
            wanted.clear();
        }
        wanted
    }
}

/// Refuse what the session can already tell, and fill in what it knows best.
fn complete(
    academies: &Academies,
    players: &Query<PartyPeer>,
    peer: &PartyPeerItem,
    ask: &mut Ask,
    command: &mut Command,
) -> Result<(), u16> {
    if academies.busy(peer.entity) {
        return Err(reason::FAILED);
    }
    let character = peer.player.character.id;
    let own = academies.of(character).ok_or(reason::NOT_A_MEMBER)?;
    match command {
        Command::Leave => return Ok(()),
        Command::Graduate { rating, .. } if *rating > BEST_RATING => return Err(reason::FAILED),
        Command::Graduate { level, .. } => {
            *level = peer.level.max_level_reached();
            return Ok(());
        },
        _ => {},
    }
    academies.led_by(character)?;
    match command {
        Command::Ban { name } | Command::ForceGraduate { name, .. } => {
            let seat = own.seats.iter().find(|seat| seat.name.eq_ignore_ascii_case(name)).ok_or(reason::FAILED)?;
            let online = players.iter().find(|peer| peer.player.character.id == seat.character);
            if let Command::ForceGraduate { level, .. } = command {
                *level = online.map(|peer| peer.level.max_level_reached());
            }
        },
        Command::Notice(notice) => {
            let fits = |text: &str, limit| text.chars().count() <= limit && !text.contains('\0');
            if !fits(&notice.title, TITLE_LIMIT) || !fits(&notice.body, BODY_LIMIT) {
                return Err(reason::FAILED);
            }
        },
        Command::Publish(wanted) | Command::Edit(wanted) => {
            if wanted.text.is_empty() || wanted.text.chars().count() > RECRUIT_TEXT_LIMIT || wanted.text.contains('\0') {
                return Err(reason::FAILED);
            }
        },
        _ => {},
    }
    match ask {
        // One listing per academy, so both share one ID.
        Ask::Publish(form) => (form.listing, form.academy) = (own.id, own.id),
        Ask::Edit(form) if form.listing != own.id => return Err(reason::NOT_LISTED),
        Ask::Edit(form) => form.academy = own.id,
        Ask::Unpublish(listing) if *listing != own.id => return Err(reason::NOT_LISTED),
        _ => {},
    }
    Ok(())
}

pub(super) fn commands(
    config: Res<GameConfig>,
    mut academies: ResMut<Academies>,
    players: Query<PartyPeer>,
    mut store: Store,
    mut requests: Commands,
) {
    for (entity, mut ask, mut command) in requests.read(config.systems.academy) {
        let Ok(peer) = players.get(entity) else { continue };
        if peer.player.character.state != SpawningState::Finished {
            continue;
        }
        match complete(&academies, &players, &peer, &mut ask, &mut command) {
            Ok(()) => store.ask(&mut academies, entity, peer.player, ask, command),
            Err(reason) => ask.reply(peer.client, Some(reason.into()), 0),
        }
    }
}

type Founder = (
    &'static mut GoldPouch,
    &'static mut PlayerInventory,
    Option<&'static Target>,
);

pub(super) fn found(
    config: Res<GameConfig>,
    mut academies: ResMut<Academies>,
    players: Query<PartyPeer>,
    mut founders: Query<Founder>,
    npcs: Query<(&GameEntity, &crate::comp::pos::Position, &NPC)>,
    mut vitals: ResMut<VitalWrites>,
    mut store: Store,
    mut requests: MessageReader<PlayerInputEvent<AcademyFound>>,
) {
    for event in requests.read() {
        let (Ok(peer), Ok((gold, mut bag, target))) = (players.get(event.player), founders.get_mut(event.player)) else {
            continue;
        };
        if !config.systems.academy || peer.player.character.state != SpawningState::Finished {
            continue;
        }
        let keeper = target.and_then(|target| npcs.get(target.entity()).ok()).is_some_and(|(object, place, npc)| {
            object.unique_id == event.input.npc
                && npc.option_mask & (1 << NPC_MENU_BIT_STORAGE) != 0
                && place.position().distance2(peer.position.position().0) < MAX_TARGET_DISTANCE
        });
        let character = peer.player.character.id;
        let refusal = if !keeper || !peer.ready() || academies.busy(event.player) || bag.busy() {
            Some(reason::FAILED)
        } else if let Some(group) = academies.of(character) {
            Some(if academies.led_by(character).is_ok_and(|own| own.id == group.id) {
                reason::ALREADY_FOUNDED
            } else {
                reason::OTHER_ACADEMY
            })
        } else if peer.level.current_level() < FOUNDING_LEVEL {
            Some(reason::LEVEL)
        } else if gold.amount() < FOUNDING_FEE {
            Some(reason::GOLD)
        } else {
            let account = peer.player.user.id;
            let work = store::found((**store.pool).clone(), account, character, gold.amount());
            match store.writes.enqueue_wallet(&mut vitals, &store.tasks, account, character, work) {
                Some(write) => {
                    bag.quest_pending = true;
                    academies.foundings.push(Founding { player: event.player, character, write, discarding: false });
                    None
                },
                None => Some(reason::FAILED),
            }
        };
        if let Some(reason) = refusal {
            peer.client.send(AcademyFoundResponse(AcademyFounded::Failure { reason, remaining: None }));
        }
    }
}

pub(super) fn settle_foundings(
    mut academies: ResMut<Academies>,
    players: Query<PartyPeer>,
    mut founders: Query<Founder>,
    entities: Query<Entity>,
    mut vitals: ResMut<VitalWrites>,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
) {
    let academies = &mut *academies;
    for mut job in std::mem::take(&mut academies.foundings) {
        if job.discarding {
            // The final save must still skip the fenced balance.
            if entities.contains(job.player) {
                academies.foundings.push(job);
            } else {
                job.write.release(&mut vitals);
            }
            continue;
        }
        let outcome = match job.write.result.try_recv() {
            Err(TryRecvError::Empty) => {
                academies.foundings.push(job);
                continue;
            },
            Err(TryRecvError::Closed) => Founded::Reload,
            Ok(outcome) => outcome,
        };
        if matches!(outcome, Founded::Reload) && entities.contains(job.player) {
            tracing::warn!(character = job.character, "Academy foundation was not acknowledged. Reload required.");
            job.discarding = true;
            disconnect.write(ClientDisconnectedEvent(job.player));
            academies.foundings.push(job);
            continue;
        }
        if let (Ok(peer), Ok((mut gold, mut bag, _))) = (players.get(job.player), founders.get_mut(job.player)) {
            bag.quest_pending = false;
            let answer = match outcome {
                Founded::Created(report) => {
                    gold.spend(FOUNDING_FEE);
                    academies.learn(report);
                    match academies.watch.present(&academies.groups, job.player, job.character, &players) {
                        Some(academy) => AcademyFounded::Success { academy },
                        None => AcademyFounded::Failure { reason: reason::FAILED, remaining: None },
                    }
                },
                Founded::Refused(Refusal { reason, remaining }) => AcademyFounded::Failure { reason, remaining },
                Founded::RolledBack | Founded::Reload => {
                    AcademyFounded::Failure { reason: reason::FAILED, remaining: None }
                },
            };
            peer.client.send(AcademyFoundResponse(answer));
        } else if let Founded::Created(report) = outcome {
            academies.learn(report);
        }
        job.write.release(&mut vitals);
    }
}

/// Whether the academy has a place for this player.
pub(super) fn admits(academies: &Academies, group: &Group, candidate: &PartyPeerItem) -> Result<AcademyRole, u16> {
    if academies.of(candidate.player.character.id).is_some() {
        return Err(reason::OTHER_ACADEMY);
    }
    let role = role_for(candidate.level.max_level_reached()).ok_or(reason::FAILED)?;
    if group.count(role) >= places(role) {
        return Err(if role == AcademyRole::Assistant { reason::ASSISTANTS_FULL } else { reason::APPRENTICES_FULL });
    }
    Ok(role)
}

pub(super) fn invite(
    config: Res<GameConfig>,
    mut academies: ResMut<Academies>,
    mut parties: ResMut<Parties>,
    players: Query<PartyPeer>,
    prompts: Prompts,
    time: Res<Time<Real>>,
    mut requests: MessageReader<PlayerInputEvent<AcademyInvite>>,
) {
    for event in requests.read() {
        let Ok(peer) = players.get(event.player) else { continue };
        if !config.systems.academy || peer.player.character.state != SpawningState::Finished {
            continue;
        }
        let checked = (|| {
            let group = academies.led_by(peer.player.character.id)?;
            let target = peer
                .visibility
                .entities_in_radius
                .iter()
                .find(|near: &&EntityReference| near.1.unique_id == event.input.target)
                .and_then(|near| players.get(near.0).ok())
                .filter(|target| target.ready() && peer.ready() && target.entity != event.player)
                .ok_or(reason::FAILED)?;
            admits(&academies, group, &target)?;
            let waiting = academies.invites.values().any(|invite| invite.guardian == event.player);
            let busy = academies.busy(event.player) || academies.busy(target.entity) || waiting;
            if busy || !prompts.free(&parties, target.entity) {
                return Err(reason::FAILED);
            }
            Ok((target, group.id))
        })();
        let (target, academy) = match checked {
            Ok(checked) => checked,
            Err(reason) => {
                peer.client.send(AcademyInviteResponse(AcademyResult::Failure { reason }));
                continue;
            },
        };
        target.client.send(PartyInvitation::Academy {
            inviter: peer.object.unique_id,
            name: peer.player.character.name.clone(),
        });
        let expires_at = time.elapsed() + ANSWER_TIMEOUT;
        academies.invites.insert(target.entity, Invite { guardian: event.player, academy, expires_at });
        parties.other_prompts.insert(target.entity);
    }
}

pub(super) fn answers(
    mut academies: ResMut<Academies>,
    mut parties: ResMut<Parties>,
    players: Query<PartyPeer>,
    time: Res<Time<Real>>,
    mut store: Store,
    mut replies: MessageReader<Reply>,
) {
    let decline = |guardian: Entity, reason: u16| {
        if let Ok(guardian) = players.get(guardian) {
            guardian.client.send(AcademyInviteResponse(AcademyResult::Failure { reason }));
        }
    };
    let now = time.elapsed();
    academies.invites.retain(|candidate, invite| {
        let present = [invite.guardian, *candidate].iter().all(|&e| players.get(e).is_ok_and(|peer| peer.ready()));
        if present && invite.expires_at > now {
            return true;
        }
        parties.other_prompts.remove(candidate);
        decline(invite.guardian, reason::DECLINED);
        false
    });
    for reply in replies.read().filter(|reply| reply.owner == Owner::Academy) {
        let Some(invite) = academies.invites.remove(&reply.player) else { continue };
        parties.other_prompts.remove(&reply.player);
        if !matches!(reply.input, InvitationAnswer::Accept { answer: 1 }) {
            decline(invite.guardian, reason::DECLINED);
            continue;
        }
        let (Ok(guardian), Ok(candidate)) = (players.get(invite.guardian), players.get(reply.player)) else { continue };
        if academies.busy(invite.guardian) || academies.busy(reply.player) {
            decline(invite.guardian, reason::FAILED);
            continue;
        }
        let character = candidate.player.character.id;
        let command = Command::Join {
            academy: invite.academy,
            candidate: character,
            level: candidate.level.max_level_reached(),
            listed: None,
        };
        let ask = Ask::Invite { candidate: reply.player, character };
        store.ask(&mut academies, invite.guardian, guardian.player, ask, command);
    }
}
