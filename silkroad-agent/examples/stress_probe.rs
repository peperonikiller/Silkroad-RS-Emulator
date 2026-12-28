//! Stress test for a disposable local agent and gateway: a crowd of players,
//! lost connections at bad moments, and hostile input. Start it with
//! `tools/recovery/Test-Stress1696.ps1`, see docs/stress-test.md.
//!
//! Exit codes: 0 all checks passed, 1 a check failed, 3 the agent or gateway died.
use pk2_sync::sync::readonly::Pk2;
use rand::rngs::StdRng;
use rand::seq::{IndexedRandom, SliceRandom};
use rand::{RngExt, SeedableRng};
use silkroad_data::npc_pos::NpcPosition;
use silkroad_data::teleport::{load_fortress_gates, load_teleport_buildings, load_teleport_links, load_teleport_map};
use silkroad_data::{characterdata::load_character_map, itemdata::load_item_map};
use silkroad_definitions::type_id::{ObjectItem, ObjectType};
use silkroad_protocol::spawn::{register_ref_id, register_teleport_gate_refs};
use skrillax_stream::packet::SerdeContext;
use skrillax_stream::registry::PacketRegistry;
use sqlx::PgPool;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::time::{sleep, Instant};

#[path = "stress_probe/fuzz.rs"]
mod fuzz;
#[path = "stress_probe/layout.rs"]
mod layout;
#[path = "stress_probe/peer.rs"]
mod peer;
#[path = "stress_probe/social.rs"]
mod social;
#[path = "../src/net/registry.rs"]
mod registry;

use peer::{Failure, Peer, Until};

/// Ports of a real local server. This test must never reach one.
const LIVE_PORTS: [u16; 5] = [15779, 15780, 15337, 1337, 55432];
/// The one item that every character starts with once, told apart by its variance.
const MARKED: i32 = 10775;
const TOWN: u16 = 25000;

#[derive(Clone, Copy)]
struct Spot(u16, f32, f32, f32);

pub struct World {
    pub agent: u16,
    pub gateway: u16,
    pub rpc: u16,
    pub rpc_token: String,
    /// Account ID and name by player.
    pub users: Vec<(i32, String)>,
    pool: PgPool,
    registry: PacketRegistry,
    references: Vec<u32>,
    /// Items of the game with their type fields and largest stack.
    items: Vec<(u32, [u8; 4], u16)>,
    keeper: (u32, Spot),
    /// The guild manager in Jangan.
    manager: (u32, Spot),
    gate: (u32, Spot),
    field: Spot,
    /// The peers keep every packet.
    pub logging: bool,
    /// Answers that were read with the layout of the client.
    checked: Mutex<BTreeMap<u16, u32>>,
    stop: AtomicBool,
    packets: AtomicU64,
    /// The fare from Jangan to Donwhang, and what the players paid in all.
    fare: u64,
    fares: AtomicU64,
    /// Swords that fell and that nobody was seen to pick up.
    grounded: AtomicI64,
    fell: AtomicI64,
    problems: Mutex<BTreeMap<String, u32>>,
}

impl World {
    pub fn character(player: usize) -> String {
        format!("Stress{player:03}")
    }

    /// The same problem of many players is one line with a count.
    fn problem(&self, text: impl Into<String>) {
        *self.problems.lock().unwrap().entry(text.into()).or_default() += 1;
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    async fn status(&self) -> Result<serde_json::Value, Failure> {
        let request = "GET /status HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n".into();
        Ok(serde_json::from_str(&peer::http(self.rpc, request).await?)?)
    }

    /// Puts an offline player somewhere. The last save of the session before may
    /// still be on its way, so this waits until the new place stays.
    async fn place(&self, player: usize, spot: Spot, health: i32) -> Result<(), Failure> {
        // Hostile input can rename or delete the character.
        let user = self.users[player].0;
        for _ in 0..40 {
            // Answers once the session before is closed.
            peer::reserve(self, player).await?;
            sleep(Duration::from_millis(50)).await;
            sqlx::query("UPDATE characters SET region=$1,x=$2,y=$3,z=$4,current_hp=$5,charname=$6,deletion_end=NULL WHERE user_id=$7")
                .bind(spot.0 as i16)
                .bind(spot.1)
                .bind(spot.2)
                .bind(spot.3)
                .bind(health)
                .bind(Self::character(player))
                .bind(user)
                .execute(&self.pool)
                .await?;
            sleep(Duration::from_millis(150)).await;
            let kept: bool = sqlx::query_scalar("SELECT region=$1 AND x=$2 AND current_hp=$3 FROM characters WHERE user_id=$4")
                .bind(spot.0 as i16)
                .bind(spot.1)
                .bind(health)
                .bind(user)
                .fetch_one(&self.pool)
                .await?;
            if kept {
                return Ok(());
            }
        }
        Err("the saves of a closed session never ended".into())
    }

    /// Every session is gone within the limit, or some are stuck.
    async fn empty(&self, after: &str) -> bool {
        let end = Instant::now() + Duration::from_secs(40);
        let mut last = String::new();
        while Instant::now() < end {
            match self.status().await {
                Ok(status) if status["sessions"].as_u64().is_some_and(|sessions| sessions <= 1) => {
                    // Saves are queued when a session closes.
                    sleep(Duration::from_millis(1500)).await;
                    return true;
                },
                Ok(status) => last = status["sessions"].to_string(),
                Err(error) => last = error.to_string(),
            }
            sleep(Duration::from_millis(200)).await;
        }
        self.problem(format!("STUCK sessions after {after}: {last}"));
        false
    }

    async fn ledger(&self) -> Result<Ledger, Failure> {
        let gold: i64 = sqlx::query_scalar(
            "SELECT (SELECT sum(gold) FROM characters)::bigint + (SELECT coalesce(sum(gold),0) FROM account_chest)::bigint",
        )
        .fetch_one(&self.pool)
        .await?;
        let lowest: i64 = sqlx::query_scalar("SELECT min(gold) FROM characters").fetch_one(&self.pool).await?;
        let rows: Vec<(i64, i64)> = sqlx::query_as(
            "SELECT variance, count(*) FROM (SELECT variance,item_obj_id FROM character_items UNION ALL
             SELECT variance,item_obj_id FROM account_chest_items) i WHERE item_obj_id=$1 AND variance IS NOT NULL GROUP BY variance",
        )
        .bind(MARKED)
        .fetch_all(&self.pool)
        .await?;
        let stacks: i64 = sqlx::query_scalar(
            "SELECT coalesce(sum(amount),0)::bigint FROM (SELECT amount,item_obj_id FROM character_items UNION ALL
             SELECT amount,item_obj_id FROM account_chest_items) i WHERE item_obj_id=62",
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(Ledger { gold, lowest, marked: rows.into_iter().collect(), arrows: stacks })
    }

    /// Nothing in `phase` creates or destroys gold, swords or arrows.
    /// Counts what this player dropped and picked up.
    fn fallen(&self, peer: &Peer) {
        let view = peer.view.lock().unwrap();
        self.grounded.fetch_add(view.grounded, Ordering::Relaxed);
        self.fell.fetch_add(view.fell, Ordering::Relaxed);
    }

    async fn conserved(&self, phase: &str, before: &Ledger, exact: bool) -> Result<(), Failure> {
        let mut after = self.ledger().await?;
        after.gold += self.fares.swap(0, Ordering::Relaxed) as i64;
        println!("LEDGER {phase}: gold {} -> {}, swords {} -> {}, arrows {} -> {}",
            before.gold, after.gold, before.marked.len(), after.marked.len(), before.arrows, after.arrows);
        for (variance, count) in &after.marked {
            if *count > 1 {
                self.problem(format!("DUPLICATE sword {variance} exists {count} times after {phase}"));
            }
        }
        if after.lowest < 0 {
            self.problem(format!("negative gold after {phase}"));
        }
        // A sword can stay on the ground when neither player got it.
        let missing = before.marked.len() as i64 - after.marked.len() as i64;
        let grounded = self.grounded.swap(0, Ordering::Relaxed);
        if exact {
            println!("GROUND {missing} swords are gone, {} items fell, {grounded} of them without a known pickup", self.fell.swap(0, Ordering::Relaxed));
        }
        if exact && missing > grounded {
            self.problem(format!("LOST {missing} swords after {phase}, but only {grounded} stayed on the ground"));
        }
        if exact && missing > 0 {
            for variance in before.marked.keys().filter(|variance| !after.marked.contains_key(variance)) {
                let rows: Vec<String> = sqlx::query_scalar(
                    "SELECT concat_ws(' ', to_char(at, 'HH24:MI:SS.MS'), op, place, variance, owner, slot, '->', new_variance, new_owner, new_slot, query)
                     FROM stress_audit WHERE variance=$1 OR new_variance=$1 ORDER BY id DESC LIMIT 3",
                )
                .bind(variance)
                .fetch_all(&self.pool)
                .await?;
                println!("GONE sword {variance}: {}", rows.join(" | ").replace('\n', " "));
            }
        }
        if exact && (after.gold, after.arrows) != (before.gold, before.arrows) {
            self.problem(format!("NOT CONSERVED after {phase}: {before:?} became {after:?}"));
        }
        Ok(())
    }
}

#[derive(Debug, PartialEq)]
struct Ledger {
    gold: i64,
    lowest: i64,
    marked: BTreeMap<i64, i64>,
    arrows: i64,
}

fn setting<T: std::str::FromStr>(name: &str, default: T) -> T {
    std::env::var(name).ok().and_then(|value| value.parse().ok()).unwrap_or(default)
}

#[tokio::main]
async fn main() -> Result<(), Failure> {
    let players: usize = setting("SR_STRESS_PLAYERS", 20).max(4);
    let seconds: u64 = setting("SR_STRESS_SECONDS", 60);
    let seed: u64 = setting("SR_STRESS_SEED", 1696);
    let phases: String = setting("SR_STRESS_PHASES", "crowd,lines,hostile,gateway".to_owned());
    let mut world = prepare(players + 1).await?;
    world.logging = phases == "social";
    let world = Arc::new(world);
    println!("SEED {seed}, {players} players, {seconds} s, phases {phases}");

    let health = tokio::spawn(watch(world.clone()));
    let canary = tokio::spawn(bystander(world.clone(), players));
    // Each phase gets its own share of the time and its own random numbers.
    let share = Duration::from_secs((seconds / phases.split(',').count() as u64).max(5));
    for phase in phases.split(',') {
        let started = Instant::now();
        let before = world.packets.load(Ordering::Relaxed);
        match phase {
            "crowd" => crowd(&world, players, seed, share).await?,
            "lines" => lines(&world, players, seed, share).await?,
            "hostile" => hostile(&world, players, seed, share).await?,
            "gateway" => gateway(&world, seed, share).await?,
            "floods" => floods(&world, seed).await?,
            "delays" => delays(&world, seed).await?,
            "replay" => replay(&world).await?,
            "social" => social::run(&world, players).await?,
            other => return Err(format!("unknown phase {other}").into()),
        }
        println!("PHASE {phase}: {:.0} s, {} packets", started.elapsed().as_secs_f32(),
            world.packets.load(Ordering::Relaxed) - before);
        if world.stopped() {
            break;
        }
    }
    let died = world.stop.swap(true, Ordering::Relaxed);
    health.await?;
    canary.await?;
    let problems = world.problems.lock().unwrap();
    for (problem, times) in problems.iter() {
        println!("PROBLEM x{times} {problem}");
    }
    println!("{} packets sent", world.packets.load(Ordering::Relaxed));
    if died {
        println!("FAIL the server died");
        std::process::exit(3);
    }
    if !problems.is_empty() {
        println!("FAIL {} problems", problems.len());
        std::process::exit(1);
    }
    println!("PASS stress test");
    Ok(())
}

async fn prepare(players: usize) -> Result<World, Failure> {
    let port = |name: &str| -> Result<u16, Failure> {
        let port = std::env::var(name).map_err(|_| format!("{name} is not set"))?.parse()?;
        if LIVE_PORTS.contains(&port) {
            return Err(format!("{port} belongs to a real local server").into());
        }
        Ok(port)
    };
    let (agent, gateway, rpc) = (port("SR_STRESS_AGENT")?, port("SR_STRESS_GATEWAY")?, port("SR_STRESS_RPC")?);
    let database = port("SR_STRESS_DATABASE")?;
    let pool = PgPool::connect(&format!("postgres://recovery_admin@127.0.0.1:{database}/postgres")).await?;

    let pk2 = Pk2::open_readonly(std::env::var("SR_JOIN_MEDIA")?, "169841")?;
    let items = load_item_map(&pk2)?;
    silkroad_protocol::runtime::initialize_stone_ids(items.iter().map(|item| (item.common.ref_id, item.common.type_id)));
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
                (gate.active && building.common.service && building.common.type_id == silkroad_definitions::TypeId(4, 1, 1, 0))
                    .then(|| (ref_id, fortresses.contains(&gate.code)))
            })
            .collect(),
    );
    let positions = NpcPosition::from(&pk2)?;
    let keeper = positions
        .iter()
        .find(|at| {
            at.region.abs_diff(TOWN) <= 1
                && characters.find_id(at.npc_id).is_some_and(|npc| npc.common.id.contains("WAREHOUSE"))
        })
        .ok_or("no storage keeper in Jangan")?;
    let manager = positions
        .iter()
        .find(|at| at.npc_id == silkroad_protocol::local_guild::MANAGER)
        .ok_or("no guild manager in Jangan")?;
    let jangan = gates.values().find(|gate| gate.ref_id == 1).ok_or("no Jangan gate")?;
    let gate = buildings.find_id(u32::from(jangan.npc_id.ok_or("no gate building")?.get())).ok_or("no gate building")?;
    println!("Storage keeper {} in {}, gate {} in {}", keeper.npc_id, keeper.region, gate.common.ref_id, gate.region.id());

    let fare = load_teleport_links(&pk2)?
        .iter()
        .find(|link| link.source_id == 1 && link.target_id == 2)
        .ok_or("no way from Jangan to Donwhang")?
        .cost;

    let mut references: Vec<u32> = items.iter().map(|item| item.common.ref_id).collect();
    references.extend(characters.iter().map(|character| character.common.ref_id));
    references.sort_unstable();

    seed_players(&pool, players).await?;
    // Tells where a marked sword went. Only this disposable database has it.
    sqlx::raw_sql(
        "CREATE TABLE stress_audit (id bigserial, at timestamptz DEFAULT clock_timestamp(), op text, place text,
            variance bigint, owner int, slot int, new_variance bigint, new_owner int, new_slot int, query text);
         CREATE FUNCTION stress_audit() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER AS $$
         DECLARE o jsonb := to_jsonb(OLD); n jsonb := to_jsonb(NEW);
         BEGIN
            IF (o->>'item_obj_id')::int IN (62, 10775) OR (n->>'item_obj_id')::int IN (62, 10775) THEN
                INSERT INTO stress_audit(op, place, variance, owner, slot, new_variance, new_owner, new_slot, query)
                VALUES (TG_OP, TG_TABLE_NAME, (o->>'variance')::bigint, coalesce(o->>'character_id', o->>'user_id')::int, (o->>'slot')::int,
                    (n->>'variance')::bigint, coalesce(n->>'character_id', n->>'user_id')::int, (n->>'slot')::int, left(current_query(), 60));
            END IF;
            RETURN NULL;
         END $$;
         CREATE TRIGGER stress_audit AFTER INSERT OR UPDATE OR DELETE ON character_items FOR EACH ROW EXECUTE FUNCTION stress_audit();
         CREATE TRIGGER stress_audit AFTER INSERT OR UPDATE OR DELETE ON account_chest_items FOR EACH ROW EXECUTE FUNCTION stress_audit();",
    )
    .execute(&pool)
    .await?;
    let users = sqlx::query_as("SELECT id, username FROM users WHERE username LIKE 'stress\\_%' ORDER BY username")
        .fetch_all(&pool)
        .await?;
    let rpc_token = sqlx::query_scalar("SELECT token FROM servers WHERE identifier=1").fetch_one(&pool).await?;
    Ok(World {
        agent,
        gateway,
        rpc,
        rpc_token,
        users,
        pool,
        registry: registry::agent_packet_registry(),
        references,
        items: items
            .iter()
            .filter(|item| item.common.service && ObjectType::from_type_id(&item.common.type_id).is_some_and(|kind| matches!(kind, ObjectType::Item(_))))
            .map(|item| {
                let kind = item.common.type_id;
                // The packed item word: 3 << 4, the second field << 10, then the other two.
                (item.common.ref_id, [0x30, kind.1 << 2, kind.2, kind.3], item.max_stack_size)
            })
            .collect(),
        keeper: (keeper.npc_id, Spot(keeper.region, keeper.x + 5.0, keeper.y, keeper.z + 5.0)),
        manager: (manager.npc_id, Spot(manager.region, manager.x + 5.0, manager.y, manager.z + 5.0)),
        gate: (gate.common.ref_id, Spot(gate.region.id(), gate.x as f32 + 5.0, gate.y as f32, gate.z as f32 + 5.0)),
        field: Spot(25254, 805.0, 16.0, 333.0),
        logging: false,
        checked: Mutex::default(),
        stop: AtomicBool::new(false),
        packets: AtomicU64::new(0),
        fare,
        fares: AtomicU64::new(0),
        grounded: AtomicI64::new(0),
        fell: AtomicI64::new(0),
        problems: Mutex::default(),
    })
}

async fn seed_players(pool: &PgPool, players: usize) -> Result<(), Failure> {
    let last = players as i32 - 1;
    for statement in [
        "INSERT INTO users (username,password) SELECT 'stress_'||lpad(n::text,3,'0'),'unused' FROM generate_series(0,$1) n
         WHERE NOT EXISTS (SELECT 1 FROM users WHERE username='stress_'||lpad(n::text,3,'0'))",
        "INSERT INTO characters (user_id,server_id,charname,race,character_type,scale,level,max_level,current_hp,current_mp,sp,gold,x,y,z,region,last_logout)
         SELECT u.id,1,'Stress'||right(username,3),'chinese'::race,1907,68,10,10,300,200,5000,1000000,805,16,333,25254,now()
         FROM users u WHERE username LIKE 'stress\\_%' AND right(username,3)::int <= $1 AND NOT EXISTS (SELECT 1 FROM characters c WHERE c.user_id=u.id)",
        "INSERT INTO character_items (character_id,item_obj_id,upgrade_level,slot,amount,variance)
         SELECT c.id,i.item,0,i.slot,i.amount,CASE WHEN i.item=10775 THEN 1+right(charname,3)::int END
         FROM characters c CROSS JOIN (VALUES (3632,6,1),(4,17,50),(61,18,50),(10775,19,1),(62,20,200),(4,21,20)) i(item,slot,amount)
         WHERE charname LIKE 'Stress%' AND right(charname,3)::int <= $1 AND NOT EXISTS (SELECT 1 FROM character_items x WHERE x.character_id=c.id)",
    ] {
        sqlx::query(statement).bind(last).execute(pool).await?;
    }
    Ok(())
}

/// Asks for `/status` and for one cheap answer from the game loop all the time.
/// Sets `stop` once the agent is gone.
async fn watch(world: Arc<World>) {
    let mut slowest = Duration::ZERO;
    let mut failures = 0;
    let mut checks = 0u32;
    while !world.stopped() {
        let asked = Instant::now();
        match world.status().await {
            Ok(status) => {
                failures = 0;
                if status["healthy"] != true {
                    world.problem("UNHEALTHY status");
                }
            },
            Err(error) if no_free_port(&*error) => {},
            Err(error) => {
                failures += 1;
                if failures == 3 {
                    println!("The agent no longer answers: {error}");
                    world.stop.store(true, Ordering::Relaxed);
                }
            },
        }
        checks += 1;
        slowest = slowest.max(asked.elapsed());
        sleep(Duration::from_millis(250)).await;
    }
    println!("STATUS {checks} checks, slowest {slowest:?}");
}

/// Measures how long the game loop takes to answer one player.
async fn measure(world: &World, peer: &mut Peer, times: &mut Vec<Duration>) -> Result<(), Failure> {
    let before = peer.count(0xB06C);
    let asked = Instant::now();
    peer.send(0x706C, &[0]).await?;
    peer.answer(0xB06C, before, 10).await.inspect_err(|_| {
        if !peer.closed() {
            world.problem("HANG the game loop did not answer within 10 s");
        }
    })?;
    times.push(asked.elapsed());
    Ok(())
}

/// Stands alone far from everything and measures the game loop all the time.
async fn bystander(world: Arc<World>, player: usize) {
    let mut times = Vec::new();
    while !world.stopped() {
        let mut stay = async || -> Result<(), Failure> {
            world.place(player, Spot(25255, 588.0, 0.0, 300.0), 300).await?;
            let mut peer = Peer::sign_in(&world, player, false, Until::Playing).await?;
            while !world.stopped() {
                measure(&world, &mut peer, &mut times).await?;
                if times.last().is_some_and(|time| *time > Duration::from_millis(500)) {
                    println!("SLOW answer after {:?} at {}", times.last(), chrono::Utc::now().format("%H:%M:%S%.3f"));
                }
                // The checks after a phase wait until nobody else plays.
                sleep(Duration::from_millis(100)).await;
            }
            Ok(())
        };
        if let Err(error) = stay().await {
            if !world.stopped() {
                world.problem(format!("bystander: {error}"));
                sleep(Duration::from_secs(1)).await;
            }
        }
    }
    report("of a bystander", &mut times);
}

fn report(what: &str, times: &mut [Duration]) {
    times.sort_unstable();
    if let Some(last) = times.last() {
        println!("LATENCY {what}: median {:?}, 99% {:?}, slowest {last:?}, {} samples",
            times[times.len() / 2], times[times.len() * 99 / 100], times.len());
    }
}

async fn crowd(world: &Arc<World>, players: usize, seed: u64, share: Duration) -> Result<(), Failure> {
    let before = world.ledger().await?;
    let end = Instant::now() + share;
    let times = Arc::new(Mutex::new(Vec::new()));
    let mut tasks = Vec::new();
    for player in 0..players {
        let (world, times) = (world.clone(), times.clone());
        tasks.push(tokio::spawn(async move {
            let mut rng = StdRng::seed_from_u64(seed ^ (player as u64) << 32);
            let mut samples = Vec::new();
            while Instant::now() < end && !world.stopped() {
                if let Err(error) = play(&world, player, &mut rng, end, &mut samples).await {
                    if !world.stopped() {
                        world.problem(format!("crowd: {error}"));
                    }
                    sleep(Duration::from_millis(500)).await;
                }
            }
            times.lock().unwrap().extend(samples);
        }));
    }
    for task in tasks {
        task.await?;
    }
    report("in the crowd", &mut times.lock().unwrap());
    if !world.stopped() && world.empty("the crowd").await {
        world.conserved("crowd", &before, false).await?;
    }
    Ok(())
}

fn some<T: Copy>(set: &std::collections::HashSet<T>, rng: &mut StdRng) -> Option<T> {
    (!set.is_empty()).then(|| *set.iter().nth(rng.random_range(0..set.len())).unwrap())
}

async fn play(world: &World, player: usize, rng: &mut StdRng, end: Instant, samples: &mut Vec<Duration>) -> Result<(), Failure> {
    // A third stands in town, the rest between the monsters.
    let spot = if player % 3 == 0 { world.keeper.1 } else { world.field };
    world.place(player, spot, 300).await?;
    let mut peer = Peer::sign_in(world, player, rng.random(), Until::Playing).await?;
    let mut resets = peer.count(peer::RESET);
    let stay = Instant::now() + Duration::from_secs(rng.random_range(8..40));
    while Instant::now() < end.min(stay) && !world.stopped() {
        if peer.closed() {
            return Err("the agent closed the connection of a normal player".into());
        }
        if peer.count(peer::RESET) > resets {
            resets += 1;
            peer.send(peer::RESET_READY, &[]).await?;
            sleep(Duration::from_millis(100)).await;
            peer.send(peer::FINISH_LOADING, &[]).await?;
        }
        let (other, monster, item) = {
            let view = peer.view.lock().unwrap();
            (some(&view.players, rng), some(&view.monsters, rng), some(&view.items, rng))
        };
        let step = |rng: &mut StdRng, from: f32| ((from + rng.random_range(-60.0..60.0f32)) as i16).to_le_bytes();
        match rng.random_range(0..20) {
            0..=4 => {
                let mut body = vec![1];
                body.extend(spot.0.to_le_bytes());
                body.extend(step(rng, spot.1));
                body.extend((spot.2 as i16).to_le_bytes());
                body.extend(step(rng, spot.3));
                peer.send(0x7021, &body).await?;
            },
            5 => {
                let mut body = vec![1, rng.random(), 0, 0];
                body.extend([5, 0]);
                body.extend(b"hello");
                peer.send(0x7025, &body).await?;
            },
            6..=9 => {
                if let Some(target) = monster {
                    peer.send(0x7045, &target.to_le_bytes()).await?;
                    peer.send(0x7074, &[&[1, 1, 1][..], &target.to_le_bytes()].concat()).await?;
                }
            },
            10 => peer.bag(0, &[rng.random_range(17..30), rng.random_range(17..30), rng.random_range(0..4), 0]).await?,
            11 => peer.send(0x704C, &[17, 0x30, 0x0c, 1, 1]).await?,
            12 => {
                if let Some(target) = other {
                    peer.send(0x7045, &target.to_le_bytes()).await?;
                    peer.send(0x7060, &[&target.to_le_bytes()[..], &[4]].concat()).await?;
                }
            },
            13 => {
                if let Some(target) = other {
                    peer.send(0x7045, &target.to_le_bytes()).await?;
                    peer.send(0x7081, &target.to_le_bytes()).await?;
                }
            },
            14 => peer.send(0x3080, &[1, rng.random_range(0..2)]).await?,
            15 => {
                if let Some(target) = item {
                    peer.bag(6, &target.to_le_bytes()).await?;
                }
            },
            16 => {
                let slot = rng.random_range(17..22);
                peer.bag(4, &[slot]).await?;
                peer.bag(0x0D, &rng.random_range(0..2000u64).to_le_bytes()).await?;
                peer.send(0x7082, &[]).await?;
                peer.send(0x7083, &[]).await?;
            },
            17 => {
                let request = [0x7061, 0x7084, 0x7074][rng.random_range(0..3)];
                peer.send(request, if request == 0x7074 { &[2] } else { &[] }).await?;
            },
            18 => peer.send(0x3053, &[0x82]).await?,
            _ => measure(world, &mut peer, samples).await?,
        }
        sleep(Duration::from_millis(rng.random_range(40..260))).await;
    }
    world.packets.fetch_add(peer.total, Ordering::Relaxed);
    Ok(())
}

#[derive(Clone, Copy, Debug)]
enum Moment {
    SignIn(Until),
    Trade,
    Storage,
    Return,
    Death,
    Gate,
    Twice,
    Ground,
}

const MOMENTS: [Moment; 13] = [
    Moment::SignIn(Until::Handshake),
    Moment::SignIn(Until::Identity),
    Moment::SignIn(Until::Auth),
    Moment::SignIn(Until::Joining),
    Moment::SignIn(Until::Loading),
    Moment::SignIn(Until::Playing),
    Moment::Trade,
    Moment::Storage,
    Moment::Return,
    Moment::Death,
    Moment::Gate,
    Moment::Twice,
    Moment::Ground,
];

/// Pairs of players lose their connection at a bad moment and return at once.
async fn lines(world: &Arc<World>, players: usize, seed: u64, share: Duration) -> Result<(), Failure> {
    let before = world.ledger().await?;
    let end = Instant::now() + share;
    let reached = Arc::new(Mutex::new(BTreeMap::<String, u32>::new()));
    let mut tasks = Vec::new();
    for pair in 0..players / 2 {
        let (world, reached) = (world.clone(), reached.clone());
        tasks.push(tokio::spawn(async move {
            let mut rng = StdRng::seed_from_u64(seed ^ 0x11E5 ^ (pair as u64) << 32);
            let mut round = pair;
            while Instant::now() < end && !world.stopped() {
                let moment = MOMENTS[round % MOMENTS.len()];
                round += 1;
                match lose(&world, pair * 2, pair * 2 + 1, moment, &mut rng).await {
                    Ok(()) => *reached.lock().unwrap().entry(format!("{moment:?}")).or_default() += 1,
                    Err(error) if !world.stopped() => world.problem(format!("{moment:?}: {error}")),
                    Err(_) => {},
                }
            }
        }));
    }
    for task in tasks {
        task.await?;
    }
    println!("LINES lost and restored: {:?}", reached.lock().unwrap());
    if !world.stopped() && world.empty("lost connections").await {
        world.conserved("lost connections", &before, true).await?;
    }
    Ok(())
}

async fn lose(world: &World, a: usize, b: usize, moment: Moment, rng: &mut StdRng) -> Result<(), Failure> {
    let reset = rng.random();
    let pause = Duration::from_millis(rng.random_range(0..30));
    match moment {
        Moment::SignIn(until) => {
            drop(Peer::sign_in(world, a, reset, until).await?);
        },
        Moment::Trade => trade(world, a, b, reset, rng).await?,
        Moment::Storage => {
            world.place(a, world.keeper.1, 300).await?;
            let mut peer = Peer::sign_in(world, a, reset, Until::Playing).await?;
            let keeper = world.keeper.0;
            peer.wait(10, "the storage keeper", |view| view.npcs.contains_key(&keeper)).await?;
            let npc = peer.view.lock().unwrap().npcs[&keeper].to_le_bytes();
            peer.send(0x7045, &npc).await?;
            peer.send(0x703C, &[&npc[..], &[0]].concat()).await?;
            peer.answer(0xB03C, 0, 10).await?;
            for _ in 0..rng.random_range(1..8) {
                let gold = rng.random_range(1..5000u64).to_le_bytes();
                let (bag, chest) = (rng.random_range(19..23), rng.random_range(0..4));
                match rng.random_range(0..5) {
                    0 => peer.bag(0x0C, &gold).await?,
                    1 => peer.bag(0x0B, &gold).await?,
                    2 => peer.bag(2, &[&[bag, chest][..], &npc].concat()).await?,
                    3 => peer.bag(3, &[&[chest, bag][..], &npc].concat()).await?,
                    _ => peer.bag(1, &[&[chest, rng.random_range(0..4), 1, 0][..], &npc].concat()).await?,
                }
                if rng.random() {
                    sleep(pause).await;
                }
            }
        },
        Moment::Return => {
            world.place(a, world.field, 300).await?;
            let mut peer = Peer::sign_in(world, a, reset, Until::Playing).await?;
            peer.send(0x704C, &[18, 0x30, 0x0c, 3, 1]).await?;
            peer.answer(0xB04C, 0, 10).await?;
            sleep(pause * 20).await;
        },
        Moment::Death => {
            world.place(a, world.field, 0).await?;
            let mut peer = Peer::sign_in(world, a, reset, Until::Playing).await?;
            // The client asks after it has seen the death.
            peer.answer(0x30BF, 0, 10).await?;
            peer.send(0x3053, &[0x81]).await?;
            match rng.random_range(0..3) {
                0 => sleep(pause).await,
                1 => peer.answer(peer::RESET, 0, 15).await?,
                _ => peer.finish_reset(0).await?,
            }
        },
        Moment::Gate => {
            world.place(a, world.gate.1, 300).await?;
            let mut peer = Peer::sign_in(world, a, reset, Until::Playing).await?;
            let gate = world.gate.0;
            peer.wait(10, "the gate", |view| view.gates.contains_key(&gate)).await?;
            let gate = peer.view.lock().unwrap().gates[&gate].to_le_bytes();
            peer.send(0x7045, &gate).await?;
            peer.send(0x705A, &[&gate[..], &[2, 2, 0, 0, 0]].concat()).await?;
            peer.answer(0xB05A, 0, 10).await?;
            if peer.last(0xB05A).first() != Some(&1) {
                return Err(format!("refused {:?}", peer.last(0xB05A)).into());
            }
            match rng.random_range(0..3) {
                0 => sleep(pause).await,
                1 => peer.answer(peer::RESET, 0, 15).await?,
                // The fare is due when the client is ready for the new place.
                _ => {
                    peer.finish_reset(0).await?;
                    world.fares.fetch_add(world.fare, Ordering::Relaxed);
                },
            }
        },
        Moment::Twice => {
            let first = peer::reserve(world, a).await?;
            let second = peer::reserve(world, a).await?;
            let (one, two) = tokio::join!(
                Peer::redeem(world, a, first, reset, Until::Playing),
                Peer::redeem(world, a, second, reset, Until::Playing)
            );
            if one.is_ok() {
                return Err("a replaced reservation still signed in".into());
            }
            two?;
            // Two complete sign-ins of one account at once. One of them has to win.
            let (one, two) = tokio::join!(
                Peer::sign_in(world, a, reset, Until::Playing),
                Peer::sign_in(world, a, reset, Until::Playing)
            );
            if let (Err(one), Err(two)) = (&one, &two) {
                return Err(format!("neither of two sign-ins won: {one}; {two}").into());
            }
        },
        Moment::Ground => {
            for player in [a, b] {
                world.place(player, world.keeper.1, 300).await?;
            }
            let (one, two) = tokio::join!(
                Peer::sign_in(world, a, reset, Until::Playing),
                Peer::sign_in(world, b, !reset, Until::Playing)
            );
            let (mut one, mut two) = (one?, two?);
            // After a trade the arrows can lie in this cell. They would stay on the ground.
            let sword: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM character_items i JOIN characters c ON c.id=i.character_id WHERE c.user_id=$1 AND i.slot=19 AND i.item_obj_id=$2)",
            )
            .bind(world.users[a].0)
            .bind(MARKED)
            .fetch_one(&world.pool)
            .await?;
            if !sword {
                return Ok(());
            }
            let known = one.view.lock().unwrap().items.clone();
            let refused = one.count(0xB034);
            one.bag(7, &[19]).await?;
            let landed = one.wait(3, "the sword on the ground", |view| view.items.difference(&known).next().is_some()).await;
            if landed.is_err() {
                // Cell 19 can be empty after an earlier trade. The answer still has to come.
                one.answer(0xB034, refused, 5).await?;
                world.fallen(&one);
                return Ok(());
            }
            let dropped: Vec<u32> = one.view.lock().unwrap().items.difference(&known).copied().collect();
            // Both reach for it in the same moment, and one of them vanishes.
            for item in dropped {
                let item = item.to_le_bytes();
                let _ = tokio::join!(one.bag(6, &item), two.bag(6, &item));
            }
            sleep(pause * 10).await;
            // What landed first may be the sword of another pair.
            one.answer(0xB034, refused, 5).await?;
            world.fallen(&one);
            drop(one);
            sleep(Duration::from_millis(1500)).await;
            world.fallen(&two);
        },
    }
    // Back at once. The new session has to work completely.
    let mut back = Peer::sign_in(world, a, false, Until::Playing).await.map_err(|error| format!("return: {error}"))?;
    // Chat is the one request that also works for the dead.
    back.send(0x7025, &[1, 7, 0, 0, 2, 0, b'h', b'i']).await?;
    back.answer(0xB025, 0, 10).await.map_err(|error| format!("after the return: {error}"))?;
    world.packets.fetch_add(back.total, Ordering::Relaxed);
    Ok(())
}

async fn trade(world: &World, a: usize, b: usize, reset: bool, rng: &mut StdRng) -> Result<(), Failure> {
    // Away from the others, so that no other prompt interferes.
    let spot = Spot(world.keeper.1 .0, world.keeper.1 .1 + (a % 10) as f32 * 4.0, world.keeper.1 .2, world.keeper.1 .3);
    for player in [a, b] {
        world.place(player, spot, 300).await?;
    }
    let (one, two) = tokio::join!(
        Peer::sign_in(world, a, reset, Until::Playing),
        Peer::sign_in(world, b, reset, Until::Playing)
    );
    let (mut one, mut two) = (one?, two?);
    let (first, second) = (one.uid(), two.uid());
    one.wait(10, "the trade partner", |view| view.players.contains(&second)).await?;
    two.wait(10, "the trade partner", |view| view.players.contains(&first)).await?;
    let cut = rng.random_range(0..8);
    one.send(0x7045, &second.to_le_bytes()).await?;
    one.answer(0xB045, 0, 10).await?;
    let asked = two.count(0x3080);
    one.send(0x7081, &second.to_le_bytes()).await?;
    two.answer(0x3080, asked, 10).await?;
    if cut == 0 {
        return Ok(());
    }
    two.send(0x3080, &[1, 1]).await?;
    // The one who asked learns it from the answer, the other one from 3085.
    one.answer(0xB081, 0, 10).await?;
    two.answer(0x3085, 0, 10).await?;
    if cut == 1 {
        return Ok(());
    }
    let offered = [one.count(0xB034), two.count(0xB034)];
    for (peer, gold) in [(&mut one, 700u64), (&mut two, 300)] {
        // The sword may lie in another cell or in the storage. A refusal is fine.
        peer.bag(4, &[19]).await?;
        peer.bag(4, &[20]).await?;
        peer.bag(0x0D, &gold.to_le_bytes()).await?;
    }
    // An offer that arrives after a confirmation takes it back.
    one.answer(0xB034, offered[0] + 2, 10).await?;
    two.answer(0xB034, offered[1] + 2, 10).await?;
    if cut == 2 {
        return Ok(());
    }
    one.send(0x7082, &[]).await?;
    two.send(0x7082, &[]).await?;
    one.answer(0x3086, 0, 10).await?;
    two.answer(0x3086, 0, 10).await?;
    if cut == 3 {
        return Ok(());
    }
    one.send(0x7083, &[]).await?;
    if cut == 4 {
        return Ok(());
    }
    two.send(0x7083, &[]).await?;
    match cut {
        // Both approved. The settlement is on its way to the database.
        5 => {},
        6 => {
            drop(one);
            two.wait(10, "the end of the trade", |view| view.count(0x3087) + view.count(0x3088) > 0).await?;
        },
        _ => {
            for peer in [&mut one, &mut two] {
                peer.answer(0x3087, 0, 10).await.map_err(|error| {
                    let [approved, ended] = [0xB083, 0x3088].map(|opcode| hex(&peer.last(opcode)));
                    format!("{error}, B083 {approved}, 3088 {ended}")
                })?;
            }
        },
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().take(200).map(|byte| format!("{byte:02x}")).collect()
}

/// Signed-in players send valid, damaged and unknown requests.
async fn hostile(world: &Arc<World>, players: usize, seed: u64, share: Duration) -> Result<(), Failure> {
    // Decoders that panic would fill the output. The agent's log has its own.
    let quiet = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let context = fuzz::context();
    let opcodes = Arc::new(fuzz::opcodes(&world.registry, &context));
    println!("HOSTILE {} request opcodes", opcodes.len());
    let before = world.ledger().await?;
    let end = Instant::now() + share;
    let sent = Arc::new(Mutex::new(BTreeMap::<u16, u32>::new()));
    let times = Arc::new(Mutex::new(Vec::new()));
    let mut tasks = Vec::new();
    for player in 0..players.min(12) {
        let (world, opcodes, sent, times) = (world.clone(), opcodes.clone(), sent.clone(), times.clone());
        tasks.push(tokio::spawn(async move {
            let mut rng = StdRng::seed_from_u64(seed ^ 0xBAD ^ (player as u64) << 32);
            let mut counts = BTreeMap::new();
            let mut samples = Vec::new();
            while Instant::now() < end && !world.stopped() {
                match attack(&world, player, &opcodes, &mut rng, end, &mut counts, &mut samples).await {
                    Ok(()) => {},
                    Err(error) if !world.stopped() => world.problem(format!("hostile: {error}")),
                    Err(_) => {},
                }
            }
            for (opcode, count) in counts {
                *sent.lock().unwrap().entry(opcode).or_default() += count;
            }
            times.lock().unwrap().extend(samples);
        }));
    }
    for task in tasks {
        task.await?;
    }
    std::panic::set_hook(quiet);
    report("under hostile input", &mut times.lock().unwrap());
    let sent = sent.lock().unwrap().clone();
    let missing: Vec<_> = opcodes.iter().filter(|&op| !sent.contains_key(op)).map(|op| format!("{op:04X}")).collect();
    println!("HOSTILE {} opcodes got a valid body, never: {missing:?}", opcodes.len() - missing.len());
    if !world.stopped() && world.empty("hostile input").await {
        world.conserved("hostile input", &before, false).await?;
    }
    Ok(())
}

/// Fills the bag of an offline player with any items of the game, so that using,
/// wearing, combining and selling them is tried too. Returns slot and type.
async fn random_bag(world: &World, player: usize, rng: &mut StdRng) -> Result<Vec<(u8, [u8; 4])>, Failure> {
    let user = world.users[player].0;
    sqlx::query("DELETE FROM character_items i USING characters c WHERE c.id=i.character_id AND c.user_id=$1 AND i.slot>21")
        .bind(user)
        .execute(&world.pool)
        .await?;
    sqlx::query("UPDATE characters SET level=$1,max_level=$1 WHERE user_id=$2")
        .bind([1i16, 10, 40, 80, 110][rng.random_range(0..5)])
        .bind(user)
        .execute(&world.pool)
        .await?;
    let mut bag = Vec::new();
    for slot in 22..46u8 {
        let &(item, kind, stack) = world.items.choose(rng).unwrap();
        sqlx::query("INSERT INTO character_items (character_id,item_obj_id,upgrade_level,slot,amount) SELECT id,$1,0,$2,$3 FROM characters WHERE user_id=$4")
            .bind(item as i32)
            .bind(i16::from(slot))
            .bind(rng.random_range(1..=stack.clamp(1, 1000)) as i16)
            .bind(user)
            .execute(&world.pool)
            .await?;
        bag.push((slot, kind));
    }
    Ok(bag)
}

async fn attack(
    world: &World, player: usize, opcodes: &[u16], rng: &mut StdRng, end: Instant,
    counts: &mut BTreeMap<u16, u32>, samples: &mut Vec<Duration>,
) -> Result<(), Failure> {
    let spot = [world.keeper.1, world.field, world.gate.1][rng.random_range(0..3)];
    // Hostile input can spend everything, so refill for the deeper checks.
    sqlx::query("UPDATE characters SET gold=greatest(gold,100000), sp=5000 WHERE charname=$1")
        .bind(World::character(player))
        .execute(&world.pool)
        .await?;
    world.place(player, spot, 300).await?;
    let until = match rng.random_range(0..12) {
        0 => Until::Handshake,
        1 => Until::Identity,
        2 => Until::Auth,
        3 => Until::Loading,
        _ => Until::Playing,
    };
    let bag = random_bag(world, player, rng).await?;
    let mut peer = Peer::sign_in(world, player, rng.random(), until).await?;
    let context = fuzz::context();
    let mut order = opcodes.to_vec();
    order.shuffle(rng);
    let mut broken = false;
    if until == Until::Playing {
        // Some checks are only reached at a shop, in a party or with a target.
        sleep(Duration::from_millis(100)).await;
        let (npc, other) = {
            let view = peer.view.lock().unwrap();
            (some(&view.npcs.values().copied().collect(), rng), some(&view.players, rng))
        };
        if let Some(npc) = npc.filter(|_| rng.random()) {
            peer.send(0x7045, &npc.to_le_bytes()).await?;
            peer.send(0x7046, &[&npc.to_le_bytes()[..], &[rng.random_range(1..36)]].concat()).await?;
        } else if let Some(other) = other {
            peer.send(0x7045, &other.to_le_bytes()).await?;
            peer.send(0x7060, &[&other.to_le_bytes()[..], &[rng.random_range(0..8)]].concat()).await?;
        }
        peer.send(0x3080, &[1, 1]).await?;
    }
    'session: for &opcode in &order {
        if Instant::now() > end || world.stopped() || peer.closed() {
            break;
        }
        // These end the session. Send them rarely, or nothing else gets a turn.
        if matches!(opcode, 0x7005 | 0x6103 | 0x7007 | 0x7001) && rng.random_range(0..12) != 0 {
            continue;
        }
        if let (Until::Playing, true, Some((slot, kind))) = (until, rng.random_range(0..6) == 0, bag.choose(rng)) {
            let extra = [&[*slot][..], kind, &rng.random::<[u8; 8]>()[..rng.random_range(0..=8)]].concat();
            if peer.send(0x704C, &extra).await.is_err() {
                break;
            }
        }
        let pool = fuzz::pool(&peer.view.lock().unwrap(), &world.references, rng);
        for _ in 0..rng.random_range(1..12) {
            let body = match fuzz::valid(&world.registry, &context, opcode, &pool, rng) {
                Ok(Some(body)) => body,
                Ok(None) => break,
                Err(body) => {
                    world.problem(format!("PANIC in the decoder of {opcode:04X}"));
                    println!("DECODER {opcode:04X} {}", hex(&body));
                    break;
                },
            };
            *counts.entry(opcode).or_default() += 1;
            let repeats = if rng.random_range(0..25) == 0 { 100 } else { 1 };
            for _ in 0..repeats {
                if peer.send(opcode, &body).await.is_err() {
                    broken = true;
                    break 'session;
                }
            }
            // A damaged body can end the connection, so it comes less often.
            if rng.random_range(0..40) == 0 {
                let unknown = if rng.random_range(0..4) == 0 { rng.random() } else { opcode };
                // 0x5000 and 0x9000 restart the handshake and 0x600D joins frames.
                let _ = peer.send(unknown, &fuzz::damage(body, &pool, rng)).await;
            }
        }
        if rng.random_range(0..4) == 0 {
            sleep(Duration::from_millis(rng.random_range(1..30))).await;
        }
        if until == Until::Playing && rng.random_range(0..15) == 0 && !peer.closed() && peer.count(0xB06C) == 0 {
            let _ = measure(world, &mut peer, samples).await;
        }
    }
    world.packets.fetch_add(peer.total, Ordering::Relaxed);
    sleep(Duration::from_millis(50)).await;
    if broken || peer.closed() {
        sleep(Duration::from_millis(300)).await;
    }
    if world.status().await.is_err() {
        let path = std::env::var("SR_STRESS_TRAIL").unwrap_or_else(|_| "trail".into());
        let trail: String = peer.sent.iter().map(|(opcode, body)| format!("{opcode:04X} {}\n", hex(body))).collect();
        std::fs::write(format!("{path}-{player}.txt"), trail)?;
    }
    Ok(())
}

/// Repeats every request 400 times and measures how long the agent needs for
/// them. Sixteen requests per tick take about 200 ms. Not part of a normal run.
async fn floods(world: &Arc<World>, seed: u64) -> Result<(), Failure> {
    const REPEATS: usize = 400;
    let context = fuzz::context();
    let mut rng = StdRng::seed_from_u64(seed ^ 0xF100D);
    let mut costs = Vec::new();
    let mut session: Option<Peer> = None;
    for opcode in fuzz::opcodes(&world.registry, &context) {
        for _ in 0..4 {
            if world.stopped() {
                return Ok(());
            }
            if session.as_ref().is_none_or(Peer::closed) {
                world.place(0, world.keeper.1, 300).await?;
                session = Some(Peer::sign_in(world, 0, false, Until::Playing).await?);
            }
            let peer = session.as_mut().unwrap();
            let pool = fuzz::pool(&peer.view.lock().unwrap(), &world.references, &mut rng);
            let Ok(Some(body)) = fuzz::valid(&world.registry, &context, opcode, &pool, &mut rng) else { break };
            let started = Instant::now();
            for _ in 0..REPEATS {
                if peer.send(opcode, &body).await.is_err() {
                    break;
                }
            }
            if measure_quietly(peer).await {
                costs.push((started.elapsed(), opcode, hex(&body)));
            } else {
                session = None;
            }
        }
    }
    world.packets.fetch_add((costs.len() * REPEATS) as u64, Ordering::Relaxed);
    costs.sort_unstable();
    println!("FLOODS {} measured, median {:?}", costs.len(), costs[costs.len() / 2].0);
    for (time, opcode, body) in costs.iter().rev().take(25) {
        println!("FLOOD {opcode:04X} {time:?} {body}");
    }
    Ok(())
}

/// Sends different bodies of every request in small groups from three places, and
/// takes a group that delays the answer apart, to name the one body that does it.
async fn delays(world: &Arc<World>, seed: u64) -> Result<(), Failure> {
    const SLOW: Duration = Duration::from_millis(300);
    let context = fuzz::context();
    let mut rng = StdRng::seed_from_u64(seed ^ 0xDE1A);
    for spot in [world.keeper.1, world.field, world.gate.1] {
        let mut session: Option<Peer> = None;
        for opcode in fuzz::opcodes(&world.registry, &context) {
            for _ in 0..5 {
                if world.stopped() {
                    return Ok(());
                }
                if session.as_ref().is_none_or(Peer::closed) {
                    world.place(0, spot, 300).await?;
                    session = Some(Peer::sign_in(world, 0, false, Until::Playing).await?);
                }
                let peer = session.as_mut().unwrap();
                let pool = fuzz::pool(&peer.view.lock().unwrap(), &world.references, &mut rng);
                let bodies: Vec<_> = (0..12)
                    .map_while(|_| fuzz::valid(&world.registry, &context, opcode, &pool, &mut rng).ok().flatten())
                    .collect();
                let started = Instant::now();
                for body in &bodies {
                    let _ = peer.send(opcode, body).await;
                }
                world.packets.fetch_add(bodies.len() as u64, Ordering::Relaxed);
                let answered = measure_quietly(peer).await;
                if started.elapsed() > SLOW && !peer.closed() {
                    println!("DELAY {opcode:04X} {:?} for {} bodies, answered {answered}", started.elapsed(), bodies.len());
                    for body in &bodies {
                        let started = Instant::now();
                        let _ = peer.send(opcode, body).await;
                        if measure_quietly(peer).await && started.elapsed() > SLOW {
                            println!("SLOW {opcode:04X} {:?} {}", started.elapsed(), hex(body));
                        }
                    }
                }
                if !answered {
                    session = None;
                }
            }
        }
    }
    Ok(())
}

/// False when the player died, left or was closed on the way.
async fn measure_quietly(peer: &mut Peer) -> bool {
    let before = peer.count(0xB06C);
    peer.send(0x706C, &[0]).await.is_ok() && peer.answer(0xB06C, before, 8).await.is_ok()
}

/// Sends the packets of a file (`OPCODE hex` per line) from one signed-in player.
async fn replay(world: &Arc<World>) -> Result<(), Failure> {
    let text = std::fs::read_to_string(std::env::var("SR_STRESS_REPLAY")?)?;
    world.place(0, world.keeper.1, 300).await?;
    let mut peer = Peer::sign_in(world, 0, false, Until::Playing).await?;
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        // "7104 0011 x400" sends it 400 times and measures that.
        let (line, repeats) = match line.trim().rsplit_once(" x") {
            Some((line, repeats)) => (line.trim(), repeats.parse()?),
            None => (line.trim(), 1),
        };
        let (opcode, body) = line.split_once(' ').unwrap_or((line, ""));
        let body: Vec<u8> = (0..body.len() / 2)
            .map(|at| u8::from_str_radix(&body[at * 2..at * 2 + 2], 16))
            .collect::<Result<_, _>>()?;
        let opcode = u16::from_str_radix(opcode, 16)?;
        let started = Instant::now();
        for _ in 0..repeats {
            peer.send(opcode, &body).await?;
        }
        if repeats > 1 {
            let answered = measure_quietly(&mut peer).await;
            println!("REPLAY {opcode:04X} x{repeats}: {:?}, answered {answered}", started.elapsed());
        } else {
            sleep(Duration::from_millis(20)).await;
        }
    }
    sleep(Duration::from_secs(1)).await;
    println!("REPLAY connection {}", if peer.closed() { "closed" } else { "open" });
    world.packets.fetch_add(peer.total, Ordering::Relaxed);
    Ok(())
}

/// This machine ran out of ports for new connections, which says nothing about the server.
fn no_free_port(error: &(dyn std::error::Error + 'static)) -> bool {
    error.downcast_ref::<std::io::Error>().is_some_and(|error| error.kind() == std::io::ErrorKind::AddrInUse)
}

/// Hostile input to the gateway, and raw bytes to both ports before a handshake.
async fn gateway(world: &Arc<World>, seed: u64, share: Duration) -> Result<(), Failure> {
    use tokio::io::AsyncWriteExt;
    let end = Instant::now() + share;
    let mut tasks = Vec::new();
    for worker in 0..8u64 {
        let world = world.clone();
        tasks.push(tokio::spawn(async move {
            let mut rng = StdRng::seed_from_u64(seed ^ 0x6A7E ^ worker << 32);
            let numbers = [0u32, 1, 22, 0xffff, u32::MAX];
            while Instant::now() < end && !world.stopped() {
                let port = if worker < 6 { world.gateway } else { world.agent };
                if worker % 2 == 1 {
                    let mut stream = match tokio::net::TcpStream::connect(("127.0.0.1", port)).await {
                        Ok(stream) => stream,
                        Err(error) => {
                            if !no_free_port(&error) {
                                world.problem(format!("raw: port {port} refused a connection: {error}"));
                            }
                            sleep(Duration::from_millis(200)).await;
                            continue;
                        },
                    };
                    // A closed connection would keep its local port for minutes.
                    #[allow(deprecated)]
                    let _ = stream.set_linger(Some(Duration::ZERO));
                    let mut noise = vec![0u8; rng.random_range(1..3000)];
                    rand::Rng::fill_bytes(&mut rng, &mut noise);
                    let _ = stream.write_all(&noise).await;
                    sleep(Duration::from_millis(rng.random_range(0..40))).await;
                    world.packets.fetch_add(1, Ordering::Relaxed);
                    continue;
                }
                sleep(Duration::from_millis(20)).await;
                let mut peer = match Peer::connect(port, true).await {
                    Ok(peer) => peer,
                    Err(error) => {
                        if !no_free_port(&*error) {
                            world.problem(format!("gateway: {error}"));
                        }
                        sleep(Duration::from_millis(200)).await;
                        continue;
                    },
                };
                for _ in 0..rng.random_range(1..60) {
                    let opcode = match rng.random_range(0..8) {
                        0 => rng.random(),
                        1 => 0x2001,
                        2 => 0x2002,
                        _ => rng.random_range(0x6100..0x6120),
                    };
                    let body = fuzz::damage(vec![22; rng.random_range(0..40)], &numbers, &mut rng);
                    if peer.send(opcode, &body).await.is_err() || peer.closed() {
                        break;
                    }
                }
                world.packets.fetch_add(peer.total, Ordering::Relaxed);
            }
        }));
    }
    for task in tasks {
        task.await?;
    }
    // A clean client still gets its answers.
    for port in [world.gateway, world.agent] {
        let mut tries = 0;
        let mut peer = loop {
            match Peer::connect(port, true).await {
                Err(error) if no_free_port(&*error) && tries < 60 => {
                    tries += 1;
                    sleep(Duration::from_secs(2)).await;
                },
                result => break result?,
            }
        };
        peer.send(0x2001, &[&[9, 0][..], b"SR_Client", &[0]].concat()).await?;
        if let Err(error) = peer.answer(0x2001, 0, 10).await {
            world.problem(format!("after the noise: {error}"));
        }
    }
    Ok(())
}
