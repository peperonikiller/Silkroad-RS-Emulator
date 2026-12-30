//! Local admin workload. Only fixed scenarios, non-login test accounts and loopback endpoints.
#[allow(dead_code)]
#[path = "stress_probe/peer.rs"]
mod peer;
use peer::{Failure, Peer, Until};
use pk2_sync::sync::readonly::Pk2;
use serde_json::json;
use silkroad_data::npc_pos::NpcPosition;
use silkroad_data::teleport::{load_fortress_gates, load_teleport_buildings, load_teleport_links, load_teleport_map};
use silkroad_data::{characterdata::load_character_map, itemdata::load_item_map};
use silkroad_definitions::type_id::{ObjectItem, ObjectType};
use silkroad_protocol::spawn::{register_ref_id, register_teleport_gate_refs};
use sqlx::{postgres::PgConnectOptions, Connection, PgConnection};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::time::{sleep, timeout, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Crowd,
    Score,
    Flag,
    Capture,
    Apply,
    Siege,
}
impl Mode {
    fn fortress(self) -> bool {
        matches!(self, Self::Apply | Self::Siege)
    }
}
#[derive(Clone, Copy)]
struct Plan {
    mode: Mode,
    count: usize,
    duration: u64,
    stagger: u64,
    interval: u64,
}
fn parse(args: &[String]) -> Result<Plan, Failure> {
    let [scenario, n, seconds, rate, ms] = args else {
        return Err("arguments".into());
    };
    let mode = match scenario.as_str() {
        "crowd" => Mode::Crowd,
        "score" => Mode::Score,
        "flag" => Mode::Flag,
        "capture" => Mode::Capture,
        "apply" => Mode::Apply,
        "siege" => Mode::Siege,
        _ => return Err("scenario".into()),
    };
    let (count, duration, rate, interval) = (
        n.parse::<usize>()?,
        seconds.parse::<u64>()?,
        rate.parse::<u64>()?,
        ms.parse::<u64>()?,
    );
    if !(1..=64).contains(&count)
        || !(10..=10800).contains(&duration)
        || !(1..=4).contains(&rate)
        || !(1000..=10000).contains(&interval)
        || count as u64 > (duration - 5) * rate
        || (mode.fortress() && (count < 2 || count % 2 != 0))
    {
        return Err("limits".into());
    }
    Ok(Plan {
        mode,
        count,
        duration,
        stagger: 1000 / rate,
        interval,
    })
}
#[derive(Clone, Copy, Debug)]
struct Spot {
    reference: u32,
    region: u16,
    x: f32,
    y: f32,
    z: f32,
}
pub struct World {
    agent: u16,
    rpc: u16,
    rpc_token: String,
    users: Vec<(i32, String)>,
    logging: bool,
    spot: Spot,
    plan: Plan,
    active: Vec<usize>,
}
impl World {
    fn character(i: usize) -> String {
        format!("Swarm{i:03}")
    }
}
fn locations(media: std::path::PathBuf, mode: Mode) -> Result<(Spot, Option<Spot>), Failure> {
    let pk2 = Pk2::open_readonly(media, "169841")?;
    let items = load_item_map(&pk2)?;
    silkroad_protocol::runtime::initialize_stone_ids(
        items.iter().map(|item| (item.common.ref_id, item.common.type_id)),
    );
    silkroad_protocol::runtime::initialize_equipment_ids(
        items
            .iter()
            .filter(|item| {
                matches!(
                    ObjectType::from_type_id(&item.common.type_id),
                    Some(ObjectType::Item(ObjectItem::Equippable(_) | ObjectItem::Pet(_)))
                )
            })
            .map(|item| item.common.ref_id)
            .collect::<std::collections::HashSet<_>>(),
    );
    let characters = load_character_map(&pk2)?;
    silkroad_protocol::world::register_trader_refs(characters.iter().map(|c| (c.common.ref_id, c.common.id.as_str())));
    register_ref_id(
        items
            .iter()
            .map(|item| &item.common)
            .chain(characters.iter().map(|character| &character.common))
            .filter_map(|entry| ObjectType::from_type_id(&entry.type_id).map(|kind| (entry.ref_id, kind)))
            .collect(),
    );
    let gates = load_teleport_map(&pk2)?;
    let buildings = load_teleport_buildings(&pk2)?;
    let fortresses = load_fortress_gates(&pk2)?;
    register_teleport_gate_refs(
        gates
            .values()
            .filter_map(|gate| {
                let ref_id = u32::from(gate.npc_id?.get());
                let building = buildings.find_id(ref_id)?;
                (gate.active
                    && building.common.service
                    && matches!(building.common.type_id, silkroad_definitions::TypeId(4, 1, 1, 0 | 1)))
                .then(|| (ref_id, fortresses.contains(&gate.code)))
            })
            .collect(),
    );
    let positions = NpcPosition::from(&pk2)?;
    let npc = |refs: &[u32]| {
        positions
            .iter()
            .filter(|p| refs.contains(&p.npc_id))
            .min_by_key(|p| p.region.abs_diff(25000))
            .map(|p| Spot {
                reference: p.npc_id,
                region: p.region,
                x: p.x + 8.,
                y: p.y,
                z: p.z + 8.,
            })
            .ok_or("missing desk")
    };
    if mode.fortress() {
        let desk = npc(&[44021])?;
        let gate = gates.values().find(|g| g.active && g.ref_id == 142).ok_or("gate")?;
        let b = buildings
            .find_id(u32::from(gate.npc_id.ok_or("gate npc")?.get()))
            .ok_or("building")?;
        if !load_teleport_links(&pk2)?
            .iter()
            .any(|l| l.active && l.source_id == 142 && l.target_id == 144)
        {
            return Err("gate link".into());
        }
        return Ok((
            desk,
            Some(Spot {
                reference: b.common.ref_id,
                region: b.region.id(),
                x: b.x as f32 + 5.,
                y: b.y as f32,
                z: b.z as f32 + 5.,
            }),
        ));
    }
    Ok((
        match mode {
            Mode::Crowd => npc(&[26790])?,
            Mode::Capture => npc(&[3861, 3656])?,
            _ => npc(&[26790])?,
        },
        None,
    ))
}
const MARK: &str = "!disabled-swarm-fixture-v1";
async fn prepare(plan: Plan) -> Result<(World, PgConnection), Failure> {
    let cfg = config::Config::builder()
        .add_source(config::File::with_name("configs/agent_server"))
        .build()?;
    for field in ["database.host", "listen-address", "rpc-listen-address"] {
        if cfg.get_string(field)? != "127.0.0.1" {
            return Err("only local".into());
        }
    }
    let agent = u16::try_from(cfg.get_int("listen-port")?)?;
    let rpc = u16::try_from(cfg.get_int("rpc-port")?)?;
    let media = std::path::PathBuf::from(cfg.get_string("game.data-location")?).join("Media.pk2");
    let opts = PgConnectOptions::new()
        .host("127.0.0.1")
        .port(u16::try_from(cfg.get_int("database.port").unwrap_or(5432))?)
        .username(&cfg.get_string("database.user")?)
        .password(&cfg.get_string("database.password")?)
        .database(&cfg.get_string("database.database")?);
    let mut db = PgConnection::connect_with(&opts).await?;
    if !sqlx::query_scalar::<_, bool>("SELECT pg_try_advisory_lock(8237156580)")
        .fetch_one(&mut db)
        .await?
    {
        return Err("busy".into());
    }
    let rpc_token =
        sqlx::query_scalar::<_, String>("SELECT token FROM servers WHERE identifier=1 AND port=$1 AND rpc_port=$2")
            .bind(i32::from(agent))
            .bind(i32::from(rpc))
            .fetch_one(&mut db)
            .await?;
    let (desk, gate) = locations(media, plan.mode)?;
    // Only the fixture roster is placed here. No server event state is edited.
    let mut tx = db.begin().await?;
    let mut users = Vec::new();
    let mut guilds = [0i32; 2];
    // Roster 0..63 is the crowd, 64..127 Arena, 128..191 CTF. Guild masters are 192/193.
    let first = match plan.mode {
        Mode::Crowd => 0,
        Mode::Capture => 128,
        Mode::Apply | Mode::Siege => 192,
        _ => 64,
    };
    let mut active = vec![];
    let roster = if gate.is_some() {
        plan.count.max(12) + 2
    } else {
        plan.count
    };
    for i in first..first + roster {
        let master = gate.is_some() && i < 194;
        let spot = if master { desk } else { gate.unwrap_or(desk) };
        let username = format!("rrswarm{i:03}");
        let name = World::character(i);
        let existing =
            sqlx::query_as::<_, (i32, String)>("SELECT id,password FROM users WHERE lower(username)=$1 FOR UPDATE")
                .bind(&username)
                .fetch_optional(&mut *tx)
                .await?;
        let (id, cid) = if let Some((id, ref mark)) = existing {
            if mark != MARK {
                return Err("unmanaged account".into());
            }
            let cid = sqlx::query_scalar::<_, i32>(
                "SELECT id FROM characters WHERE user_id=$1 AND charname=$2 AND server_id=1 AND deletion_end IS NULL",
            )
            .bind(id)
            .bind(&name)
            .fetch_one(&mut *tx)
            .await?;
            (id, cid)
        } else {
            let id = sqlx::query_scalar::<_, i32>("INSERT INTO users(username,password) VALUES ($1,$2) RETURNING id")
                .bind(&username)
                .bind(MARK)
                .fetch_one(&mut *tx)
                .await?;
            let cid=sqlx::query_scalar::<_,i32>("INSERT INTO characters(user_id,server_id,charname,race,character_type,scale,level,max_level,current_hp,current_mp,sp,gold,x,y,z,region,last_logout)
 VALUES ($1,1,$2,'chinese'::race,1907,68,80,80,300,200,0,$3,$4,$5,$6,$7,now()) RETURNING id")
 .bind(id).bind(&name).bind(if master{2500000i64}else{0}).bind(spot.x).bind(spot.y).bind(spot.z).bind(i32::from(spot.region)).fetch_one(&mut *tx).await?;
            sqlx::query("INSERT INTO character_items(character_id,item_obj_id,upgrade_level,slot,amount) VALUES ($1,3632,0,6,1)").bind(cid).execute(&mut *tx).await?;
            (id, cid)
        };
        if gate.is_some() {
            let side = i % 2;
            let guild = ["SwarmEast", "SwarmWest"][side];
            if master {
                guilds[side] = if existing.is_none() {
                    sqlx::query_scalar("INSERT INTO local_guild(server_id,name,level) VALUES (1,$1,3) RETURNING id")
                        .bind(guild)
                        .fetch_one(&mut *tx)
                        .await?
                } else {
                    sqlx::query_scalar("SELECT g.id FROM local_guild g JOIN local_guild_member m ON m.guild_id=g.id WHERE m.character_id=$1 AND m.grade=3 AND g.name=$2 AND g.server_id=1").bind(cid).bind(guild).fetch_one(&mut *tx).await?
                };
            }
            if existing.is_none() {
                sqlx::query("INSERT INTO local_guild_member(character_id,guild_id,grade,rights) VALUES($1,$2,$3,CASE WHEN $3::smallint=3 THEN 31 ELSE 0 END)")
                    .bind(cid)
                    .bind(guilds[side])
                    .bind(if master { 3i16 } else { 1 })
                    .execute(&mut *tx)
                    .await?;
            } else {
                sqlx::query("SELECT 1 FROM local_guild_member WHERE character_id=$1 AND guild_id=$2")
                    .bind(cid)
                    .bind(guilds[side])
                    .fetch_one(&mut *tx)
                    .await?;
            }
        }
        users.resize(i + 1, (0, String::new()));
        users[i] = (id, username);
        if (plan.mode == Mode::Apply) == master && active.len() < plan.count {
            // A previous stop may have left this non-login fixture inside an instance.
            // Reset only its starting location and health under the exclusive runner lock.
            if existing.is_some() {
                sqlx::query("UPDATE characters SET region=$1,x=$2,y=$3,z=$4,current_hp=300,current_mp=200 WHERE id=$5 AND user_id=$6")
                    .bind(i32::from(spot.region)).bind(spot.x).bind(spot.y).bind(spot.z).bind(cid).bind(id)
                    .execute(&mut *tx).await?;
            }
            active.push(i);
        }
    }
    tx.commit().await?;
    Ok((
        World {
            agent,
            rpc,
            rpc_token,
            users,
            logging: false,
            spot: if plan.mode == Mode::Siege { gate.unwrap() } else { desk },
            plan,
            active,
        },
        db,
    ))
}

#[derive(Default)]
struct Stats {
    online: std::collections::HashMap<usize, u32>,
    teams: std::collections::HashMap<usize, u8>,
    joined: u64,
    failed: u64,
    actions: u64,
    accepted: u64,
    rejected: u64,
    transfers: u64,
    moves: u64,
    login_ms: u64,
    attempts: u64,
}
type Shared = Arc<Mutex<Stats>>;
fn report(stats: &Shared, stage: &str) {
    let s = stats.lock().unwrap();
    println!(
        "{}",
        json!({"stage":stage,"online":s.online.len(),"joined":s.joined,"failed":s.failed,"actions":s.actions,
 "accepted":s.accepted,"rejected":s.rejected,"transfers":s.transfers,"moves":s.moves,
 "loginMs":s.login_ms/s.joined.max(1),"attempts":s.attempts})
    );
}
async fn register(p: &mut Peer, w: &World) -> Result<bool, Failure> {
    let mode = w.plan.mode;
    let ack = match mode {
        Mode::Capture => 0x34b1,
        Mode::Apply => 0xb05e,
        Mode::Siege => peer::RESET,
        _ => 0x34d2,
    };
    let before = p.count(ack);
    if mode.fortress() {
        let reference = w.spot.reference;
        p.wait(5, "interaction", |v| {
            v.npcs.contains_key(&reference) || v.gates.contains_key(&reference)
        })
        .await?;
        let id = {
            let v = p.view.lock().unwrap();
            *v.npcs
                .get(&reference)
                .or_else(|| v.gates.get(&reference))
                .ok_or("no desk")?
        };
        p.send(0x7045, &id.to_le_bytes()).await?;
        let mut req = id.to_le_bytes().to_vec();
        if mode == Mode::Apply {
            req.extend([7, 6, 0, 0, 0, 0]);
            p.send(0x705e, &req).await?;
        } else {
            req.extend([2, 144, 0, 0, 0]);
            p.send(0x705a, &req).await?;
        }
    } else if mode == Mode::Capture {
        p.send(0x74b2, &[]).await?;
    } else {
        p.send(0x74d3, &[1, 0, if mode == Mode::Flag { 2 } else { 1 }]).await?;
    }
    p.answer(ack, before, 8).await?;
    // A transfer alone is not proof of an arena win or damage.
    Ok(match mode {
        Mode::Apply => p.last(ack).starts_with(&[7, 1]),
        Mode::Siege => true,
        Mode::Capture => p.last(ack).starts_with(&[255, 0]),
        _ => p.last(ack).starts_with(&[255, 0, 1]),
    })
}
async fn play(w: Arc<World>, i: usize, s: Shared) -> Result<(), Failure> {
    let start = Instant::now();
    s.lock().unwrap().attempts += 1;
    let mut p = Peer::sign_in(&w, i, false, Until::Playing).await?;
    {
        let mut state = s.lock().unwrap();
        state.joined += 1;
        state.login_ms += start.elapsed().as_millis() as u64;
        state.online.insert(i, p.uid());
    }
    let mode = w.plan.mode;
    let mut resets = p.count(peer::RESET);
    let mut moves = 0;
    if mode != Mode::Crowd {
        sleep(Duration::from_millis(700)).await;
        if register(&mut p, &w).await? {
            s.lock().unwrap().accepted += 1
        } else {
            s.lock().unwrap().rejected += 1;
            return Ok(());
        }
        if mode == Mode::Apply {
            return Ok(());
        }
    }
    let mut step = i;
    let mut entered = false;
    let mut heartbeat = Instant::now();
    loop {
        if p.closed() {
            return Err("connection ended".into());
        }
        if p.count(peer::RESET) > resets {
            p.finish_reset(resets).await?;
            resets += 1;
            entered = true;
            let mut state = s.lock().unwrap();
            state.online.insert(i, p.uid());
            state.transfers += 1;
        }
        if heartbeat.elapsed() >= Duration::from_secs(5) {
            p.send(0x2002, &[]).await?;
            heartbeat = Instant::now();
        }
        if mode == Mode::Crowd {
            let angle = step as f32 * 1.7;
            let mut req = vec![1];
            let pt = w.spot;
            req.extend(pt.region.to_le_bytes());
            for coord in [pt.x + angle.cos() * 32., pt.y, pt.z + angle.sin() * 32.] {
                req.extend((coord as i16).to_le_bytes())
            }
            p.send(0x7021, &req).await?;
            let count = p.count(0xb021);
            let mut state = s.lock().unwrap();
            state.moves += u64::from(count.saturating_sub(moves));
            moves = count;
            state.actions += 1;
        } else if entered && (mode == Mode::Siege || p.view.lock().unwrap().event_fighting) {
            // Only choose visible members of this run. The agent enforces team, range and phase.
            let target = {
                let view = p.view.lock().unwrap();
                let mut state = s.lock().unwrap();
                if let Some(team) = view.arena_team {
                    state.teams.insert(i, team);
                }
                let mut ids: Vec<_> = state
                    .online
                    .iter()
                    .filter(|(n, id)| {
                        **n != i
                            && view.players.contains(*id)
                            && match mode {
                                Mode::Siege => **n % 2 != i % 2,
                                Mode::Score | Mode::Flag => {
                                    view.arena_team.zip(state.teams.get(*n)).is_some_and(|(a, b)| a != *b)
                                },
                                _ => true,
                            }
                    })
                    .map(|(_, id)| *id)
                    .collect();
                ids.sort_unstable();
                ids.get(step % ids.len().max(1)).copied()
            };
            if let Some(id) = target {
                let mut req = vec![1, 1, 1];
                req.extend(id.to_le_bytes());
                p.send(0x7045, &id.to_le_bytes()).await?;
                p.send(0x7074, &req).await?;
                s.lock().unwrap().actions += 1;
            }
        }
        step += 1;
        sleep(Duration::from_millis(w.plan.interval)).await;
    }
}
async fn run(plan: Plan) -> Result<(), Failure> {
    let stats = Shared::default();
    report(&stats, "preparing");
    let (world, mut db) = prepare(plan).await?;
    let world = Arc::new(world);
    let mut tasks = tokio::task::JoinSet::new();
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    let mut next = Instant::now();
    let mut index = 0;
    let end = next + Duration::from_secs(plan.duration);
    report(&stats, "running");
    loop {
        tokio::select! {
            _ = tokio::time::sleep_until(end) => break,
            _ = tick.tick() => {
                timeout(Duration::from_secs(3), db.ping()).await??;
                report(&stats, "running");
            },
            _ = tokio::time::sleep_until(next), if index < world.active.len() => {
                let i = world.active[index];
                index += 1;
                next = Instant::now() + Duration::from_millis(plan.stagger);
                let (w, s) = (world.clone(), stats.clone());
                tasks.spawn(async move {
                    let result = play(w, i, s.clone()).await;
                    let mut state = s.lock().unwrap();
                    state.online.remove(&i);
                    if result.is_err() { state.failed += 1; }
                });
            },
            res = tasks.join_next(), if !tasks.is_empty() => {
                res.unwrap()?;
                if tasks.is_empty() && index == world.active.len() { break }
            }
        }
    }
    tasks.shutdown().await;
    stats.lock().unwrap().online.clear();
    report(&stats, "finished");
    Ok(())
}
#[tokio::main(worker_threads = 3)]
async fn main() {
    // The console holds this pipe open. Losing the parent must stop all sessions.
    let (tx, rx) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let _ = std::io::stdin().read_line(&mut String::new());
        let _ = tx.send(());
    });
    let work = async {
        let plan = parse(&std::env::args().skip(1).collect::<Vec<_>>())?;
        run(plan).await
    };
    tokio::select! {
        _ = rx => (),
        result = work => if result.is_err() { std::process::exit(1) }
    }
}
