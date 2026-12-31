use crate::comp::{exp::Leveled, gold::GoldPouch, npc::NPC, pos::Position, GameEntity, Health};
use crate::game::target::{Target, MAX_TARGET_DISTANCE};
use crate::{
    comp::{net::Client, player::Player},
    ext::DbPool,
    input::PlayerInputEvent,
    tasks::TaskCreator,
};
use bevy::prelude::*;
use silkroad_protocol::guild_events::GuildPlate;
use silkroad_protocol::local_guild::*;
use crate::comp::inventory::PlayerInventory;
use crate::event::ClientDisconnectedEvent;
use crate::persistence::{BalanceWrite, ProgressionWrites, VitalWrites, WriteOutcome};
use sqlx::PgConnection;
use std::collections::{HashMap, VecDeque};
use std::time::Duration;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

use super::guild_extras::{election::{self, Election}, guard, sheet::{self, Person, Sheet}};

type States = HashMap<i32, (GuildState, Vec<GuildRow>, Sheet)>;
/// Not a request. Tells the clients of some guilds what changed.
const SYNC: u8 = u8::MAX;
// Same as party invitations.
const PROMPT_TIMEOUT: Duration = Duration::from_secs(30);
/// Before a failed `SYNC` runs again.
const SYNC_RETRY: Duration = Duration::from_secs(5);

struct Prompt {
    guild: u32,
    expires_at: Duration,
}
#[derive(Resource, Default)]
pub(crate) struct Directory(
    pub HashMap<Entity, (u32, String)>,
    HashMap<Entity, Prompt>,
    pub(super) HashMap<Entity, super::guild_extras::Offer>,
    /// Guilds that must be read again.
    std::collections::HashSet<u32>,
    /// Questions about a guild war.
    pub(super) HashMap<Entity, super::guild_wars::Offer>,
);
use silkroad_protocol::party::InvitationAnswer;
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Native<'w, 's> {
    breaks: MessageReader<'w, 's, PlayerInputEvent<GuildBreak>>,
    leaves: MessageReader<'w, 's, PlayerInputEvent<GuildLeave>>,
    invites: MessageReader<'w, 's, PlayerInputEvent<GuildInvite>>,
    transfers: MessageReader<'w, 's, PlayerInputEvent<GuildTransfer>>,
    grants: MessageReader<'w, 's, PlayerInputEvent<GuildPermissions>>,
    kicks: MessageReader<'w, 's, PlayerInputEvent<GuildKick>>,
    config: Option<Res<'w, crate::config::GameConfig>>,
    answers: MessageReader<'w, 's, crate::game::prompts::Reply>,
    exchanges: Res<'w, crate::game::exchange::Exchanges>,
    revivals: Res<'w, crate::game::revival::Offers>,
    clock: Res<'w, Time>,
    parties: Res<'w, crate::game::party::Parties>,
    objects: Query<'w, 's, &'static GameEntity>,
}
/// Success of an invitation shows nothing (00DBCC00), so the inviter hears of a
/// refusal by a second answer: "Canceled the application for the guild."
fn invitation_refused(q: &Queue, guest: Entity, players: &Query<(&Client, &Player)>) {
    let Some(inviter) = q.last.get(&guest).map(|state| &state.inviter).filter(|name| !name.is_empty()) else { return };
    let mut natives = q.last.keys().filter(|e| !q.local.contains(e)).filter_map(|e| players.get(*e).ok());
    if let Some((client, _)) = natives.find(|(_, player)| player.character.name == *inviter) {
        client.send(GuildInviteReply { result: GuildAck::Failure { error: 0x4c16 } });
    }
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
                guard::SAME_GUILD => 0x4c12,
                guard::OTHER_GUILD => 0x4c17,
                guard::NOT_NEAR => 0x4c60,
                guard::NOT_FOUND => 0x4c1d,
                guard::MASTER_STAYS | "Transfer leadership first" => 0x4c1f,
                "Invite permission required" | "Remove permission required" | "Guild master required" => 0x4c1e,
                "Invalid member or insufficient rank" => 0x4c24,
                "Choose another character" | "Invalid member" => 0x4c1d,
                "Refresh your guild" => 0x4c25,
                guard::STORAGE_IN_USE if op == PERMISSIONS => 0x4c4c,
                guard::STORAGE_IN_USE => 0x4c48,
                guard::STORAGE_FILLED => 0x4c1b,
                guard::ALLIED => 0x4c20,
                guard::UNION_CHAT_FULL => 0x4c4b,
                guard::AT_WAR => 0x4c46,
                guard::ELECTION if op == LEAVE => 0x4c38,
                guard::ELECTION if op == REMOVE => 0x4c39,
                guard::ELECTION | guard::INVITED | guard::WAIT => 0x4c06,
                // "The guild task has not been carried out. Please try again."
                _ => 0x4c1b,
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
        self.1.contains_key(&e) || self.2.contains_key(&e) || self.4.contains_key(&e)
    }
    /// Show this guild again to every member who is here, and to its allies.
    pub(crate) fn reload(&mut self, guild: u32) {
        self.3.insert(guild);
    }
    #[cfg(test)]
    pub(crate) fn reloads(&self, guild: u32) -> bool {
        self.3.contains(&guild)
    }
    fn update(&mut self, entity: Entity, state: &GuildState) {
        if state.grade > 0 {
            self.0.insert(entity, (state.guild, state.name.clone()));
        } else {
            self.0.remove(&entity);
        }
    }
}
#[derive(Resource)]
pub(crate) struct Queue {
    // Clients that sent the private guild request in this session. Only they
    // may receive GuildState, the official client has no handler for it.
    local: std::collections::HashSet<Entity>,
    last: HashMap<Entity, GuildState>,
    jobs: VecDeque<(Entity, GuildRequest)>,
    active_op: u8,
    active: Option<(Entity, Receiver<Result<States, sqlx::Error>>)>,
    foundings: Vec<Founding>,
    attempts: super::limits::Throttle,
    // What each client of the official kind was sent last.
    sheets: HashMap<Entity, Sheet>,
    presence: sheet::Presence,
    whereabouts: sheet::Whereabouts,
    stale: std::collections::BTreeSet<i32>,
    // The guilds that the active `SYNC` reads.
    syncing: Vec<i32>,
    retry_at: Duration,
    pub(super) elections: HashMap<u32, Election>,
    /// Clients that received a new roster in this frame. It cleared their wars.
    pub(super) rosters: Vec<Entity>,
    /// Pairs of guilds at war, kept by `guild_wars`.
    pub(super) hostile: std::collections::HashSet<(u32, u32)>,
}

impl Default for Queue {
    fn default() -> Self {
        Queue {
            local: default(),
            last: default(),
            jobs: default(),
            active_op: REFRESH,
            active: None,
            foundings: Vec::new(),
            // Each attempt that gets this far runs a transaction and is free
            // when the name is taken.
            attempts: super::limits::Throttle::new(3, Duration::from_secs(2)),
            sheets: default(),
            presence: default(),
            whereabouts: default(),
            stale: default(),
            syncing: Vec::new(),
            retry_at: Duration::ZERO,
            elections: default(),
            rosters: Vec::new(),
            hostile: default(),
        }
    }
}

impl Queue {
    fn founding(&self, player: Entity) -> bool {
        self.foundings.iter().any(|job| job.player == player)
    }

    /// Whether this guild is voting for a new master.
    pub(crate) fn votes(&self, guild: u32) -> bool {
        self.elections.contains_key(&guild)
    }

    #[cfg(test)]
    pub(crate) fn start_vote(&mut self, guild: u32) {
        self.elections.insert(guild, Election::new(1, election::Roll::default(), Duration::ZERO));
    }

    /// Reads these guilds again and tells their online members what changed.
    pub(super) fn sync(&mut self, guilds: Vec<i32>) {
        self.stale.extend(guilds);
    }

    pub(super) fn at_war(&self, one: u32, other: u32) -> bool {
        self.hostile.contains(&(one, other)) || self.hostile.contains(&(other, one))
    }

    /// Whether the guild is in any war.
    pub(crate) fn wages_war(&self, guild: u32) -> bool {
        self.hostile.iter().any(|&(one, other)| one == guild || other == guild)
    }

    #[cfg(test)]
    pub(crate) fn start_war(&mut self, one: u32, other: u32) {
        self.hostile.insert((one, other));
    }

    /// Whether this character is in the roster on the screen of the player.
    pub(super) fn lists(&self, player: Entity, character: u32) -> bool {
        self.last.get(&player).is_some_and(|state| state.members.iter().any(|member| member.id == character))
    }

    /// The client of this player already shows the new role.
    pub(super) fn knows_role(&mut self, player: Entity, member: u32, role: u8) {
        if let Some(person) = self.sheets.get_mut(&player).and_then(|sheet| sheet.people.get_mut(&member)) {
            person.role = role;
        }
    }

    /// A breakup immediately clears the map used by the next 38F5/12.
    pub(super) fn forget_alliance(&mut self, player: Entity) {
        if let Some(sheet) = self.sheets.get_mut(&player) {
            sheet.alliance = None;
        }
    }

    /// What the client of this member was sent last.
    pub(super) fn sheet(&self, player: Entity) -> Option<&Sheet> {
        self.sheets.get(&player)
    }

    /// The rights of this character in its guild.
    pub(super) fn rights(&self, player: Entity, character: u32) -> i32 {
        let member = self.last.get(&player).and_then(|state| state.members.iter().find(|member| member.id == character));
        member.map_or(0, |member| member.rights.into())
    }

    pub(super) fn is_local(&self, player: Entity) -> bool {
        self.local.contains(&player)
    }

    #[cfg(test)]
    pub(super) fn subscribe_local(&mut self, player: Entity) {
        self.local.insert(player);
    }

    #[cfg(test)]
    pub(super) fn remember_sheet(&mut self, player: Entity, sheet: Sheet) {
        self.sheets.insert(player, sheet);
    }

    #[cfg(test)]
    pub(crate) fn remember(&mut self, player: Entity, state: GuildState) {
        self.last.insert(player, state);
    }

    #[cfg(test)]
    pub(crate) fn appoint_for_test(&mut self, player: Entity, character: u32, role: u8) {
        use super::guild_extras::sheet::Person;
        let person = Person { name: String::new(), contribution: 0, title: String::new(), role };
        self.sheets.entry(player).or_default().people.insert(character, person);
    }

    pub(crate) fn is_master(&self, player: Entity) -> bool {
        self.last.get(&player).is_some_and(|state| state.grade == 3)
    }

    /// The master, the deputies and the battle administrator (help rows 83 and 87).
    pub(crate) fn leads_battles(&self, player: Entity, character: u32) -> bool {
        use silkroad_protocol::guild_war::role::{BATTLE, DEPUTY};
        self.is_master(player) || matches!(self.siege_role(player, character), DEPUTY | BATTLE)
    }

    /// The role in a fortress. The master is the commander.
    pub(crate) fn siege_role(&self, player: Entity, character: u32) -> u8 {
        if self.is_master(player) {
            return silkroad_protocol::guild_war::role::COMMANDER;
        }
        self.sheet(player).and_then(|sheet| sheet.people.get(&character)).map_or(0, |person| person.role)
    }

    /// Everybody else in the guild sees who came or left.
    fn announce_presence(
        &mut self,
        directory: &Directory,
        players: &Query<(&Client, &Player)>,
        founders: &Query<Founder>,
        now: Duration,
    ) {
        let online = directory.0.keys().filter_map(|e| players.get(*e).ok()).map(|(_, p)| p.character.id).collect();
        let mut changes = self.presence.changes(online);
        let members = directory.0.keys().filter_map(|e| {
            let (_, pos, level, ..) = founders.get(*e).ok()?;
            let place = sheet::Place {
                level: level.current_level(),
                highest: level.max_level_reached(),
                region: pos.as_protocol().region,
            };
            Some((players.get(*e).ok()?.1.character.id, place))
        });
        changes.extend(self.whereabouts.changes(members, now));
        for change in changes {
            for (&entity, known) in &self.sheets {
                let Ok((client, player)) = players.get(entity) else { continue };
                if !self.local.contains(&entity)
                    && player.character.id != change.id()
                    && known.people.contains_key(&change.id())
                {
                    client.send(GuildChange::Member { info: change.clone() });
                }
            }
        }
    }
}

/// A guild being created. Until it settles the player's bag is locked and the
/// wallet is fenced, exactly as for a merchant checkout.
struct Founding {
    player: Entity,
    character: u32,
    write: BalanceWrite<Founded, 1>,
    discarding: bool,
}

#[derive(Debug)]
enum Founded {
    Created(Box<GuildState>),
    Rejected(String),
    RolledBack,
    /// The stored wallet differs from the live one, or the commit result is unknown.
    Reload,
}

type Founder = (
    &'static Health,
    &'static Position,
    &'static Leveled,
    &'static mut GoldPouch,
    &'static mut PlayerInventory,
    Option<&'static Target>,
    &'static GameEntity,
);

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Wallets<'w, 's> {
    progression: ResMut<'w, ProgressionWrites>,
    vitals: ResMut<'w, VitalWrites>,
    entities: Query<'w, 's, Entity>,
    disconnect: MessageWriter<'w, ClientDisconnectedEvent>,
}

pub(super) async fn command(
    db: &mut PgConnection,
    actor: i32,
    op: u8,
    guild: u32,
    argument: &str,
) -> Result<String, sqlx::Error> {
    sqlx::query_scalar::<_, String>("SELECT local_guild_command($1,$2,$3,$4)")
        .bind(actor)
        .bind(op as i32)
        .bind(guild as i32)
        .bind(argument)
        .fetch_one(db)
        .await
}

/// The guilds that a request of this character can change.
async fn guilds_of(db: &mut PgConnection, actor: i32) -> Result<Vec<i32>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT guild_id FROM local_guild_member WHERE character_id=$1
         UNION SELECT guild_id FROM local_guild_invite WHERE character_id=$1",
    )
    .bind(actor)
    .fetch_all(db)
    .await
}

/// Online members and invited characters of these guilds.
async fn audience(db: &mut PgConnection, guilds: &[i32], online: &[i32]) -> Result<Vec<i32>, sqlx::Error> {
    if guilds.is_empty() {
        return Ok(Vec::new());
    }
    sqlx::query_scalar(
        "SELECT character_id FROM local_guild_member WHERE guild_id=ANY($1) AND character_id=ANY($2)
         UNION SELECT character_id FROM local_guild_invite WHERE guild_id=ANY($1) AND character_id=ANY($2)",
    )
    .bind(guilds)
    .bind(online)
    .fetch_all(db)
    .await
}

/// Runs one request and returns the state of the online characters it can affect.
async fn apply(
    pool: sqlx::PgPool,
    actor: i32,
    req: GuildRequest,
    online: Vec<i32>,
    extras: bool,
) -> Result<States, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let (states, succession) = execute(&mut tx, actor, req, online, extras).await?;
    tx.commit().await?;
    for (guild, outcome, character) in succession {
        tracing::info!(guild, outcome, character, "Guild changed after a character was deleted");
    }
    Ok(states)
}

/// The state of the online members after a change that was stored elsewhere.
async fn reread(pool: sqlx::PgPool, guilds: Vec<i32>, online: Vec<i32>) -> Result<States, sqlx::Error> {
    let mut db = pool.acquire().await?;
    let guilds = sheet::with_allies(&mut db, guilds).await?;
    let ids = audience(&mut db, &guilds, &online).await?;
    load(&mut db, ids, true).await
}

type Succession = Vec<(i32, String, Option<i32>)>;

async fn execute(
    db: &mut PgConnection,
    actor: i32,
    req: GuildRequest,
    online: Vec<i32>,
    extras: bool,
) -> Result<(States, Succession), sqlx::Error> {
    let succession: Succession = sqlx::query_as("SELECT affected,outcome,person FROM local_guild_succession()")
        .fetch_all(&mut *db)
        .await?;
    let mut guilds: Vec<i32> = succession.iter().map(|row| row.0).collect();
    let mut ids = vec![actor];
    if extras && succession.iter().any(|row| row.1 == "Disbanded") {
        // The guild can have been in an alliance.
        ids.extend(&online);
    }
    let mut status = String::new();
    if req.op != REFRESH {
        // Look before and after. A command can remove its target or add one.
        guilds.extend(guilds_of(db, actor).await?);
        ids.extend(audience(db, &guilds, &online).await?);
        status = match guard::refusal(db, actor, &req, extras).await? {
            Some(refusal) => refusal.into(),
            None => {
                let status = command(db, actor, req.op, req.guild, &req.argument).await?;
                guard::explain(db, actor, &req, status).await?
            },
        };
        guilds.extend(guilds_of(db, actor).await?);
    }
    if extras {
        // The alliance page shows the level, the master and the size of each guild.
        guilds = sheet::with_allies(db, guilds).await?;
    }
    ids.extend(audience(db, &guilds, &online).await?);
    let mut states = load(db, ids, extras).await?;
    if let Some(s) = states.get_mut(&actor) {
        s.0.status = status;
    }
    Ok((states, succession))
}

async fn found(pool: sqlx::PgPool, account: i32, actor: i32, name: String, gold: u64) -> Founded {
    let attempt = async {
        let mut tx = pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '5s'").execute(&mut *tx).await?;
        let outcome = try_found(&mut tx, account, actor, &name, gold).await?;
        if !matches!(outcome, Founded::Created(_)) {
            tx.rollback().await?;
            return Ok(outcome);
        }
        // A connection loss at COMMIT cannot safely be treated as a rollback.
        Ok(match WriteOutcome::of(tx.commit().await.map(|()| 1), actor as u32, "guild creation") {
            WriteOutcome::Stored => outcome,
            WriteOutcome::Rejected => Founded::RolledBack,
            WriteOutcome::Uncertain => Founded::Reload,
        })
    };
    attempt.await.unwrap_or_else(|error: sqlx::Error| {
        tracing::error!(%error, "Guild creation rolled back");
        Founded::RolledBack
    })
}

/// Only `Created` may be committed.
async fn try_found(
    db: &mut PgConnection,
    account: i32,
    actor: i32,
    name: &str,
    gold: u64,
) -> Result<Founded, sqlx::Error> {
    let status = command(db, actor, CREATE, 0, name).await?;
    if status != "Guild created" {
        return Ok(Founded::Rejected(status));
    }
    let (Some(remaining), Ok(expected)) = (gold.checked_sub(FEE), i64::try_from(gold)) else {
        return Ok(Founded::Reload);
    };
    let owner = sqlx::query(
        "SELECT id FROM characters WHERE id=$1 AND user_id=$2 AND gold=$3 AND deletion_end IS NULL FOR UPDATE",
    )
    .bind(actor)
    .bind(account)
    .bind(expected)
    .fetch_optional(&mut *db)
    .await?;
    if owner.is_none() {
        return Ok(Founded::Reload);
    }
    sqlx::query_scalar::<_, i32>("UPDATE characters SET gold=$1 WHERE id=$2 RETURNING id")
        .bind(remaining as i64)
        .bind(actor)
        .fetch_one(&mut *db)
        .await?;
    let mut states = load(db, vec![actor], false).await?;
    let (mut state, ..) = states.remove(&actor).ok_or(sqlx::Error::RowNotFound)?;
    state.status = status;
    Ok(Founded::Created(Box::new(state)))
}

pub(super) async fn load(db: &mut PgConnection, ids: Vec<i32>, extras: bool) -> Result<States, sqlx::Error> {
    let rows = sqlx::query_as::<_, (i32, i32, String, i16, String, String, i16, i16,i32,i32,i32,i32,Vec<i32>,String,i16,Option<chrono::DateTime<chrono::Utc>>)>(
        "SELECT p.id,coalesce(g.id,0),coalesce(g.name,''),coalesce(m.grade,0)::smallint,
         coalesce(s.charname,''),coalesce(c.charname,''),coalesce(r.grade,0)::smallint,coalesce(c.level,0)::smallint,coalesce(c.id,0),coalesce(c.character_type,0)::int,coalesce(c.region,0)::int,coalesce(r.rights,0),ARRAY[coalesce(r.contribution,0),w.points,w.kills,w.deaths],coalesce(r.title,''),coalesce(r.role,0)::smallint,c.last_logout
         FROM characters p LEFT JOIN local_guild_member m ON m.character_id=p.id
         LEFT JOIN local_guild_invite i ON i.character_id=p.id AND i.expires>now()
         LEFT JOIN characters s ON s.id=i.sender
         LEFT JOIN local_guild g ON g.id=coalesce(m.guild_id,i.guild_id)
         LEFT JOIN local_guild_member r ON r.guild_id=m.guild_id
         LEFT JOIN characters c ON c.id=r.character_id
         LEFT JOIN LATERAL (SELECT LEAST(coalesce(sum(f.points),0),2147483647)::int AS points,
           LEAST(coalesce(sum(f.kills),0),2147483647)::int AS kills,LEAST(coalesce(sum(f.deaths),0),2147483647)::int AS deaths
           FROM local_guild_war_member f WHERE f.character_id=r.character_id AND f.guild_id=r.guild_id) w ON true
         WHERE p.id=ANY($1) ORDER BY p.id,r.grade DESC,c.charname",
    )
    .bind(ids)
    .fetch_all(&mut *db)
    .await?;
    let mut states = States::new();
    for (id, g, name, grade, inviter, member, rank, level, character, model, region, rights, figures, title, role, last_logout) in rows {
        let (state, native, _) = states.entry(id).or_insert_with(|| {
            (
                GuildState {
                    guild: g as u32,
                    name,
                    grade: grade as u8,
                    inviter,
                    ..Default::default()
                },
                Vec::new(),
                Sheet::default(),
            )
        });
        if rank > 0 {
            let figure = |place: usize| if extras { figures[place] as u32 } else { 0 };
            if id == character {
                state.rights = rights as u8;
            }
            native.push(GuildRow {
                id: character as u32,
                name: member.clone(),
                rank: window_grade(rank),
                level: level as u8,
                model: model as u32,
                region: region as u16,
                permissions: rights as u32,
                contribution: figure(0),
                war_contribution: figure(1),
                war_kills: figure(2),
                war_deaths: figure(3),
                nickname: match title {
                    title if extras && !title.is_empty() => title,
                    _ if rank == 2 => "Officer".into(),
                    _ => String::new(),
                },
                siege: if extras { shown_role(rank, role) } else { 0 },
                last_seen: last_logout.map_or(0, packed_date),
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
    if extras {
        let mut guilds: Vec<_> = states.values().filter(|s| s.0.grade > 0).map(|s| s.0.guild as i32).collect();
        guilds.sort_unstable();
        guilds.dedup();
        let sheets = sheet::load(db, &guilds).await?;
        for (state, native, sheet) in states.values_mut().filter(|s| s.0.grade > 0) {
            if let Some(stored) = sheets.get(&(state.guild as i32)) {
                *sheet = stored.clone();
            }
            sheet.people = native
                .iter()
                .map(|row| {
                    let (name, title) = (row.name.clone(), row.nickname.clone());
                    (row.id, Person { name, contribution: row.contribution, title, role: row.siege })
                })
                .collect();
        }
    }
    Ok(states)
}

/// The grade in a guild row. The window has a text for Master, Vice Master and
/// Member only under these numbers (00EB9ACC, 00EB9B48, 00EB9BC2).
fn window_grade(grade: i16) -> u8 {
    match grade {
        3 => 0,
        2 => 5,
        _ => 10,
    }
}

/// The role that the client gets. It looks only at this one for the rights in a fortress
/// (00C81A90, 00B0E4D3, 00D1DB84), and its texts call the commander the guild master. The
/// database stores none for the master.
fn shown_role(grade: i16, role: i16) -> u8 {
    match grade {
        3 => silkroad_protocol::guild_war::role::COMMANDER,
        _ => role as u8,
    }
}

/// Roles and crests that were stored while their switch was on.
fn hide_disabled(states: &mut States, systems: &crate::config::SystemsConfig) {
    for (_, rows, sheet) in states.values_mut() {
        if !systems.guild_roles {
            rows.iter_mut().for_each(|row| row.siege = 0);
            sheet.people.values_mut().for_each(|person| person.role = 0);
        }
        if !systems.guild_crests {
            sheet.crest = 0;
            if let Some(alliance) = &mut sheet.alliance {
                alliance.emblem = 0;
            }
        }
    }
}

/// "Guild name must consist of 2~12 English letters." The window for a guild war takes no other
/// length either (00C3C274). Guilds with a longer name from before keep it.
const NAME_LENGTH: std::ops::RangeInclusive<usize> = 2..=12;

pub(crate) fn valid_name(name: &str) -> bool {
    NAME_LENGTH.contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_alphabetic())
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn announce(q: &mut Queue, directory: &mut Directory, player: Entity, client: &Client, mut state: GuildState, result: Creation) {
    directory.update(player, &state);
    if q.local.contains(&player) {
        client.send(state.clone());
    } else {
        client.send(GuildCreated { result });
    }
    state.status.clear();
    q.last.insert(player, state);
}

fn settle_foundings(
    q: &mut Queue,
    directory: &mut Directory,
    founders: &mut Query<Founder>,
    players: &Query<(&Client, &Player)>,
    wallets: &mut Wallets,
) {
    for i in (0..q.foundings.len()).rev() {
        let job = &mut q.foundings[i];
        let entity = job.player;
        if job.discarding {
            // The final save must still skip the fenced balance.
            if !wallets.entities.contains(entity) {
                q.foundings.swap_remove(i).write.release(&mut wallets.vitals);
            }
            continue;
        }
        let outcome = match job.write.result.try_recv() {
            Err(TryRecvError::Empty) => continue,
            Err(TryRecvError::Closed) => Founded::Reload,
            Ok(outcome) => outcome,
        };
        if matches!(outcome, Founded::Reload) && wallets.entities.contains(entity) {
            tracing::warn!("Wallet diverged or commit result was lost while founding a guild. Reload required.");
            job.discarding = true;
            wallets.disconnect.write(ClientDisconnectedEvent(entity));
            continue;
        }
        let job = q.foundings.swap_remove(i);
        if let (Ok((client, player)), Ok((_, pos, level, mut gold, mut inventory, _, model))) =
            (players.get(entity), founders.get_mut(entity))
        {
            if player.character.id == job.character {
                inventory.quest_pending = false;
                let mut state = q.last.get(&entity).cloned().unwrap_or_default();
                let mut fail = |error, status: &str| {
                    state.status = status.into();
                    (state.clone(), Creation::Failure { error })
                };
                let (state, result) = match outcome {
                    Founded::Created(created) => {
                        gold.spend(FEE);
                        let result = created_reply(&created, player, level, pos, model);
                        (*created, result)
                    },
                    Founded::Rejected(status) => match status.as_str() {
                        "Guild name taken" => fail(0x4c1a, "Guild name taken."),
                        "Already a member or invited" => fail(0x4c12, "Already a member or invited."),
                        _ => fail(0x4c19, "Invalid guild name."),
                    },
                    Founded::RolledBack | Founded::Reload => fail(0x4c1b, "Guild database unavailable."),
                };
                // B0F0 only fills the guild window. Without a roster, 30FF puts
                // the name above the founder. A job outfit hides it.
                let created = matches!(result, Creation::Success { .. });
                let plate = (created && !q.local.contains(&entity) && crate::game::jobs::side_of(&inventory).is_none())
                    .then(|| GuildPlate::new(model.unique_id, state.guild, state.name.clone(), String::new(), 0));
                announce(q, directory, entity, client, state, result);
                if let Some(plate) = plate {
                    client.send(plate);
                }
            }
        }
        job.write.release(&mut wallets.vitals);
    }
}

fn created_reply(state: &GuildState, player: &Player, level: &Leveled, pos: &Position, model: &GameEntity) -> Creation {
    Creation::Success {
        guild: state.guild,
        name: state.name.clone(),
        level: 1,
        points: 0,
        title_len: 0,
        notice_len: 0,
        emblem: 0,
        flags: 0,
        count: 1,
        id: player.character.id,
        master: player.character.name.clone(),
        rank: 0,
        character_level: level.current_level(),
        contribution: 0,
        permissions: ALL_RIGHTS as u32,
        war_contribution: 0,
        war_kills: 0,
        war_deaths: 0,
        nickname: String::new(),
        model: model.ref_id,
        siege: 0,
        region: pos.as_protocol().region,
        last_seen: 0,
        reserved: 0,
        status: 0,
        alliance_count: 0,
    }
}

// Only subscribers receive the local extension. Never trust a client-supplied actor.
pub(super) fn handle(
    mut q: ResMut<Queue>,
    mut native: Native,
    mut directory: ResMut<Directory>,
    mut creations: MessageReader<PlayerInputEvent<GuildCreate>>,
    mut founders: Query<Founder>,
    mut wallets: Wallets,
    npcs: Query<(&GameEntity, &Position, &NPC)>,
    mut input: MessageReader<PlayerInputEvent<GuildRequest>>,
    connected: Query<Entity, (With<Client>, With<Player>)>,
    players: Query<(&Client, &Player)>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
) {
    q.rosters.clear();
    directory.0.retain(|e, _| players.contains(*e));
    directory.1.retain(|e, _| players.contains(*e));
    q.local.retain(|e| players.contains(*e));
    q.last.retain(|entity, _| players.contains(*entity));
    q.sheets.retain(|entity, _| players.contains(*entity));
    // Character data clears the guild of the official client (009F7AF3). After
    // loading it needs the roster again.
    let Queue { local, last, sheets, .. } = &mut *q;
    last.retain(|entity, _| {
        let reads = |state| matches!(state, silkroad_game_base::SpawningState::Finished);
        let keep = local.contains(entity) || players.get(*entity).is_ok_and(|(_, p)| reads(p.character.state));
        if !keep {
            sheets.remove(entity);
        }
        keep
    });
    let extras = native.config.as_ref().is_some_and(|config| config.systems.guild_extras);
    if extras {
        q.announce_presence(&directory, &players, &founders, native.clock.elapsed());
    }
    settle_foundings(&mut q, &mut directory, &mut founders, &players, &mut wallets);
    for event in input.read() {
        if let Ok((client, p)) = players.get(event.player) {
            // Remember it even while loading. The refresh after loading answers it.
            q.local.insert(event.player);
            if p.character.state != silkroad_game_base::SpawningState::Finished {
                continue;
            }
            directory.1.remove(&event.player);
            let req = &event.input;
            if req.op == REFRESH && q.jobs.iter().any(|(e, r)| *e == event.player && r.op == REFRESH) {
                continue;
            }
            if matches!(req.op, CREATE | TRANSFER)
                || req.argument.len() > 32
                || req.op > DISBAND
                || q.jobs.len() >= 128
                || q.jobs.iter().any(|(e, _)| *e == event.player)
                || q.founding(event.player)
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
            && !q.founding(e)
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
    for guild in std::mem::take(&mut directory.3) {
        if extras {
            q.stale.insert(guild as i32);
            continue;
        }
        for (&e, _) in directory.0.iter().filter(|(_, own)| own.0 == guild) {
            if players.contains(e) && !q.jobs.iter().any(|(actor, _)| *actor == e) {
                let request = GuildRequest { op: REFRESH, guild: 0, argument: String::new() };
                q.jobs.push_back((e, request));
            }
        }
    }
    // The shared 3080 answer has no invitation ID. Only route it to the
    // owner of the open prompt. Party processing runs before this system.
    let mut requests = Vec::new();
    for ev in native.answers.read().filter(|ev| ev.owner == crate::game::prompts::Owner::Guild) {
        if let Some(Prompt { guild, .. }) = directory.1.remove(&ev.player) {
            let op = if matches!(ev.input, InvitationAnswer::Accept { answer: 1 }) {
                ACCEPT
            } else {
                invitation_refused(&q, ev.player, &players);
                DECLINE
            };
            requests.push((ev.player, op, None, String::new(), Some(guild)));
        }
    }
    // An unanswered prompt blocks every other one, so it counts as declined.
    let now = native.clock.elapsed();
    let expired: Vec<_> = directory
        .1
        .iter()
        .filter(|(e, prompt)| now >= prompt.expires_at && !q.jobs.iter().any(|(actor, _)| actor == *e))
        .map(|(e, prompt)| (*e, prompt.guild))
        .collect();
    for (e, guild) in expired {
        directory.1.remove(&e);
        invitation_refused(&q, e, &players);
        q.jobs.push_back((
            e,
            GuildRequest {
                op: DECLINE,
                guild,
                argument: String::new(),
            },
        ));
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
        let reject = |reason| {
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
                acknowledge(client, op, reason);
            }
        };
        let Some(guild) = expected.or_else(|| directory.0.get(&e).map(|v| v.0)) else {
            reject("Refresh your guild");
            continue;
        };
        let nearby = npc.is_none_or(|uid| {
            founders.get(e).is_ok_and(|(hp, pos, _, _, _, target, _)| {
                !hp.is_dead()
                    && target.and_then(|t| npcs.get(t.entity()).ok()).is_some_and(|(n, loc, manager)| {
                        n.unique_id == uid
                            && manager.option_mask & CREATE_MASK != 0
                            && loc.gap_to(pos) < MAX_TARGET_DISTANCE
                    })
            })
        });
        if !nearby {
            reject(guard::NOT_NEAR);
            continue;
        }
        if p.character.state != silkroad_game_base::SpawningState::Finished
            || (op != PERMISSIONS && argument.len() > 32)
            || q.jobs.len() >= 128
            || q.jobs.iter().any(|(actor, _)| *actor == e)
            || q.founding(e)
            || (q.local.contains(&e) && !matches!(op, TRANSFER | PERMISSIONS))
        {
            reject(guard::WAIT);
            continue;
        }
        q.jobs.push_back((e, GuildRequest { op, guild, argument }));
    }
    for event in creations.read() {
        let actor = event.player;
        let Ok((client, player)) = players.get(actor) else {
            continue;
        };
        let Ok((hp, pos, level, gold, mut inventory, selected, _)) = founders.get_mut(actor) else {
            continue;
        };
        let req = &event.input;
        let at_manager = selected
            .and_then(|t| npcs.get(t.entity()).ok())
            .is_some_and(|(npc, loc, manager)| {
                manager.option_mask & CREATE_MASK != 0
                    && npc.unique_id == req.npc
                    && loc.gap_to(pos) < MAX_TARGET_DISTANCE
            });
        let refusal = if !at_manager || player.character.state != silkroad_game_base::SpawningState::Finished {
            Some((0x4c60, "Speak to a nearby Guild Manager."))
        } else if hp.is_dead() {
            Some((0x4c07, "Resurrect before founding a guild."))
        } else if level.current_level() < MIN_LEVEL {
            Some((0x4c0a, "Level 20 required."))
        } else if inventory.busy() {
            Some((0x4c06, "Please wait and try again."))
        } else if gold.amount() < FEE {
            Some((0x4c0c, "You need 500,000 gold."))
        } else if !NAME_LENGTH.contains(&req.name.len()) {
            Some((0x4c18, "Use 2-12 characters."))
        } else if !valid_name(&req.name) {
            Some((0x4c19, "Invalid guild name."))
        } else if q.active.as_ref().is_some_and(|job| job.0 == actor)
            || q.jobs.iter().any(|job| job.0 == actor)
            || q.founding(actor)
            || !q.attempts.allow(player.user.id, now)
        {
            Some((0x4c06, "Please wait and try again."))
        } else {
            let (account, character) = (player.user.id, player.character.id);
            let work = found((**pool).clone(), account, character as i32, req.name.clone(), gold.amount());
            match wallets
                .progression
                .enqueue_wallet(&mut wallets.vitals, &tasks, account, character, work)
            {
                Some(write) => {
                    inventory.quest_pending = true;
                    q.foundings.push(Founding {
                        player: actor,
                        character,
                        write,
                        discarding: false,
                    });
                    None
                },
                None => Some((0x4c06, "Please wait and try again.")),
            }
        };
        if let Some((error, status)) = refusal {
            let mut state = q.last.get(&actor).cloned().unwrap_or_default();
            state.status = status.into();
            announce(&mut q, &mut directory, actor, client, state, Creation::Failure { error });
        }
    }
    if let Some((actor, mut rx)) = q.active.take() {
        match rx.try_recv() {
            Err(TryRecvError::Empty) => {
                q.active = Some((actor, rx));
                return;
            },
            Ok(Ok(mut states)) => {
                if let Some(config) = &native.config {
                    hide_disabled(&mut states, &config.systems);
                }
                let changed: std::collections::BTreeSet<u32> = states
                    .values()
                    .filter(|(state, ..)| state.grade > 0)
                    .filter(|(state, _, sheet)| {
                        q.elections.get(&state.guild).is_some_and(|vote| !vote.same_people(sheet.people.keys()))
                    })
                    .map(|(state, ..)| state.guild)
                    .collect();
                for guild in changed {
                    election::cancel(&mut q, guild, &players);
                }
                let queue = &mut *q;
                for (&entity, prev) in &mut queue.last {
                    let Ok((client, p)) = players.get(entity) else { continue };
                    if let Some((mut state, mut members, sheet)) = states.remove(&(p.character.id as i32)) {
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
                        if entity != actor
                            && queue.elections.get(&state.guild).is_some_and(|vote| vote.knows(entity))
                            && (state != *prev || sheet.needs_roster(queue.sheets.get(&entity)))
                        {
                            // A new roster would replace the vote on the screen.
                            // The guild is read again when the vote ends.
                            continue;
                        }
                        let known = queue.sheets.insert(entity, sheet.clone());
                        if entity != actor && state == *prev && !sheet.needs_roster(known.as_ref()) {
                            if let Some(known) = known.filter(|_| !queue.local.contains(&entity)) {
                                sheet.send_updates(&known, client);
                            }
                        } else if entity == actor || state != *prev || extras {
                            if queue.local.contains(&entity) {
                                client.send(state.clone());
                            } else if state.grade > 0 && members.iter().filter(|m| m.rank == 0).count() == 1 {
                                for m in &mut members {
                                    let online = players.iter().any(|(_, other)| other.character.id == m.id);
                                    if extras {
                                        // 00712190 keeps this last byte where 38F5 writes "logged off".
                                        m.status = u8::from(!online);
                                        // The database only follows at the next save.
                                        if let Some(place) = queue.whereabouts.get(m.id) {
                                            (m.level, m.region) = (place.level, place.region);
                                        }
                                    }
                                }
                                let vote = queue.elections.get_mut(&state.guild);
                                let votes = vote.map(|vote| vote.introduce(entity, now)).into_iter().collect();
                                sheet.send_roster(&state, members, votes, client);
                                queue.rosters.push(entity);
                            }
                        }
                        state.status.clear();
                        *prev = state;
                    }
                }
            },
            err => {
                tracing::error!(?err, "Guild request failed");
                if q.active_op == SYNC {
                    let guilds = std::mem::take(&mut q.syncing);
                    q.stale.extend(guilds);
                    q.retry_at = now + SYNC_RETRY;
                } else if extras && q.active_op != REFRESH {
                    // A lost acknowledgement can hide a change that was stored.
                    q.stale.extend(directory.0.get(&actor).map(|guild| guild.0 as i32));
                }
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
        directory.1.insert(
            e,
            Prompt {
                guild: state.guild,
                expires_at: now + PROMPT_TIMEOUT,
            },
        );
    }
    let online = || players.iter().map(|(_, p)| p.character.id as i32).collect();
    // Take turns, so that neither kind of work can hold up the other.
    if !q.stale.is_empty() && now >= q.retry_at && (q.active_op != SYNC || q.jobs.is_empty()) {
        let guilds: Vec<i32> = std::mem::take(&mut q.stale).into_iter().collect();
        q.syncing.clone_from(&guilds);
        q.active_op = SYNC;
        q.active = Some((Entity::PLACEHOLDER, tasks.create_task(reread((**pool).clone(), guilds, online()))));
        return;
    }
    if let Some((actor, mut req)) = q.jobs.pop_front() {
        if q.elections.contains_key(&req.guild) && !matches!(req.op, REFRESH | DECLINE) {
            // The candidates stay the same until the vote ends.
            if req.op == ACCEPT {
                req.op = DECLINE;
            } else {
                let Ok((client, _)) = players.get(actor) else { return };
                if q.local.contains(&actor) {
                    let mut state = q.last.get(&actor).cloned().unwrap_or_default();
                    state.status = guard::ELECTION.into();
                    client.send(state);
                } else {
                    acknowledge(client, req.op, guard::ELECTION);
                }
                return;
            }
        }
        let own = directory.0.get(&actor).map_or(req.guild, |guild| guild.0);
        if req.op == DISBAND && q.wages_war(own) {
            let Ok((client, _)) = players.get(actor) else { return };
            if q.local.contains(&actor) {
                let mut state = q.last.get(&actor).cloned().unwrap_or_default();
                state.status = guard::AT_WAR.into();
                client.send(state);
            } else {
                acknowledge(client, req.op, guard::AT_WAR);
            }
            return;
        }
        q.active_op = req.op;
        let Ok((_, p)) = players.get(actor) else { return };
        let id = p.character.id as i32;
        let online = online();
        q.active = Some((actor, tasks.create_task(apply((**pool).clone(), id, req, online, extras))));
    }
}

#[cfg(test)]
#[path = "guild_tests.rs"]
mod tests;
