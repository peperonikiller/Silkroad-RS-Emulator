use crate::comp::{exp::Leveled, gold::GoldPouch, npc::NPC, pos::Position, GameEntity, Health};
use crate::game::target::{Target, MAX_TARGET_DISTANCE};
use crate::{
    comp::{net::Client, player::Player},
    ext::DbPool,
    input::PlayerInputEvent,
    tasks::TaskCreator,
};
use bevy::prelude::*;
use cgmath::MetricSpace;
use silkroad_protocol::local_guild::*;
use std::collections::{HashMap, VecDeque};
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

type States = HashMap<i32, (GuildState, Vec<GuildRow>)>;
#[derive(Resource, Default)]
pub(crate) struct Directory(pub HashMap<Entity, (u32, String)>, HashMap<Entity, u32>);
use silkroad_protocol::party::InvitationAnswer;
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Native<'w, 's> {
    breaks: MessageReader<'w, 's, PlayerInputEvent<GuildBreak>>,
    leaves: MessageReader<'w, 's, PlayerInputEvent<GuildLeave>>,
    invites: MessageReader<'w, 's, PlayerInputEvent<GuildInvite>>,
    transfers: MessageReader<'w, 's, PlayerInputEvent<GuildTransfer>>,
    grants: MessageReader<'w, 's, PlayerInputEvent<GuildPermissions>>,
    kicks: MessageReader<'w, 's, PlayerInputEvent<GuildKick>>,
    answers: MessageReader<'w, 's, crate::game::prompts::Reply>,
    exchanges: Res<'w, crate::game::exchange::Exchanges>,
    revivals: Res<'w, crate::game::revival::Offers>,
    clock: Res<'w, Time>,
    parties: Res<'w, crate::game::party::Parties>,
    objects: Query<'w, 's, &'static GameEntity>,
}
fn acknowledge(client: &Client, op: u8, status: &str) {
    let result = match (op, status) {
        (TRANSFER, "Leadership transferred")
        | (PERMISSIONS, "Permissions updated")
        | (DISBAND, "Guild disbanded")
        | (LEAVE, "Left guild")
        | (REMOVE, "Member removed")
        | (INVITE, "Invitation sent") => GuildAck::Success,
        _ => GuildAck::Failure {
            error: match status {
                "Guild is full" => 0x4c13,
                "Already a member or invited" => 0x4c12,
                _ => 0x4c06,
            },
        },
    };
    match op {
        TRANSFER => client.send(GuildTransferReply { result }),
        PERMISSIONS => client.send(GuildPermissionsReply { result }),
        DISBAND => client.send(GuildBreakReply { result }),
        LEAVE => client.send(GuildLeaveReply { result }),
        REMOVE => client.send(GuildKickReply { result }),
        INVITE => client.send(GuildInviteReply { result }),
        _ => {},
    }
}
impl Directory {
    pub(crate) fn has_prompt(&self, e: Entity) -> bool {
        self.1.contains_key(&e)
    }
    fn update(&mut self, entity: Entity, state: &GuildState) {
        if state.grade > 0 {
            self.0.insert(entity, (state.guild, state.name.clone()));
        } else {
            self.0.remove(&entity);
        }
    }
}
#[derive(Default)]
pub(super) struct Queue {
    local: std::collections::HashSet<Entity>,
    last: HashMap<Entity, GuildState>,
    jobs: VecDeque<(Entity, GuildRequest)>,
    active_op: u8,
    active: Option<(Entity, Receiver<Result<States, sqlx::Error>>)>,
}

async fn apply(
    pool: sqlx::PgPool,
    actor: i32,
    req: GuildRequest,
    ids: Vec<i32>,
    balance: Option<u64>,
) -> Result<States, sqlx::Error> {
    let mut tx = pool.begin().await?;
    if balance.is_some() {
        sqlx::query("SET LOCAL lock_timeout = '250ms'")
            .execute(&mut *tx)
            .await?;
    }
    let status = if req.op == REFRESH {
        String::new()
    } else {
        sqlx::query_scalar::<_, String>("SELECT local_guild_command($1,$2,$3,$4)")
            .bind(actor)
            .bind(req.op as i32)
            .bind(req.guild as i32)
            .bind(req.argument)
            .fetch_one(&mut *tx)
            .await?
    };
    if status == "Guild created" {
        let remaining = balance
            .and_then(|n| n.checked_sub(FEE))
            .ok_or(sqlx::Error::RowNotFound)?;
        sqlx::query_scalar::<_, i32>("UPDATE characters SET gold=$1 WHERE id=$2 RETURNING id")
            .bind(remaining as i64)
            .bind(actor)
            .fetch_one(&mut *tx)
            .await?;
    }
    let rows = sqlx::query_as::<_, (i32, i32, String, i16, String, String, i16, i16,i32,i32,i32,i32)>(
        "SELECT p.id,coalesce(g.id,0),coalesce(g.name,''),coalesce(m.grade,0)::smallint,
         coalesce(s.charname,''),coalesce(c.charname,''),coalesce(r.grade,0)::smallint,coalesce(c.level,0)::smallint,coalesce(c.id,0),coalesce(c.character_type,0)::int,coalesce(c.region,0)::int,coalesce(r.rights,0)
         FROM characters p LEFT JOIN local_guild_member m ON m.character_id=p.id
         LEFT JOIN local_guild_invite i ON i.character_id=p.id AND i.expires>now()
         LEFT JOIN characters s ON s.id=i.sender
         LEFT JOIN local_guild g ON g.id=coalesce(m.guild_id,i.guild_id)
         LEFT JOIN local_guild_member r ON r.guild_id=m.guild_id
         LEFT JOIN characters c ON c.id=r.character_id
         WHERE p.id=ANY($1) ORDER BY p.id,r.grade DESC,c.charname",
    )
    .bind(ids)
    .fetch_all(&mut *tx)
    .await?;
    let mut states = States::new();
    for (id, g, name, grade, inviter, member, rank, level, character, model, region, rights) in rows {
        let (state, native) = states.entry(id).or_insert_with(|| {
            (
                GuildState {
                    guild: g as u32,
                    name,
                    grade: grade as u8,
                    inviter,
                    ..Default::default()
                },
                Vec::new(),
            )
        });
        if rank > 0 {
            if id == character {
                state.rights = rights as u8;
            }
            native.push(GuildRow {
                id: character as u32,
                name: member.clone(),
                rank: u8::from(rank != 3),
                level: level as u8,
                model: model as u32,
                region: region as u16,
                permissions: rights as u32,
                nickname: if rank == 2 { "Officer".into() } else { String::new() },
                ..default()
            });
            state.members.push(Member {
                id: character as u32,
                rights: rights as u8,
                name: member,
                grade: rank as u8,
                level: level as u8,
            });
        }
    }
    tx.commit().await?;
    if let Some(s) = states.get_mut(&actor) {
        s.0.status = status;
    }
    Ok(states)
}

// Only subscribers receive the local extension. Never trust a client-supplied actor.
pub(super) fn handle(
    mut q: Local<Queue>,
    mut native: Native,
    mut directory: ResMut<Directory>,
    mut creations: MessageReader<PlayerInputEvent<GuildCreate>>,
    mut founders: Query<(
        &Health,
        &Position,
        &Leveled,
        &mut GoldPouch,
        &crate::comp::inventory::PlayerInventory,
        Option<&Target>,
        &GameEntity,
    )>,
    npcs: Query<(&GameEntity, &Position, &NPC)>,
    mut input: MessageReader<PlayerInputEvent<GuildRequest>>,
    connected: Query<Entity, (With<Client>, With<Player>)>,
    players: Query<(&Client, &Player)>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
) {
    directory.0.retain(|e, _| players.contains(*e));
    directory.1.retain(|e, _| players.contains(*e));
    q.local.retain(|e| players.contains(*e));
    q.last.retain(|entity, _| players.contains(*entity));
    for event in input.read() {
        if let Ok((client, p)) = players.get(event.player) {
            if p.character.state != silkroad_game_base::SpawningState::Finished {
                continue;
            }
            directory.1.remove(&event.player);
            q.local.insert(event.player);
            let req = &event.input;
            if req.op == REFRESH && q.jobs.iter().any(|(e, r)| *e == event.player && r.op == REFRESH) {
                continue;
            }
            if matches!(req.op, CREATE | TRANSFER)
                || req.argument.len() > 32
                || req.op > DISBAND
                || q.jobs.len() >= 128
                || q.jobs.iter().any(|(e, _)| *e == event.player)
            {
                let mut state = q.last.get(&event.player).cloned().unwrap_or_default();
                state.status = "Request unavailable. Refresh and retry.".into();
                client.send(state);
                continue;
            }
            q.last.entry(event.player).or_default();
            q.jobs.push_back((event.player, req.clone()));
        }
    }
    for e in connected.iter() {
        if !q.last.contains_key(&e)
            && players
                .get(e)
                .is_ok_and(|(_, p)| p.character.state == silkroad_game_base::SpawningState::Finished)
        {
            q.last.insert(e, GuildState::default());
            q.jobs.push_back((
                e,
                GuildRequest {
                    op: REFRESH,
                    guild: 0,
                    argument: String::new(),
                },
            ));
        }
    }
    // The shared 3080 answer has no invitation ID. Only route it to the
    // owner of the open prompt. Party processing runs before this system.
    let mut requests = Vec::new();
    for ev in native.answers.read().filter(|ev| ev.owner == crate::game::prompts::Owner::Guild) {
        if let Some(guild) = directory.1.remove(&ev.player) {
            let op = if matches!(ev.input, InvitationAnswer::Accept { answer: 1 }) {
                ACCEPT
            } else {
                DECLINE
            };
            requests.push((ev.player, op, None, String::new(), Some(guild)));
        }
    }
    for e in native.breaks.read() {
        requests.push((e.player, DISBAND, Some(e.input.npc), String::new(), None));
    }
    for e in native.leaves.read() {
        requests.push((e.player, LEAVE, Some(e.input.npc), String::new(), None));
    }
    for e in native.invites.read() {
        requests.push((e.player, INVITE, None, e.input.name.clone(), None));
    }
    for e in native.kicks.read() {
        requests.push((e.player, REMOVE, None, e.input.name.clone(), None));
    }
    for e in native.transfers.read() {
        requests.push((e.player, TRANSFER, Some(e.input.npc), e.input.member.to_string(), None));
    }
    for e in native.grants.read() {
        let rows = &e.input.changes;
        let batch = if (1..=49).contains(&rows.len()) {
            rows.iter()
                .map(|row| format!("{}:{}", row.member, row.rights))
                .collect::<Vec<_>>()
                .join(",")
        } else {
            String::new()
        };
        requests.push((e.player, PERMISSIONS, None, batch, None));
    }
    for (e, op, npc, argument, expected) in requests {
        let Ok((client, p)) = players.get(e) else { continue };
        let reject = || {
            if q.local.contains(&e) {
                let mut s = q.last.get(&e).cloned().unwrap_or_default();
                s.status = if op == TRANSFER {
                    "Select Guild Manager Leebaek nearby and retry."
                } else {
                    "Request unavailable. Refresh and retry."
                }
                .into();
                client.send(s);
            } else {
                acknowledge(client, op, "");
            }
        };
        let Some(guild) = expected.or_else(|| directory.0.get(&e).map(|v| v.0)) else {
            reject();
            continue;
        };
        let nearby = npc.is_none_or(|uid| {
            founders.get(e).is_ok_and(|(hp, pos, _, _, _, target, _)| {
                !hp.is_dead()
                    && target.and_then(|t| npcs.get(t.entity()).ok()).is_some_and(|(n, loc, manager)| {
                        n.unique_id == uid
                            && manager.option_mask & CREATE_MASK != 0
                            && loc.position().distance2(pos.position().0) < MAX_TARGET_DISTANCE
                    })
            })
        });
        if !nearby
            || p.character.state != silkroad_game_base::SpawningState::Finished
            || (op != PERMISSIONS && argument.len() > 32)
            || q.jobs.len() >= 128
            || q.jobs.iter().any(|(actor, _)| *actor == e)
            || (q.local.contains(&e) && !matches!(op, TRANSFER | PERMISSIONS))
        {
            reject();
            continue;
        }
        q.jobs.push_back((e, GuildRequest { op, guild, argument }));
    }
    for event in creations.read() {
        let actor = event.player;
        let Ok((client, player)) = players.get(actor) else {
            continue;
        };
        let Ok((hp, pos, level, mut gold, inventory, selected, model)) = founders.get_mut(actor) else {
            continue;
        };
        let req = &event.input;
        let at_manager = selected
            .and_then(|t| npcs.get(t.entity()).ok())
            .is_some_and(|(npc, loc, manager)| {
                manager.option_mask & CREATE_MASK != 0
                    && npc.unique_id == req.npc
                    && loc.position().distance2(pos.position().0) < MAX_TARGET_DISTANCE
            });
        let id = player.character.id as i32;
        let mut state = q.last.get(&actor).cloned().unwrap_or_default();
        let result = if !at_manager || player.character.state != silkroad_game_base::SpawningState::Finished {
            Err((0x4c06, "Speak to a nearby Guild Manager."))
        } else if hp.is_dead() {
            Err((0x4c07, "Resurrect before founding a guild."))
        } else if level.current_level() < MIN_LEVEL {
            Err((0x4c0a, "Level 20 required."))
        } else if inventory.busy() {
            Err((0x4c06, "Please wait and try again."))
        } else if gold.amount() < FEE {
            Err((0x4c0c, "You need 500,000 gold."))
        } else if !(3..=16).contains(&req.name.len()) {
            Err((0x4c18, "Use 3-16 characters."))
        } else if q.active.as_ref().is_some_and(|job| job.0 == actor) || q.jobs.iter().any(|job| job.0 == actor) {
            Err((0x4c06, "Please wait and try again."))
        } else {
            // Keep the live pouch exclusively borrowed through the DB commit.
            let cmd = GuildRequest {
                op: CREATE,
                guild: 0,
                argument: req.name.clone(),
            };
            let task = apply((**pool).clone(), id, cmd, vec![id], Some(gold.amount()));
            match tasks.create_task(task).blocking_recv() {
                Ok(Ok(mut rows)) if rows.contains_key(&id) => {
                    state = rows.remove(&id).unwrap().0;
                    match state.status.as_str() {
                        "Guild created" => {
                            gold.spend(FEE);
                            Ok(Creation::Success {
                                guild: state.guild,
                                name: state.name.clone(),
                                level: 1,
                                points: 0,
                                title_len: 0,
                                notice_len: 0,
                                emblem: 0,
                                flags: 0,
                                count: 1,
                                id: id as u32,
                                master: player.character.name.clone(),
                                rank: 0,
                                character_level: level.current_level(),
                                contribution: 0,
                                donation: 0,
                                model: model.ref_id,
                                online: 1,
                                permissions: ALL_RIGHTS as u32,
                                nickname: String::new(),
                                remaining: 0,
                                siege: 0,
                                region: pos.as_protocol().region,
                                last_seen: 0,
                                reserved: 0,
                                status: 0,
                                alliance_count: 0,
                            })
                        },
                        "Guild name taken" => Err((0x4c1a, "Guild name taken.")),
                        "Already a member or invited" => Err((0x4c12, "Already a member or invited.")),
                        _ => Err((0x4c19, "Invalid guild name.")),
                    }
                },
                _ => Err((0x4c1b, "Guild database unavailable.")),
            }
        };
        let result = result.unwrap_or_else(|(error, msg)| {
            state.status = msg.into();
            Creation::Failure { error }
        });
        directory.update(actor, &state);
        if q.local.contains(&actor) {
            client.send(state.clone());
        } else {
            client.send(GuildCreated { result });
        }
        state.status.clear();
        q.last.insert(actor, state);
    }
    if let Some((actor, mut rx)) = q.active.take() {
        match rx.try_recv() {
            Err(TryRecvError::Empty) => {
                q.active = Some((actor, rx));
                return;
            },
            Ok(Ok(mut states)) => {
                let queue = &mut *q;
                for (&entity, prev) in &mut queue.last {
                    let Ok((client, p)) = players.get(entity) else { continue };
                    if let Some((mut state, mut members)) = states.remove(&(p.character.id as i32)) {
                        directory.update(entity, &state);
                        if state.inviter.is_empty() {
                            directory.1.remove(&entity);
                        }
                        if !queue.local.contains(&entity) {
                            if entity == actor {
                                acknowledge(client, queue.active_op, &state.status);
                            }
                            if prev.grade > 0 && state.grade == 0 {
                                if queue.active_op == DISBAND {
                                    client.send(GuildChange::Disband);
                                } else {
                                    client.send(GuildChange::Removed {
                                        id: p.character.id as u32,
                                        reason: if queue.active_op == LEAVE { 1 } else { 2 },
                                    });
                                }
                            }
                        }
                        if entity == actor || state != *prev {
                            if queue.local.contains(&entity) {
                                client.send(state.clone());
                            } else if state.grade > 0 && members.iter().filter(|m| m.rank == 0).count() == 1 {
                                for m in &mut members {
                                    m.online =
                                        players.iter().any(|(_, other)| other.character.id as u32 == m.id) as u32;
                                }
                                client.send(GuildBegin);
                                client.send(GuildRoster {
                                    id: state.guild,
                                    name: state.name.clone(),
                                    level: 1,
                                    points: 0,
                                    title_len: 0,
                                    notice_len: 0,
                                    emblem: 0,
                                    flags: 0,
                                    members,
                                    alliances: 0,
                                });
                                client.send(GuildEnd);
                            }
                        }
                        state.status.clear();
                        *prev = state;
                    }
                }
            },
            err => {
                tracing::error!(?err, "Guild request failed");
                if let Ok((client, _)) = players.get(actor) {
                    if !q.local.contains(&actor) {
                        acknowledge(client, q.active_op, "");
                        q.last.remove(&actor);
                        return;
                    }
                    let mut state = q.last.get(&actor).cloned().unwrap_or_default();
                    state.status = "Guild database unavailable".into();
                    client.send(state);
                }
            },
        }
    }
    for (&e, state) in &q.last {
        if state.inviter.is_empty()
            || q.local.contains(&e)
            || directory.has_prompt(e)
            || native.parties.has_prompt(e)
            || native.exchanges.busy(e)
            || native.revivals.has_prompt(e, native.clock.elapsed())
            || q.jobs.iter().any(|(actor, _)| *actor == e)
        {
            continue;
        }
        let Ok((client, _)) = players.get(e) else { continue };
        let uid = connected
            .iter()
            .find(|sender| {
                players
                    .get(*sender)
                    .is_ok_and(|(_, p)| p.character.name == state.inviter)
            })
            .and_then(|sender| native.objects.get(sender).ok())
            .map_or(0, |g| g.unique_id);
        client.send(silkroad_protocol::party::PartyInvitation::Guild {
            uid,
            sender: state.inviter.clone(),
            guild: state.name.clone(),
        });
        directory.1.insert(e, state.guild);
    }
    if let Some((actor, req)) = q.jobs.pop_front() {
        q.active_op = req.op;
        let Ok((_, p)) = players.get(actor) else { return };
        let id = p.character.id as i32;
        let ids = if req.op == REFRESH {
            vec![id]
        } else {
            q.last
                .keys()
                .filter_map(|e| players.get(*e).ok().map(|(_, p)| p.character.id as i32))
                .collect()
        };
        q.active = Some((actor, tasks.create_task(apply((**pool).clone(), id, req, ids, None))));
    }
}
