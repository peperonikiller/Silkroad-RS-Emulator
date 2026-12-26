//! Compare what each client was told with what is true now, and send the
//! difference. A loading client hears about it when it is back.
use super::*;
use crate::comp::net::Client;
use crate::game::party::PartyPeerItem;
use silkroad_protocol::ExpandedSilkroadTime;
use std::collections::BTreeMap;

/// Local choice, as for the party window.
const MOVES: Duration = Duration::from_secs(2);
const OPEN_WORLD: u32 = 1;

/// Both buffs of a player as the client shows them, in minutes and points.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Buffs {
    /// No minutes are left once the buff no longer grows.
    pub own: Option<(u32, u32)>,
    /// By the member who passed it on.
    pub shares: BTreeMap<u32, (u32, u32)>,
}

impl Buffs {
    fn row(member: u32, (minutes, points): (u32, u32)) -> AcademyShare {
        AcademyShare { minutes, member, points }
    }

    /// Take away what has ended. This comes before a farewell, because the
    /// client looks up the own entry for it. `now` is `None` while the points
    /// are being read.
    fn close(&mut self, client: &Client, now: Option<&Buffs>, members: Option<&AcademySnapshot>) {
        let listed = |id: u32| members.is_some_and(|now| now.members.iter().any(|member| member.id == id));
        let kept = |id: u32| listed(id) && now.is_none_or(|now| now.shares.contains_key(&id));
        let gone: Vec<_> = self.shares.extract_if(.., |&id, _| !kept(id)).collect();
        if !gone.is_empty() {
            let shares = gone.into_iter().map(|(id, _)| Self::row(id, (0, 0))).collect();
            client.send(AcademyShares::Cleared { shares });
        }
        if self.own.is_some() && (members.is_none() || now.is_some_and(|now| now.own.is_none())) {
            self.own = None;
            client.send(AcademyTraining::Cleared);
        }
    }

    /// Show what is new. The client must know the academy by now, or it stops.
    /// Its icons count the time down, so only the points are repeated.
    fn open(
        &mut self,
        client: &Client,
        now: &Buffs,
        own: u32,
        members: &AcademySnapshot,
        points: bool,
        fresh: &mut HashSet<(u32, u32)>,
    ) {
        let (mut received, mut shown) = (Vec::new(), Vec::new());
        for (&source, &buff) in &now.shares {
            if members.members.iter().all(|member| member.id != source) {
                continue;
            }
            if fresh.remove(&(own, source)) {
                received.push(Self::row(source, buff));
            } else if self.shares.get(&source).is_none_or(|old| points && old.1 != buff.1) {
                shown.push(Self::row(source, buff));
            } else {
                continue;
            }
            self.shares.insert(source, buff);
        }
        if !received.is_empty() {
            client.send(AcademyShares::Received { shares: received });
        }
        if !shown.is_empty() {
            client.send(AcademyShares::Shown { shares: shown });
        }
        if let Some(buff @ (minutes, size)) = now.own {
            let over = |buff: (u32, u32)| buff.0 == 0;
            if self.own.is_none_or(|old| over(old) != over(buff) || points && old.1 != size) {
                self.own = Some(buff);
                client.send(if over(buff) {
                    AcademyTraining::TimeOver { minutes, points: size }
                } else {
                    AcademyTraining::Shown { minutes, points: size }
                });
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Watch {
    pub(super) shown: HashMap<Entity, AcademySnapshot>,
    buffs: HashMap<Entity, Buffs>,
    /// Joined just now, which has its own message.
    entered: HashSet<Entity>,
    next_move: Duration,
}

impl Watch {
    pub fn entered(&mut self, player: Entity) {
        self.entered.insert(player);
    }

    /// The snapshot for an answer that carries it.
    pub fn present(
        &mut self,
        groups: &HashMap<u32, Group>,
        player: Entity,
        character: u32,
        players: &Query<PartyPeer>,
    ) -> Option<AcademySnapshot> {
        let group = groups.values().find(|group| group.seat(character).is_some())?;
        let online = players.iter().map(|peer| (peer.player.character.id, peer)).collect();
        // A new guardian has no place in the ranking yet.
        let snapshot = snapshot(group, &online, 0);
        self.shown.insert(player, snapshot.clone());
        Some(snapshot)
    }
}

fn place(peer: &PartyPeerItem) -> AcademyPlace {
    let position = peer.position.as_protocol();
    AcademyPlace {
        world: OPEN_WORLD,
        region: position.region,
        x: position.pos_x as i16,
        height: position.pos_y as i16,
        z: position.pos_z as i16,
    }
}

fn stamp(time: chrono::DateTime<chrono::Utc>) -> ExpandedSilkroadTime {
    time.try_into().unwrap_or_else(|_| chrono::DateTime::UNIX_EPOCH.try_into().expect("a valid year"))
}

fn snapshot(group: &Group, online: &HashMap<u32, PartyPeerItem>, honor_grade: u8) -> AcademySnapshot {
    let members = group
        .seats
        .iter()
        .map(|seat| {
            let peer = online.get(&seat.character);
            AcademyMember {
                character: seat.character,
                id: seat.character,
                model: peer.map_or(seat.model, |peer| peer.object.ref_id),
                name: seat.name.clone(),
                role: seat.role,
                unknown: 0,
                joined: stamp(seat.joined),
                level: peer.map_or(seat.level, |peer| peer.level.current_level()),
                max_level: peer.map_or(seat.max_level, |peer| peer.level.max_level_reached()),
                honor: seat.honor,
                offline: peer.is_none(),
                place: peer.map_or(AcademyPlace { world: OPEN_WORLD, ..default() }, place),
                visible_name: seat.name.clone(),
            }
        })
        .collect();
    AcademySnapshot {
        academy: group.id,
        founded: stamp(group.founded),
        honor_grade,
        notice: group.notice.clone(),
        members,
    }
}

fn farewell(id: u32, exit: Option<Exit>) -> AcademyUpdate {
    match exit {
        Some(Exit::Graduated { forced }) => AcademyUpdate::Graduated { id, forced },
        Some(Exit::Left) => AcademyUpdate::Removed { id, reason: LEFT },
        Some(Exit::Banned) => AcademyUpdate::Removed { id, reason: BANNED },
        Some(Exit::Gone) | None => AcademyUpdate::Removed { id, reason: REMOVED },
    }
}

fn member_changes(old: &AcademyMember, new: &AcademyMember, moves: bool, own: u32, out: &mut Vec<AcademyUpdate>) {
    use AcademyMemberChange::*;
    let id = new.id;
    let changes = [
        (old.name != new.name).then(|| Name { name: new.name.clone() }),
        (old.offline != new.offline).then_some(Offline { offline: new.offline }),
        (old.model != new.model).then_some(Model { model: new.model }),
        (old.level != new.level).then_some(Level { level: new.level }),
        (old.max_level != new.max_level).then_some(MaxLevel { level: new.max_level }),
        (old.honor != new.honor).then_some(Honor { points: new.honor }),
    ];
    out.extend(changes.into_iter().flatten().map(|change| AcademyUpdate::Changed { id, change }));
    if moves && old.place != new.place && !new.offline && id != own {
        out.push(AcademyUpdate::Moved { id, name: new.name.clone(), place: new.place });
    }
}

/// `None` when the change has no message of its own and needs the whole list.
fn changes(
    old: &AcademySnapshot,
    new: &AcademySnapshot,
    own: u32,
    moves: bool,
    exits: &HashMap<u32, Exit>,
) -> Option<Vec<AcademyUpdate>> {
    let mut out = Vec::new();
    if old.honor_grade != new.honor_grade {
        // The message for one grade cannot take it away.
        if new.honor_grade == 0 {
            return None;
        }
        out.push(AcademyUpdate::Grade { grade: new.honor_grade });
    }
    for gone in old.members.iter().filter(|old| new.members.iter().all(|new| new.id != old.id)) {
        out.push(farewell(gone.id, exits.get(&gone.id).copied()));
    }
    for member in &new.members {
        match old.members.iter().find(|old| old.id == member.id) {
            None => out.push(AcademyUpdate::Joined { member: member.clone() }),
            Some(old) if old.role != member.role || old.joined != member.joined => return None,
            Some(old) => member_changes(old, member, moves, own, &mut out),
        }
    }
    if old.notice != new.notice {
        out.push(AcademyUpdate::Notice { notice: new.notice.clone() });
    }
    Some(out)
}

pub(super) fn publish(
    mut academies: ResMut<Academies>,
    ranking: Res<ranking::Ranking>,
    mut training: ResMut<training::Training>,
    players: Query<PartyPeer>,
    time: Res<Time<Real>>,
) {
    academies.forget();
    if academies.groups.is_empty() && academies.watch.shown.is_empty() {
        return;
    }
    let Academies { groups, closed, exits, watch, .. } = &mut *academies;
    let moves = time.elapsed() >= watch.next_move;
    if moves {
        watch.next_move = time.elapsed() + MOVES;
    }
    let online: HashMap<u32, _> = players.iter().map(|peer| (peer.player.character.id, peer)).collect();
    watch.shown.retain(|&player, _| players.contains(player));
    watch.buffs.retain(|&player, _| players.contains(player));
    watch.entered.retain(|&player| players.contains(player));
    let clock = chrono::Utc::now();
    let current: HashMap<u32, AcademySnapshot> =
        groups.iter().map(|(&id, group)| (id, snapshot(group, &online, ranking::grade_for(&ranking, group)))).collect();
    for (&character, peer) in &online {
        if peer.player.character.state != SpawningState::Finished {
            continue;
        }
        let now = current.values().find(|academy| academy.members.iter().any(|member| member.id == character));
        let buffs = training.buffs(character, clock);
        if let Some(shown) = watch.buffs.get_mut(&peer.entity) {
            let same = now.filter(|now| watch.shown.get(&peer.entity).is_some_and(|old| old.academy == now.academy));
            shown.close(peer.client, buffs.as_ref(), same);
        }
        let mut open = |now: &AcademySnapshot| {
            if let Some(buffs) = &buffs {
                let shown = watch.buffs.entry(peer.entity).or_default();
                shown.open(peer.client, buffs, character, now, moves, &mut training.fresh);
            }
        };
        if let Some(old) = watch.shown.get_mut(&peer.entity) {
            match now.filter(|now| now.academy == old.academy) {
                Some(now) => {
                    match changes(old, now, character, moves, exits) {
                        Some(updates) => updates.into_iter().for_each(|update| peer.client.send(update)),
                        None => peer.client.send(AcademyInfo(now.clone())),
                    }
                    let mut told = now.clone();
                    if !moves {
                        // A move that was not sent yet is still a difference.
                        for member in &mut told.members {
                            if let Some(old) = old.members.iter().find(|old| old.id == member.id) {
                                member.place = old.place;
                            }
                        }
                    }
                    *old = told;
                    open(now);
                    continue;
                },
                None => {
                    peer.client.send(if closed.contains(&old.academy) {
                        AcademyUpdate::Disbanded
                    } else {
                        farewell(character, exits.get(&character).copied())
                    });
                    watch.shown.remove(&peer.entity);
                },
            }
        }
        let Some(now) = now else { continue };
        if watch.entered.remove(&peer.entity) {
            peer.client.send(AcademyUpdate::Entered(AcademyEntered::Success { academy: now.clone() }));
        } else {
            peer.client.send(AcademyInfo(now.clone()));
        }
        watch.shown.insert(peer.entity, now.clone());
        open(now);
    }
}
