//! Local admin workload. Only fixed scenarios, non-login test accounts and loopback endpoints.
#[path = "swarm/capture.rs"]
mod capture;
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
    Hunt,
    Population,
    Entrances,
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
// Count ordinary sessions, offline hunts and pending reservations toward this ceiling.
const POPULATION_LIMIT: usize = 1000 - 25;
// Western approach, Jupiter Temple, Baghdad, Kerim and the Sky Temple approach and exits.
const ENTRANCES: [u16; 8] = [207, 209, 239, 249, 348, 349, 350, 351];
const DESTINATIONS: [u32; 8] = [208, 220, 240, 246, 349, 348, 348, 353];
const SURVEY_START: usize = 2000;
const KERIM: usize = 3;

fn survey_index(i: usize) -> usize {
    let offset = i - SURVEY_START;
    if offset == ENTRANCES.len() { KERIM } else { offset }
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
        "mangyang" => Mode::Hunt,
        "population" => Mode::Population,
        "entrances" => Mode::Entrances,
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
    let max = if matches!(mode, Mode::Population | Mode::Hunt) { POPULATION_LIMIT } else { 64 };
    if !(1..=max).contains(&count)
        || !(10..=10800).contains(&duration)
        || !(1..=8).contains(&rate)
        || !(1000..=10000).contains(&interval)
        || count as u64 > (duration - 5) * rate
        || (mode == Mode::Entrances && !matches!(count, 8 | 9))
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
    sites: Vec<Spot>,
}
impl World {
    fn character(i: usize) -> String {
        format!("Swarm{i:03}")
    }
}
fn locations(media: std::path::PathBuf, mode: Mode) -> Result<(Spot, Option<Spot>, Vec<Spot>), Failure> {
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
    if mode == Mode::Hunt {
        let mob = characters.iter().find(|c| c.common.id == "MOB_CH_MANGNYANG").ok_or("missing Mangyang")?;
        peer::FIELD_MOB.set(mob.common.ref_id).map_err(|_| "duplicate target")?;
    }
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
    // Spread observers between town managers to limit fan-out.
    let mut sites: Vec<_> = positions
        .iter()
        .filter(|p| p.npc_id == 26790)
        .map(|p| Spot {
            reference: p.npc_id,
            region: p.region,
            x: p.x + 8.,
            y: p.y,
            z: p.z + 8.,
        })
        .collect();
    sites.sort_by_key(|p| p.region);
    sites.dedup_by_key(|p| p.region);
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
    if mode == Mode::Entrances {
        let mut survey = Vec::new();
        for id in ENTRANCES {
            let gate = gates.values().find(|g| g.active && g.ref_id == id).ok_or("missing entrance")?;
            let reference = u32::from(gate.npc_id.ok_or("missing reference")?.get());
            let site = if let Some(b) = buildings.find_id(reference) {
                Spot { reference, region: b.region.id(), x: b.x as f32 + 5., y: b.y as f32, z: b.z as f32 + 5. }
            } else {
                npc(&[reference])?
            };
            survey.push(site);
        }
        return Ok((survey[0], None, survey));
    }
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
            sites,
        ));
    }
    Ok((
        match mode {
            Mode::Crowd => npc(&[26790])?,
            Mode::Hunt => Spot {reference:0,region:25000,x:1121.,y:0.,z:120.},
            Mode::Capture => npc(&[3861, 3656])?,
            _ => npc(&[26790])?,
        },
        None,
        sites,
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
    let (desk, gate, sites) = locations(media, plan.mode)?;
    if sites.is_empty() {
        return Err("missing towns".into());
    }
    // Only the fixture roster is placed here. No server event state is edited.
    let mut tx = db.begin().await?;
    let mut users = Vec::new();
    let mut guilds = [0i32; 2];
    // Roster 0..63 is the crowd, 64..127 Arena, 464..527 equipped CTF (legacy 128..191 untouched). Guild masters are 192/193.
    let first = match plan.mode {
        Mode::Crowd => 0,
        Mode::Entrances => SURVEY_START,
        Mode::Hunt | Mode::Population => 1000,
        Mode::Capture => 464,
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
        let spot = if plan.mode == Mode::Entrances {
            sites[survey_index(i)]
        } else if plan.mode == Mode::Population {
            sites[i % sites.len()]
        } else if master {
            desk
        } else {
            gate.unwrap_or(desk)
        };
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
            if plan.mode == Mode::Entrances {
                sqlx::query("UPDATE characters SET level=140,max_level=140 WHERE id=$1")
                    .bind(cid).execute(&mut *tx).await?;
            }
            // Level 80 all-STR build, ninth-degree glaive. Only on creation of a
            // dedicated non-login CTF fixture. Never change existing equipment.
            // The ninth-degree rare chest requires 81, so use the level 77 chest.
            if plan.mode == Mode::Capture {
                sqlx::query("UPDATE characters SET strength=336,intelligence=99 WHERE id=$1")
                    .bind(cid)
                    .execute(&mut *tx)
                    .await?;
                sqlx::query("INSERT INTO character_items(character_id,item_obj_id,upgrade_level,slot,amount,durability) VALUES
                    ($1,4254,7,0,1,100),($1,418,7,1,1,100),($1,4326,7,2,1,100),
                    ($1,4434,7,3,1,100),($1,4398,7,4,1,100),($1,4470,7,5,1,100),
                    ($1,4146,9,6,1,100),($1,5802,7,9,1,100),($1,5838,7,10,1,100),
                    ($1,5766,7,11,1,100),($1,5766,7,12,1,100)").bind(cid).execute(&mut *tx).await?;
            } else {
                sqlx::query("INSERT INTO character_items(character_id,item_obj_id,upgrade_level,slot,amount) VALUES ($1,3632,0,6,1)").bind(cid).execute(&mut *tx).await?;
            }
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
            sites,
        },
        db,
    ))
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Order {
    #[default]
    Normal,
    Hold,
    Patrol,
    Leave,
    Logout,
    Focus(usize),
}

#[derive(Default)]
struct Stats {
    orders: std::collections::HashMap<usize, Order>,
    paused: bool,
    peak: usize,
    left: usize,
    sessions: u64,
    total_slots: Option<u64>,
    reservations: u64,
    latency: Vec<u64>,
    entrances: std::collections::BTreeSet<u16>,
    arrivals: std::collections::BTreeSet<u16>,
    refusals: std::collections::BTreeMap<u16, u16>,
    frames: u64,
    hold_for_capacity: bool,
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
    hunting: std::collections::HashMap<usize, (usize, usize, usize)>,
    deaths: std::collections::HashSet<u32>,
    capture: std::collections::HashMap<usize, [u64; 11]>,
}
type Shared = Arc<Mutex<Stats>>;
fn report(stats: &Shared, stage: &str) {
    let s = stats.lock().unwrap();
    let mut progress = [0u64; 11];
    for row in s.capture.values() {
        for (sum, n) in progress.iter_mut().zip(row) {
            *sum += n;
        }
    }
    let mut times = s.latency.clone();
    times.sort_unstable();
    let p95 = times
        .get((times.len() * 95).div_ceil(100).saturating_sub(1))
        .copied()
        .unwrap_or(0);
    println!(
        "{}",
        json!({"stage":stage,"peak":s.peak,"p95":p95,"paused":s.paused,"capacityHold":s.hold_for_capacity,
        "entrances":s.entrances,"arrivals":s.arrivals,"refusals":s.refusals,"left":s.left,"sessions":s.sessions,"reservations":s.reservations,"frames":s.frames,"online":s.online.len(),"joined":s.joined,"failed":s.failed,"actions":s.actions,
 "accepted":s.accepted,"rejected":s.rejected,"transfers":s.transfers,"moves":s.moves,
 "loginMs":s.login_ms/s.joined.max(1),"attempts":s.attempts,"captureProgress":progress,
 "field":s.hunting.values().filter(|v| v.0>0).count(),
 "hunters":s.hunting.values().filter(|v| v.1>0).count(),"kills":s.deaths.len(),
 "credits":s.hunting.values().map(|v| v.2).sum::<usize>()})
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
        let ms = start.elapsed().as_millis() as u64;
        state.login_ms += ms;
        state.latency.push(ms);
        state.online.insert(i, p.uid());
        state.peak = state.peak.max(state.online.len());
    }
    let mode = w.plan.mode;
    let mut resets = p.count(peer::RESET);
    let mut moves = 0;
    if !matches!(mode, Mode::Crowd | Mode::Population | Mode::Hunt | Mode::Entrances) {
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
    // The optional ninth observer turns the solo Kerim refusal into a party crossing.
    if mode == Mode::Entrances && w.plan.count > ENTRANCES.len() && survey_index(i) == KERIM {
        if i == SURVEY_START + KERIM {
            let partner = SURVEY_START + ENTRANCES.len();
            let uid = timeout(Duration::from_secs(15), async {
                loop {
                    if let Some(uid) = s.lock().unwrap().online.get(&partner).copied() {
                        break uid;
                    }
                    sleep(Duration::from_millis(100)).await;
                }
            }).await?;
            p.wait(10, "partner", |v| v.players.contains(&uid)).await?;
            let mut invite = uid.to_le_bytes().to_vec();
            invite.push(3);
            p.send(0x7060, &invite).await?;
        } else {
            p.answer(0x3080, 0, 15).await?;
            p.send(0x3080, &[1, 1]).await?;
        }
        p.answer(0x3065, 0, 10).await?;
    }
    let mut tried_gate = false;
    let mut step = i;
    let mut frames = 0u64;
    let site = if mode == Mode::Population {
        w.sites[i % w.sites.len()]
    } else {
        w.spot
    };
    let mut entered = false;
    let mut heartbeat = Instant::now();
    let mut route = capture::Route::default();
    let name = World::character(i);
    let mut progress = [0u64; 11];
    let mut quarry = None;
    let mut ticks = 0usize;
    loop {
        if p.closed() {
            return Err("connection ended".into());
        }
        if p.count(peer::RESET) > resets {
            p.finish_reset(resets).await?;
            resets += 1;
            route = capture::Route::default();
            entered = true;
            let mut state = s.lock().unwrap();
            state.online.insert(i, p.uid());
            state.transfers += 1;
        }
        if heartbeat.elapsed() >= Duration::from_secs(5) {
            p.send(0x2002, &[]).await?;
            heartbeat = Instant::now();
        }
        let order = {
            let total: u64 = p.view.lock().unwrap().seen.values().map(|v| u64::from(*v)).sum();
            let mut state = s.lock().unwrap();
            state.frames += total.saturating_sub(frames);
            frames = total;
            state.orders.get(&i).copied().unwrap_or_default()
        };
        if order == Order::Logout {
            // Give the agent time to save and close the connection normally.
            p.send(0x7005, &[1]).await?;
            for _ in 0..150 {
                if p.closed() {
                    break;
                }
                sleep(Duration::from_millis(100)).await;
            }
            s.lock().unwrap().left += 1;
            return Ok(());
        }
        if order == Order::Leave {
            s.lock().unwrap().left += 1;
            return Ok(());
        }
        if mode == Mode::Entrances {
            let offset = survey_index(i);
            let reference = w.sites[offset].reference;
            let gate = ENTRANCES[offset];
            let target = {
                let view = p.view.lock().unwrap();
                view.gates.get(&reference).or_else(|| view.npcs.get(&reference)).copied()
            };
            if entered {
                s.lock().unwrap().arrivals.insert(gate);
            } else if i == SURVEY_START + ENTRANCES.len() && !s.lock().unwrap().arrivals.contains(&gate) {
                // Kerim rejects followers until the party master has chosen the instance.
                sleep(Duration::from_millis(200)).await;
                continue;
            } else if let Some(uid) = target.filter(|_| !tried_gate && order != Order::Hold) {
                tried_gate = true;
                s.lock().unwrap().entrances.insert(gate);
                p.send(0x7045, &uid.to_le_bytes()).await?;
                let mut request = uid.to_le_bytes().to_vec();
                request.push(2);
                request.extend(DESTINATIONS[offset].to_le_bytes());
                p.send(0x705a, &request).await?;
                p.answer(0xb05a, 0, 10).await?;
                let answer = p.last(0xb05a);
                let mut state = s.lock().unwrap();
                match answer.as_slice() {
                    [1, ..] => state.accepted += 1,
                    [2, low, high, ..] => {
                        state.rejected += 1;
                        state.refusals.insert(gate, u16::from_le_bytes([*low, *high]));
                    }
                    _ => return Err("unrecognized gate response".into()),
                }
            }
            sleep(Duration::from_millis(500)).await;
            continue;
        }
        if order == Order::Hold || (mode == Mode::Population && order != Order::Patrol) {
            sleep(Duration::from_millis(500)).await;
            continue;
        }
        if mode == Mode::Hunt {
            // Walk down the center of the south gate before fanning out into the field.
            let lane = 260 + ((i * 37) % 1490) as i32;
            let depth = 150 + ((i * 97) % 850) as i32;
            let target = {
                let v = p.view.lock().unwrap();
                let c = &v.capture;
                let mut state = s.lock().unwrap();
                state.hunting.insert(i, (c.field.len(), c.strikes.len(), c.rewards.len()));
                state.deaths.extend(c.kills.iter().copied());
                if ticks < 23 {None} else {
                    quarry.filter(|id| ticks % 12 != 0 && c.field.contains_key(id)).or_else(|| {
                        c.field.iter().filter(|(_,(_,z))| *z < 1890)
                            .min_by_key(|(uid,(x,z))| ((i64::from(*x)-i64::from(lane)).pow(2)+(i64::from(*z)-i64::from(depth)).pow(2),**uid))
                            .map(|(&id,_)|id)
                    })
                }
            };
            if let Some(id) = target {
                if quarry != Some(id) || ticks % 6 == 0 {
                    p.send(0x7045, &id.to_le_bytes()).await?;
                    let mut req = vec![1,1,1];
                    req.extend(id.to_le_bytes());
                    p.send(0x7074, &req).await?;
                    s.lock().unwrap().actions += 1;
                }
            } else if matches!(ticks, 1 | 6 | 12 | 18) || ticks % 9 == 0 && ticks >= 27 {
                let (x,z) = match ticks { 1 => (1121,1820), 6 => (1121,1520), 12 => (1121,1150), _ => (lane,depth) };
                let mut req = vec![1];
                req.extend(24744u16.to_le_bytes());
                for n in [x as i16,0,z as i16] {req.extend(n.to_le_bytes());}
                p.send(0x7021,&req).await?;
                s.lock().unwrap().moves += 1;
            }
            quarry = target;
            ticks += 1;
        } else if mode == Mode::Capture {
            use capture::Action;
            let action = {
                let v = p.view.lock().unwrap();
                let c = &v.capture;
                progress[0] = c.clocks.into();
                progress[1] =
                    progress[1].max(c.objects.values().filter(|o| matches!(o.0, 24344..=24349)).count() as u64);
                progress[2] = u64::from(c.open);
                progress[3] = progress[3].max(u64::from(c.carrier.as_deref() == Some(&name)));
                progress[4] = progress[4].max(u64::from(c.planted.is_some()));
                progress[5] = u64::from(c.result == Some(17));
                progress[6] = u64::from(c.result == Some(22));
                progress[7] = c.rejected.into();
                progress[8] = c.attacks.into();
                progress[9] = c.keys_seen.into();
                progress[10] = c.channels.into();
                route.next(c, &name, entered && v.event_fighting)
            };
            s.lock().unwrap().capture.insert(i, progress);
            match action {
                Action::Walk(x, z) => p.send(0x7021, &capture::walk(x, z)).await?,
                Action::Guard(id) => {
                    p.send(0x7045, &id.to_le_bytes()).await?;
                    let mut req = vec![1, 1, 1];
                    req.extend(id.to_le_bytes());
                    p.send(0x7074, &req).await?;
                },
                Action::Select(id) => p.send(0x7045, &id.to_le_bytes()).await?,
                Action::Wait => {},
            }
            if action != Action::Wait {
                s.lock().unwrap().actions += 1;
            }
        } else if matches!(mode, Mode::Crowd | Mode::Population) {
            let angle = step as f32 * 1.7;
            let mut req = vec![1];
            let pt = site;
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
                            && !matches!(order,Order::Focus(t) if t!=**n)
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
// The console addresses one-based roster positions, never arbitrary character IDs.
fn steer(state: &mut Stats, w: &World, cmd: &serde_json::Value) {
    let action = cmd["order"].as_str().unwrap_or("");
    match action {
        "pause" | "resume" => {
            state.paused = action == "pause";
            return;
        },
        _ => {},
    }
    let index = |key: &str| {
        cmd[key]
            .as_u64()
            .and_then(|v| usize::try_from(v).ok())
            .and_then(|v| v.checked_sub(1))
    };
    let (Some(first), Some(last)) = (index("first"), index("last")) else {
        return;
    };
    let Some(ids) = w.active.get(first..=last) else { return };
    let order = match action {
        "hold" => Order::Hold,
        "patrol" if matches!(w.plan.mode, Mode::Population | Mode::Crowd) => Order::Patrol,
        "normal" => Order::Normal,
        "leave" => Order::Leave,
        "focus" => match index("target").and_then(|t| w.active.get(t)) {
            Some(t) => Order::Focus(*t),
            None => return,
        },
        _ => return,
    };
    for id in ids {
        if order == Order::Patrol && state.orders.values().filter(|&&o| o == Order::Patrol).count() >= 64 {
            break;
        }
        if state.online.contains_key(id) {
            state.orders.insert(*id, order);
        }
    }
}

async fn refresh_sessions(w: &World, stats: &Shared) -> Result<(), Failure> {
    let request = "GET /status HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n";
    let raw = timeout(Duration::from_secs(4), peer::http(w.rpc, request.into())).await??;
    let v: serde_json::Value = serde_json::from_str(&raw)?;
    if v["healthy"] != true || v["accepting"] != true {
        return Err("agent draining".into());
    }
    let mut state = stats.lock().unwrap();
    state.total_slots = v["total_slots"].as_u64();
    state.sessions = v["sessions"].as_u64().ok_or("missing sessions")?;
    state.reservations = v["reservations"].as_u64().ok_or("missing reservations")?;
    Ok(())
}

fn admission_budget(state: &mut Stats) -> Result<usize, Failure> {
    let used = state.sessions.saturating_add(state.reservations);
    let cap = state.total_slots.unwrap_or(1000).saturating_sub(25);
    if used > cap {
        let mut ids: Vec<_> = state.online.keys().copied().collect();
        ids.sort_unstable();
        for id in ids.into_iter().rev().take((used - cap) as usize) {
            state.orders.insert(id, Order::Leave);
        }
    }
    let pending = state.attempts.saturating_sub(state.joined + state.failed);
    let budget = cap.saturating_sub(used.saturating_add(pending));
    state.hold_for_capacity = budget == 0;
    if state.failed >= 5 {
        return Err("too many failures".into());
    }
    Ok(if state.paused {
        0
    } else {
        budget.min(12u64.saturating_sub(pending)) as usize
    })
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configured_slots_keep_twenty_five_free() {
        let mut s = Stats { total_slots: Some(100), sessions: 74, ..Stats::default() };
        assert_eq!(admission_budget(&mut s).unwrap(), 1);
        s.total_slots = Some(10);
        assert_eq!(admission_budget(&mut s).unwrap(), 0);
        s.total_slots = Some(10_000);
        s.sessions = 9970;
        assert_eq!(admission_budget(&mut s).unwrap(), 5);
    }

    #[test]
    fn account_for_reservations_in_flight_logins_and_pause() {
        let mut s = Stats {
            sessions: 970,
            reservations: 2,
            attempts: 2,
            ..Stats::default()
        };
        assert_eq!(admission_budget(&mut s).unwrap(), 1);
        s.paused = true;
        assert_eq!(admission_budget(&mut s).unwrap(), 0);
        s.paused = false;
        s.sessions += 1;
        assert_eq!(admission_budget(&mut s).unwrap(), 0);
        assert!(s.hold_for_capacity);
    }

    #[test]
    fn release_only_swarm_players_when_humans_join() {
        let mut s = Stats {
            sessions: 976,
            ..Stats::default()
        };
        s.online.insert(8, 501);
        s.online.insert(9, 502);
        assert_eq!(admission_budget(&mut s).unwrap(), 0);
        assert_eq!(s.orders.len(), 1);
        assert!(matches!(s.orders.get(&9), Some(Order::Leave)));
    }

    #[test]
    fn field_hunt_obeys_population_limits_and_deduplicates_deaths() {
        let args = |n: &str| ["mangyang", n, "300", "8", "1000"].map(String::from);
        assert_eq!(parse(&args("975")).unwrap().mode, Mode::Hunt);
        assert!(parse(&args("976")).is_err());
        let mut state = Stats { sessions: 975, total_slots: Some(1000), ..Stats::default() };
        assert_eq!(admission_budget(&mut state).unwrap(), 0);
        state.deaths.extend([31, 32]);
        state.deaths.extend([32, 33]);
        assert_eq!(state.deaths.len(), 3);
    }

    #[test]
    fn entrance_roster_is_exactly_eight_solo_or_nine_with_kerim_party() {
        let args = |n: &str| ["entrances", n, "45", "2", "1000"].map(String::from);
        for n in ["7", "10"] {
            assert!(parse(&args(n)).is_err());
        }
        for n in ["8", "9"] {
            assert!(parse(&args(n)).is_ok());
        }
        assert_eq!(ENTRANCES[survey_index(SURVEY_START + 8)], 249);
        assert_eq!(DESTINATIONS[KERIM], 246);
    }

    #[test]
    fn runner_itself_protects_the_reserve() {
        let args = |n: &str| ["population", n, "205", "8", "2000"].map(String::from);
        assert!(parse(&args("975")).is_ok());
        assert!(parse(&args("976")).is_err());
    }
}

async fn run(plan: Plan, mut commands: tokio::sync::mpsc::Receiver<serde_json::Value>) -> Result<(), Failure> {
    let stats = Shared::default();
    report(&stats, "preparing");
    let (world, mut db) = prepare(plan).await?;
    let world = Arc::new(world);
    let mut tasks = tokio::task::JoinSet::new();
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    let mut next = Instant::now();
    let mut index = 0;
    let end = next + Duration::from_secs(plan.duration);
    let mut budget = 0;
    report(&stats, "running");
    loop {
        tokio::select! {
            _ = tokio::time::sleep_until(end) => break,
            _ = tick.tick() => {
                timeout(Duration::from_secs(3), db.ping()).await??;
                refresh_sessions(&world,&stats).await?;
                budget=admission_budget(&mut stats.lock().unwrap())?;
                report(&stats, "running");
            },
            Some(cmd)=commands.recv()=>{
                let mut state=stats.lock().unwrap();
                steer(&mut state,&world,&cmd);
                if state.paused{budget=0}
            },
            _ = tokio::time::sleep_until(next), if index < world.active.len() && budget>0 => {
                budget-=1;
                let i = world.active[index];
                index += 1;
                next = Instant::now() + Duration::from_millis(plan.stagger);
                let (w, s) = (world.clone(), stats.clone());
                tasks.spawn(async move {
                    let result = play(w, i, s.clone()).await;
                    let mut state = s.lock().unwrap();
                    state.online.remove(&i);
                    state.orders.remove(&i);
                    if result.is_err() { state.failed += 1; }
                });
            },
            res = tasks.join_next(), if !tasks.is_empty() => {
                res.unwrap()?;
                if tasks.is_empty() && index == world.active.len() { break }
            }
        }
    }
    if matches!(plan.mode,Mode::Population | Mode::Hunt) {
        // Wind down at most forty per second. Closing stdin remains the emergency stop.
        stats.lock().unwrap().hold_for_capacity = false;
        stats.lock().unwrap().paused = false;
        let mut last_sample = Instant::now();
        for batch in world.active[..index].chunks(20) {
            if last_sample.elapsed() >= Duration::from_secs(1) {
                let _ = refresh_sessions(&world, &stats).await;
                last_sample = Instant::now();
            }
            {
                let mut state = stats.lock().unwrap();
                for id in batch {
                    state.orders.insert(*id, Order::Logout);
                }
            }
            report(&stats, "draining");
            sleep(Duration::from_millis(500)).await;
        }
        for _ in 0..16 {
            if stats.lock().unwrap().online.is_empty() {
                break;
            }
            let _ = refresh_sessions(&world, &stats).await;
            report(&stats, "draining");
            sleep(Duration::from_secs(1)).await;
        }
    }
    tasks.shutdown().await;
    stats.lock().unwrap().online.clear();
    let _ = refresh_sessions(&world, &stats).await;
    report(&stats, "finished");
    Ok(())
}
#[tokio::main(worker_threads = 3)]
async fn main() {
    // The console holds this pipe open. Losing the parent must stop all sessions.
    let (tx, rx) = tokio::sync::oneshot::channel();
    let (commands, input) = tokio::sync::mpsc::channel(32);
    std::thread::spawn(move || {
        use std::io::BufRead;
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if let Ok(cmd) = serde_json::from_str(&line) {
                if commands.blocking_send(cmd).is_err() {
                    break;
                }
            }
        }
        let _ = tx.send(());
    });
    let work = async {
        let plan = parse(&std::env::args().skip(1).collect::<Vec<_>>())?;
        run(plan, input).await
    };
    tokio::select! {
        _ = rx => (),
        result = work => if result.is_err() { std::process::exit(1) }
    }
}
