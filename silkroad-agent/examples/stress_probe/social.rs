//! Parties, trades, guilds and academies played from their beginning to their
//! end by several connections. All groups play at the same time, and every
//! answer in `layout::LAYOUTS` is read as the client reads it.
use super::{layout, World};
use crate::peer::{Failure, Peer, Until, RESET, RESET_READY, FINISH_LOADING};
use crate::Spot;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::{sleep, Instant};

const NEEDED: usize = 19;
const YES: [u8; 2] = [1, 1];
/// Shared experience and items, and everybody may invite.
const SHARING: u8 = 7;
const UNION_TICKET: i32 = 40761;
const RECALL: i32 = 9267;
const GUILD_CREST: i32 = 9268;

const PAUSE: u64 = 600;
/// For all groups. Only the vote takes its real ten minutes and runs when asked for.
const LIMIT: Duration = Duration::from_secs(170);
const VOTE_LIMIT: Duration = Duration::from_secs(690);

type Done = Result<(), Failure>;

/// A text as the client writes it, and one with two bytes for each letter.
fn text(text: &str) -> Vec<u8> {
    [&(text.len() as u16).to_le_bytes()[..], text.as_bytes()].concat()
}

fn wide(text: &str) -> Vec<u8> {
    let units: Vec<u16> = text.encode_utf16().collect();
    [(units.len() as u16).to_le_bytes().to_vec(), units.into_iter().flat_map(u16::to_le_bytes).collect()].concat()
}

/// Reads the few numbers that a check needs.
struct Read<'a>(&'a [u8]);

impl Read<'_> {
    fn bytes(&mut self, length: usize) -> Vec<u8> {
        let (head, rest) = self.0.split_at(length.min(self.0.len()));
        self.0 = rest;
        head.to_vec()
    }
    fn n(&mut self, length: usize) -> u64 {
        self.bytes(length).iter().rev().fold(0, |sum, byte| sum << 8 | u64::from(*byte))
    }
    fn s(&mut self) -> String {
        let length = self.n(2) as usize;
        String::from_utf8_lossy(&self.bytes(length)).into_owned()
    }
    fn w(&mut self) {
        let length = self.n(2) as usize;
        self.bytes(length * 2);
    }
}

#[derive(Debug, PartialEq)]
struct Row {
    name: String,
    rank: u8,
    rights: u32,
    role: u8,
    title: String,
}

/// The members in 3101, by character ID.
fn roster(body: &[u8]) -> BTreeMap<i32, Row> {
    let mut read = Read(body);
    read.n(4);
    read.s();
    read.n(5);
    read.w();
    read.w();
    read.n(5);
    let count = read.n(1);
    let mut rows = BTreeMap::new();
    for _ in 0..count {
        let id = read.n(4) as i32;
        let (name, rank) = (read.s(), read.n(1) as u8);
        read.n(1);
        read.n(4);
        let rights = read.n(4) as u32;
        read.bytes(12);
        let title = read.s();
        read.n(4);
        let role = read.n(1) as u8;
        read.bytes(11);
        rows.insert(id, Row { name, rank, rights, role, title });
    }
    rows
}

fn refused(code: u16) -> Vec<u8> {
    [&[2][..], &code.to_le_bytes()].concat()
}

struct Person<'a> {
    world: &'a World,
    player: usize,
    id: i32,
    name: String,
    peer: Peer,
    /// How far each message was read.
    read: HashMap<u16, usize>,
}

/// Prepares an offline character. Its health is set when it enters.
async fn level(world: &World, player: usize, level: i16) -> Done {
    sqlx::query("UPDATE characters SET level=$1,max_level=$1,strength=400,gold=50000000 WHERE user_id=$2")
        .bind(level)
        .bind(world.users[player].0)
        .execute(&world.pool)
        .await?;
    Ok(())
}

async fn give(world: &World, player: usize, slot: i16, item: i32) -> Done {
    sqlx::query("INSERT INTO character_items(character_id,item_obj_id,upgrade_level,slot,amount) SELECT id,$1,0,$2,1 FROM characters WHERE user_id=$3")
        .bind(item)
        .bind(slot)
        .bind(world.users[player].0)
        .execute(&world.pool)
        .await?;
    Ok(())
}

async fn number(world: &World, sql: &'static str, id: i32) -> Result<i64, Failure> {
    Ok(sqlx::query_scalar(sql).bind(id).fetch_one(&world.pool).await?)
}

async fn gold(world: &World, id: i32) -> Result<i64, Failure> {
    number(world, "SELECT gold::bigint FROM characters WHERE id=$1", id).await
}

fn check(good: bool, what: impl Into<String>) -> Done {
    let what: String = what.into();
    if good { Ok(()) } else { Err(what.into()) }
}

impl<'a> Person<'a> {
    async fn enter(world: &'a World, player: usize, spot: Spot, health: i32) -> Result<Person<'a>, Failure> {
        world.place(player, spot, health).await?;
        let (id, name) = sqlx::query_as("SELECT id,charname::text FROM characters WHERE user_id=$1")
            .bind(world.users[player].0)
            .fetch_one(&world.pool)
            .await?;
        let peer = Peer::sign_in(world, player, false, Until::Playing).await?;
        Ok(Person { world, player, id, name, peer, read: HashMap::new() })
    }

    /// Leaves and comes back somewhere else.
    async fn again(self, spot: Spot, health: i32) -> Result<Person<'a>, Failure> {
        let (world, player) = (self.world, self.player);
        self.leave();
        Person::enter(world, player, spot, health).await
    }

    fn leave(self) {
        self.inspect();
        self.world.packets.fetch_add(self.peer.total, Ordering::Relaxed);
    }

    /// Reads every answer of this session with the layout of the client.
    fn inspect(&self) {
        for (opcode, body) in &self.peer.view.lock().unwrap().log {
            if layout::fits(*opcode, body) == Some(false) {
                self.world.problem(format!("LAYOUT {opcode:04X} {}", super::hex(body)));
            }
            if layout::fits(*opcode, body).is_some() {
                *self.world.checked.lock().unwrap().entry(*opcode).or_default() += 1;
            }
        }
    }

    fn uid(&self) -> [u8; 4] {
        self.peer.uid().to_le_bytes()
    }

    async fn tell(&mut self, opcode: u16, body: &[u8]) -> Done {
        // The agent allows a guild only a few requests in a short time.
        if matches!(opcode, 0x70F0..=0x7112 | 0x7250..=0x7258 | 0x7501 | 0x766C) {
            sleep(Duration::from_millis(PAUSE)).await;
        }
        self.peer.send(opcode, body).await
    }

    /// The next message of this kind that `wanted` accepts, within `seconds`.
    async fn within(&mut self, seconds: u64, opcode: u16, what: &str, wanted: impl Fn(&[u8]) -> bool) -> Result<Vec<u8>, Failure> {
        let end = Instant::now() + Duration::from_secs(seconds);
        let mut alive = Instant::now();
        let start = self.read.get(&opcode).copied().unwrap_or_default();
        loop {
            {
                let view = self.peer.view.lock().unwrap();
                let found = view.log.iter().enumerate().skip(start).find(|(_, (code, body))| *code == opcode && wanted(body));
                if let Some((at, (_, body))) = found {
                    let body = body.clone();
                    drop(view);
                    self.read.insert(opcode, at + 1);
                    return Ok(body);
                }
                if view.closed || Instant::now() > end {
                    let others: Vec<_> = view.log.iter().skip(start).filter(|(code, _)| *code == opcode).map(|(_, body)| super::hex(body)).collect();
                    let state = if view.closed { "the connection closed" } else { "nothing came" };
                    return Err(format!("{} waits for {opcode:04X} ({what}): {state}, others were {others:?}", self.name).into());
                }
            }
            if alive.elapsed() > Duration::from_secs(10) {
                alive = Instant::now();
                self.tell(0x2002, &[]).await?;
            }
            sleep(Duration::from_millis(10)).await;
        }
    }

    async fn hear(&mut self, opcode: u16, what: &str, wanted: impl Fn(&[u8]) -> bool) -> Result<Vec<u8>, Failure> {
        self.within(15, opcode, what, wanted).await
    }

    /// The next message of this kind must be exactly this one.
    async fn exact(&mut self, opcode: u16, what: &str, body: &[u8]) -> Done {
        let got = self.hear(opcode, what, |_| true).await?;
        check(got == body, format!("{} got {opcode:04X} {} instead of {} ({what})", self.name, super::hex(&got), super::hex(body)))
    }

    async fn success(&mut self, opcode: u16, what: &str) -> Done {
        self.exact(opcode, what, &[1]).await
    }

    fn unread(&self, opcode: u16) -> usize {
        let start = self.read.get(&opcode).copied().unwrap_or_default();
        self.peer.view.lock().unwrap().log.iter().skip(start).filter(|(code, _)| *code == opcode).count()
    }

    /// Forgets what came before, so that `hear` finds only an answer to what follows.
    fn skip(&mut self, opcode: u16) {
        let end = self.peer.view.lock().unwrap().log.len();
        self.read.insert(opcode, end);
    }

    async fn select(&mut self, npc: u32) -> Result<[u8; 4], Failure> {
        self.peer.wait(10, "the NPC", |view| view.npcs.contains_key(&npc)).await?;
        let uid = self.peer.view.lock().unwrap().npcs[&npc].to_le_bytes();
        self.skip(0xB045);
        self.tell(0x7045, &uid).await?;
        self.hear(0xB045, "the selected NPC", |body| body.first() == Some(&1)).await?;
        Ok(uid)
    }

    async fn sees(&mut self, other: [u8; 4]) -> Done {
        let other = u32::from_le_bytes(other);
        self.peer.wait(10, "the other player", |view| view.players.contains(&other)).await
    }

    async fn target(&mut self, other: [u8; 4]) -> Done {
        self.sees(other).await?;
        self.skip(0xB045);
        self.tell(0x7045, &other).await?;
        self.hear(0xB045, "the selected player", |body| body.first() == Some(&1)).await.map(drop)
    }

    /// Hits until `done` says so.
    async fn fight(&mut self, target: u32, done: impl Fn(&Person) -> bool) -> Done {
        let uid = target.to_le_bytes();
        for _ in 0..10 {
            self.tell(0x7045, &uid).await?;
            self.tell(0x7074, &[&[1, 1, 1][..], &uid].concat()).await?;
            for _ in 0..30 {
                if done(self) {
                    return Ok(());
                }
                sleep(Duration::from_millis(100)).await;
            }
        }
        Err(format!("{} never won", self.name).into())
    }

    async fn use_item(&mut self, slot: u8, item: i32, extra: &[u8]) -> Done {
        let kind = self.world.items.iter().find(|known| known.0 == item as u32).ok_or("an unknown item")?.1;
        self.tell(0x704C, &[&[slot][..], &kind, extra].concat()).await?;
        self.hear(0xB04C, "the used item", |body| body.first() == Some(&1)).await.map(drop)
    }

    async fn arrive(&mut self) -> Done {
        self.within(60, RESET, "the way to another place", |_| true).await?;
        self.tell(RESET_READY, &[]).await?;
        sleep(Duration::from_millis(500)).await;
        self.tell(FINISH_LOADING, &[]).await
    }
}

impl Drop for Person<'_> {
    /// Leaves the answers of this session next to the other evidence.
    fn drop(&mut self) {
        let Ok(folder) = std::env::var("SR_STRESS_TRAIL") else { return };
        let view = self.peer.view.lock().unwrap();
        let Some(start) = view.times.first() else { return };
        let lines: Vec<String> = view.log.iter().zip(&view.times)
            .map(|((opcode, body), time)| format!("{:>7} {opcode:04X} {}", (*time - *start).as_millis(), super::hex(body)))
            .collect();
        let _ = std::fs::write(format!("{folder}-{}-{}.txt", self.name, view.uid), lines.join("\n"));
    }
}

async fn idle<'a>(people: &mut [&mut Person<'a>], time: Duration) -> Done {
    let end = Instant::now() + time;
    while Instant::now() < end {
        for person in people.iter_mut() {
            person.tell(0x2002, &[]).await?;
        }
        sleep(Duration::from_secs(5).min(end.saturating_duration_since(Instant::now()))).await;
    }
    Ok(())
}

fn beside(spot: Spot, step: f32) -> Spot {
    Spot(spot.0, spot.1 + step, spot.2, spot.3)
}

async fn only(chosen: &str, name: &str, work: impl std::future::Future<Output = Done>) -> Result<bool, Failure> {
    let wanted = chosen.split(',').any(|wanted| wanted == name) || chosen.is_empty() && name != "vote";
    if !wanted {
        return Ok(false);
    }
    let limit = if name == "vote" { VOTE_LIMIT } else { LIMIT };
    match tokio::time::timeout(limit, work).await {
        Ok(result) => result.map(|()| true),
        Err(_) => Err(format!("not done after {} s", limit.as_secs()).into()),
    }
}

pub async fn run(world: &Arc<World>, players: usize) -> Done {
    if players < NEEDED {
        return Err(format!("the social phase needs {NEEDED} players").into());
    }
    // `SR_STRESS_GROUPS=party,guild` plays only these.
    let chosen = std::env::var("SR_STRESS_GROUPS").unwrap_or_default();
    let longest = if chosen.contains("vote") { VOTE_LIMIT } else { LIMIT };
    // A blocked thread would stop the timers of the runtime as well.
    std::thread::spawn(move || {
        std::thread::sleep(longest + Duration::from_secs(20));
        println!("FAIL the social phase is stuck");
        std::process::exit(4);
    });
    let (party, union, trade, guild, vote, academy) = tokio::join!(
        only(&chosen, "party", share(world)),
        only(&chosen, "union", union(world)),
        only(&chosen, "trade", trade(world)),
        only(&chosen, "guild", guild(world)),
        only(&chosen, "vote", election(world)),
        only(&chosen, "academy", academy(world)),
    );
    for (name, result) in [("party", party), ("union", union), ("trade", trade), ("guild", guild), ("vote", vote), ("academy", academy)] {
        match result {
            Ok(true) => println!("SOCIAL {name} passed"),
            Ok(false) => println!("SOCIAL {name} NOT RUN"),
            Err(error) => world.problem(format!("{name}: {error}")),
        }
    }
    let checked = world.checked.lock().unwrap();
    println!("LAYOUTS {} answers of {} kinds read: {}", checked.values().sum::<u32>(), checked.len(),
        checked.iter().map(|(opcode, times)| format!("{opcode:04X} x{times}")).collect::<Vec<_>>().join(", "));
    let missing: Vec<_> = layout::LAYOUTS.iter().filter(|(opcode, _)| !checked.contains_key(opcode)).map(|(opcode, _)| format!("{opcode:04X}")).collect();
    println!("LAYOUTS never seen: {}", missing.join(", "));
    Ok(())
}

async fn invite<'a>(leader: &mut Person<'a>, other: &mut Person<'a>) -> Done {
    leader.target(other.uid()).await?;
    leader.tell(0x7060, &[&other.uid()[..], &[SHARING]].concat()).await?;
    other.exact(0x3080, "the party question", &[&[2][..], &leader.uid(), &[SHARING]].concat()).await?;
    other.tell(0x3080, &YES).await?;
    leader.exact(0xB060, "the new party", &[&[1][..], &leader.uid()].concat()).await?;
    other.exact(0xB067, "the joined party", &[&[1][..], &other.uid()].concat()).await?;
    for person in [leader, other] {
        person.hear(0x3065, "two members", |body| body.get(10) == Some(&2)).await?;
    }
    Ok(())
}

/// Two members hunt. Items go around and gold is split.
async fn share(world: &World) -> Done {
    for player in [0, 1] {
        level(world, player, 20).await?;
    }
    let mut one = Person::enter(world, 0, world.field, 2000).await?;
    let mut two = Person::enter(world, 1, beside(world.field, 3.0), 2000).await?;
    invite(&mut one, &mut two).await?;
    let (uid, before) = (one.uid(), gold(world, two.id).await?);
    let mut receivers = std::collections::BTreeSet::new();
    let (mut split, mut kills, mut found) = (false, 0, 0);
    let end = Instant::now() + Duration::from_secs(120);
    while (receivers.len() < 2 || !split) && Instant::now() < end {
        two.tell(0x2002, &[]).await?;
        let Some(monster) = one.peer.view.lock().unwrap().monsters.iter().next().copied() else {
            sleep(Duration::from_millis(200)).await;
            continue;
        };
        let known = one.peer.view.lock().unwrap().items.clone();
        if one.fight(monster, |person| !person.peer.view.lock().unwrap().monsters.contains(&monster)).await.is_err() {
            one.peer.view.lock().unwrap().monsters.remove(&monster);
            continue;
        }
        kills += 1;
        sleep(Duration::from_millis(700)).await;
        let fell: Vec<u32> = one.peer.view.lock().unwrap().items.difference(&known).copied().collect();
        found += fell.len();
        for item in fell {
            one.peer.bag(6, &item.to_le_bytes()).await?;
            sleep(Duration::from_millis(500)).await;
        }
        for person in [&mut one, &mut two] {
            while person.unread(0x3068) > 0 {
                let body = person.hear(0x3068, "a share", |_| true).await?;
                if u32::from_le_bytes(body[4..8].try_into()?) > 3 {
                    receivers.insert(body[..4].to_vec());
                }
            }
        }
        // Only the first one picks something up.
        split = gold(world, two.id).await? > before;
    }
    if !split {
        let view = one.peer.view.lock().unwrap();
        let seen: BTreeMap<_, _> = view.seen.iter().map(|(opcode, times)| (format!("{opcode:04X}"), *times)).collect();
        println!("SOCIAL party state: {} monsters, {} items, answers {seen:?}", view.monsters.len(), view.items.len());
    }
    check(split, format!("the second member never got gold, {kills} kills, {found} drops"))?;
    check(receivers.len() == 2 && receivers.contains(&uid[..]), format!("the items went to {} members", receivers.len()))?;
    two.tell(0x7061, &[]).await?;
    one.hear(0x3864, "the end of the party", |body| body[0] == 1 || body[0] == 3).await?;
    one.leave();
    two.leave();
    Ok(())
}

async fn union(world: &World) -> Done {
    for player in 2..6 {
        level(world, player, 20).await?;
    }
    give(world, 2, 22, UNION_TICKET).await?;
    let spot = beside(world.keeper.1, 12.0);
    let mut one = Person::enter(world, 2, spot, 300).await?;
    let mut two = Person::enter(world, 3, spot, 300).await?;
    let mut three = Person::enter(world, 4, spot, 300).await?;
    let mut four = Person::enter(world, 5, spot, 300).await?;
    invite(&mut one, &mut two).await?;
    invite(&mut three, &mut four).await?;
    one.target(three.uid()).await?;
    one.tell(0x7597, &[&three.uid()[..], &[3]].concat()).await?;
    three.exact(0x3080, "the union question", &[&[12][..], &one.uid(), &[3]].concat()).await?;
    three.tell(0x3080, &YES).await?;
    one.success(0xB597, "the new union").await?;
    three.success(0xB59A, "the joined union").await?;
    for person in [&mut one, &mut two, &mut three, &mut four] {
        person.hear(0x359C, "a union of two parties", |body| body.get(10) == Some(&2)).await?;
    }
    let left = number(world, "SELECT count(*) FROM character_items WHERE character_id=$1 AND item_obj_id=40761", one.id).await?;
    check(left == 0, "the ticket is still there")?;
    // Somebody of the other party moves.
    let step = [&[1][..], &spot.0.to_le_bytes(), &((spot.1 + 6.0) as i16).to_le_bytes(), &(spot.2 as i16).to_le_bytes(), &((spot.3 + 6.0) as i16).to_le_bytes()].concat();
    four.tell(0x7021, &step).await?;
    let mover = four.uid();
    one.hear(0x3864, "the position of the other party", |body| body[0] == 0x27 && body.get(9..13) == Some(&mover[..])).await?;
    // The channel with the unknown meaning stays closed.
    one.tell(0x7025, &[&[18, 1, 0, 0][..], &text("hello")].concat()).await?;
    one.hear(0xB025, "the refused line", |body| body[0] == 2).await?;
    // A member drops out and the others hear it.
    let gone = two.uid();
    two.leave();
    three.hear(0x3864, "the lost member or party", |body| matches!(body[0], 0x1f | 0x22) || body[0] == 0x23 && body.get(9..13) == Some(&gone[..])).await?;
    three.tell(0x7599, &[]).await?;
    for person in [&mut three, &mut four] {
        person.read.remove(&0x3864);
        person.hear(0x3864, "the end of the union", |body| body[0] == 0x1f).await?;
    }
    for person in [one, three, four] {
        person.leave();
    }
    Ok(())
}

/// A player refuses trades, and another one is lost after the confirmation.
async fn trade(world: &World) -> Done {
    let spot = beside(world.keeper.1, -12.0);
    for player in [6, 7] {
        level(world, player, 20).await?;
    }
    let mut one = Person::enter(world, 6, spot, 300).await?;
    let mut two = Person::enter(world, 7, spot, 300).await?;
    let before = (gold(world, one.id).await?, gold(world, two.id).await?);
    two.tell(0x3537, &[0]).await?;
    one.target(two.uid()).await?;
    one.tell(0x7081, &two.uid()).await?;
    one.hear(0xB081, "the refusal by the setting", |body| body[0] == 2).await?;
    check(two.unread(0x3080) == 0, "a player who refuses trades was asked")?;
    two.tell(0x3537, &[1]).await?;
    sleep(Duration::from_millis(300)).await;
    for settled in [false, true] {
        one.target(two.uid()).await?;
        one.tell(0x7081, &two.uid()).await?;
        two.exact(0x3080, "the trade question", &[&[1][..], &one.uid()].concat()).await?;
        two.tell(0x3080, &YES).await?;
        one.exact(0xB081, "the accepted trade", &[&[1][..], &two.uid()].concat()).await?;
        two.exact(0x3085, "the open trade", &one.uid()).await?;
        for (person, amount) in [(&mut one, 700u64), (&mut two, 300)] {
            person.skip(0xB034);
            person.peer.bag(0x0D, &amount.to_le_bytes()).await?;
            person.hear(0xB034, "the offered gold", |body| body.starts_with(&[1, 0x0D])).await?;
        }
        two.exact(0x3089, "the gold of the other", &[&[2][..], &700u64.to_le_bytes()].concat()).await?;
        for person in [&mut one, &mut two] {
            person.tell(0x7082, &[]).await?;
            person.success(0xB082, "the confirmation").await?;
        }
        one.hear(0x3086, "the confirmation of the other", |_| true).await?;
        one.tell(0x7083, &[]).await?;
        if !settled {
            one.success(0xB083, "the approval").await?;
            // Now the other one is gone.
            two.leave();
            one.hear(0x3088, "the end of the trade", |_| true).await?;
            two = Person::enter(world, 7, spot, 300).await?;
            let now = (gold(world, one.id).await?, gold(world, two.id).await?);
            check(now == before, format!("gold {before:?} became {now:?} without a trade"))?;
            one.sees(two.uid()).await?;
            sleep(Duration::from_millis(500)).await;
        } else {
            // Both agreed, and the second one leaves before the answer.
            two.tell(0x7083, &[]).await?;
            two.leave();
            one.peer.wait(15, "the end of the trade", |view| view.log.iter().any(|(code, _)| *code == 0x3087)
                || view.log.iter().filter(|(code, _)| *code == 0x3088).count() > 1).await?;
            let done = one.unread(0x3087) > 0;
            let id = one.id;
            one.leave();
            // Both characters are offline and saved after this.
            for player in [6, 7] {
                world.place(player, spot, 300).await?;
            }
            let other = number(world, "SELECT id::bigint FROM characters WHERE user_id=$1", world.users[7].0).await? as i32;
            let now = (gold(world, id).await?, gold(world, other).await?);
            let due = if done { (before.0 - 400, before.1 + 400) } else { before };
            check(now == due, format!("gold {before:?} became {now:?}, completed {done}"))?;
            println!("SOCIAL trade lost at the approval, completed {done}");
            return Ok(());
        }
    }
    Ok(())
}

async fn found(master: &mut Person<'_>, name: &str) -> Result<i32, Failure> {
    let npc = master.select(master.world.manager.0).await?;
    master.tell(0x70F0, &[&npc[..], &text(name)].concat()).await?;
    let body = master.hear(0xB0F0, "the new guild", |_| true).await?;
    check(body[0] == 1, format!("no guild {name}: {}", super::hex(&body)))?;
    master.hear(0x30FF, "the own guild name", |_| true).await?;
    Ok(i32::from_le_bytes(body[1..5].try_into()?))
}

async fn recruit<'a>(master: &mut Person<'a>, other: &mut Person<'a>, guild: &str) -> Done {
    master.tell(0x70F3, &text(&other.name)).await?;
    other.exact(0x3080, "the guild question", &[&[5][..], &master.uid(), &text(&master.name), &text(guild)].concat()).await?;
    master.success(0xB0F3, "the invitation").await?;
    other.tell(0x3080, &YES).await?;
    let (own, name) = (other.id, other.name.clone());
    for person in [master, other] {
        person.hear(0x3101, "the new member", |body| roster(body).get(&own).is_some_and(|row| row.name == name)).await?;
    }
    Ok(())
}

async fn guild(world: &World) -> Done {
    let town = world.manager.1;
    for player in 8..13 {
        level(world, player, 60).await?;
    }
    give(world, 8, 22, GUILD_CREST).await?;
    give(world, 8, 23, RECALL).await?;
    let mut master = Person::enter(world, 8, town, 300).await?;
    let mut keeper = Person::enter(world, 9, town, 300).await?;
    let mut fighter = Person::enter(world, 10, town, 300).await?;
    let mut rival = Person::enter(world, 11, town, 300).await?;
    let mut victim = Person::enter(world, 12, town, 300).await?;
    let dawn = found(&mut master, "SocialDawn").await?;
    let dusk = found(&mut rival, "SocialDusk").await?;
    recruit(&mut master, &mut keeper, "SocialDawn").await?;
    recruit(&mut master, &mut fighter, "SocialDawn").await?;
    recruit(&mut rival, &mut victim, "SocialDusk").await?;
    // The growth of a guild takes weeks.
    for person in [master, keeper, fighter, rival, victim] {
        person.leave();
    }
    for player in 8..13 {
        world.place(player, town, 300).await?;
    }
    sqlx::query("UPDATE local_guild SET level=5,points=500000 WHERE id IN ($1,$2)").bind(dawn).bind(dusk).execute(&world.pool).await?;
    master = Person::enter(world, 8, town, 300).await?;
    keeper = Person::enter(world, 9, town, 300).await?;
    fighter = Person::enter(world, 10, town, 300).await?;
    rival = Person::enter(world, 11, town, 300).await?;
    victim = Person::enter(world, 12, town, 300).await?;
    for person in [&mut master, &mut keeper, &mut fighter, &mut rival, &mut victim] {
        person.hear(0x3101, "the roster after the login", |body| !roster(body).is_empty()).await?;
    }
    let npc = master.select(world.manager.0).await?;
    let id = |person: &Person| person.id.to_le_bytes();

    // Rights.
    let grant = [&[1][..], &id(&keeper), &12u32.to_le_bytes()].concat();
    fighter.tell(0x7104, &grant).await?;
    fighter.exact(0xB104, "rights from a member", &refused(0x4c1e)).await?;
    master.tell(0x7104, &grant).await?;
    master.success(0xB104, "the rights").await?;
    let granted = keeper.id;
    for person in [&mut master, &mut keeper, &mut fighter] {
        person.hear(0x3101, "the rights of the member", |body| roster(body).get(&granted).is_some_and(|row| row.rights & 31 == 12)).await?;
    }
    fighter.tell(0x70F3, &text(&victim.name)).await?;
    fighter.exact(0xB0F3, "an invitation without the right", &refused(0x4c1e)).await?;

    // Roles.
    let role = |person: &Person, role: u8| [&id(person)[..], &[role]].concat();
    master.tell(0x70FF, &role(&keeper, 1)).await?;
    master.exact(0xB0FF, "the commander", &[&[1][..], &dawn.to_le_bytes(), &role(&keeper, 1)].concat()).await?;
    fighter.exact(0x3103, "the new commander", &[&dawn.to_le_bytes()[..], &text(&keeper.name), &[1]].concat()).await?;
    let impossible =
        [(role(&fighter, 1), 0x4c59), (role(&fighter, 4), 0x4c5b), (role(&keeper, 2), 0x4c5a), (role(&master, 1), 0x4c58)];
    for (body, code) in impossible {
        master.tell(0x70FF, &body).await?;
        master.exact(0xB0FF, "a role that is not possible", &refused(code)).await?;
    }

    // Title and notice.
    keeper.tell(0x7256, &[&id(&fighter)[..], &text("Lancer")].concat()).await?;
    keeper.hear(0xB256, "the title", |body| body[0] == 1).await?;
    fighter.exact(0x3256, "the own title", &[&dawn.to_le_bytes()[..], &text(&fighter.name), &text("Lancer")].concat()).await?;
    let (titled, shown) = (fighter.uid(), text("Lancer"));
    rival.hear(0x30FF, "the title above the member", |body| body[..4] == titled && body.windows(shown.len()).any(|part| part == shown)).await?;
    master.tell(0x70F9, &[wide("Tonight"), wide("Meet at the gate")].concat()).await?;
    master.success(0xB0F9, "the notice").await?;
    fighter.exact(0x38F5, "the notice of the master", &[&[5, 16][..], &wide("Tonight"), &wide("Meet at the gate")].concat()).await?;

    storage(world, &mut master, &mut keeper, &mut fighter, dawn).await?;

    // The crest reaches the members, the people nearby and whoever asks.
    let picture: Vec<u8> = (0..=255).collect();
    master.use_item(22, GUILD_CREST, &picture).await?;
    let change = keeper.hear(0x3257, "the crest", |body| body[0] == 1).await?;
    let crest = change[change.len() - 4..].to_vec();
    rival.hear(0x30FF, "the crest above a member", |body| body.windows(4).any(|part| part == crest)).await?;
    rival.tell(0x766C, &[&[1][..], &dawn.to_le_bytes()].concat()).await?;
    rival.exact(0xB66C, "the picture", &[&[1, 1][..], &crest, &picture, &text("SocialDawn")].concat()).await?;

    // Alliance, its chat and the letters.
    master.target(rival.uid()).await?;
    master.tell(0x70FB, &rival.uid()).await?;
    rival.exact(0x3080, "the alliance question", &[&[6][..], &master.uid()].concat()).await?;
    rival.tell(0x3080, &YES).await?;
    master.success(0xB0FB, "the alliance").await?;
    for person in [&mut master, &mut keeper, &mut fighter, &mut rival, &mut victim] {
        person.hear(0x3102, "two allied guilds", |body| body.get(12) == Some(&2)).await?;
    }
    keeper.tell(0x7025, &[&[11, 1, 0, 0][..], &text("SocialDawn): hello allies")].concat()).await?;
    for person in [&mut rival, &mut victim, &mut fighter] {
        person.hear(0x3026, "the line to the alliance", |body| body[0] == 11 && body.ends_with(b"hello allies")).await?;
    }
    victim.tell(0x7025, &[&[11, 2, 0, 0][..], &text("SocialDusk): me too")].concat()).await?;
    victim.exact(0xB025, "a line without the right", &[2, 0x0e, 0x20, 11, 2]).await?;
    for (kind, reader) in [(2u8, &mut fighter), (3, &mut rival)] {
        let letter = [&[3, kind][..], &wide("News"), &wide("Come to the gate"), &[1], &text(&reader.name)].concat();
        keeper.tell(0x70DE, &letter).await?;
        keeper.exact(0xB0DE, "the sent letter", &[1, 3, kind, 1, 0]).await?;
        let post = reader.hear(0x38DD, "the new letter", |body| body[1] == kind).await?;
        reader.tell(0x70DE, &[&[2][..], &post[2..10]].concat()).await?;
        let body = [&post[2..10], &wide("Come to the gate")[..]].concat();
        reader.hear(0xB0DE, "the opened letter", |answer| answer.starts_with(&[1, 2]) && answer[2..].starts_with(&body)).await?;
        reader.tell(0x70DE, &[5]).await?;
        reader.hear(0xB0DE, "the mailbox", |answer| answer.starts_with(&[1, 5, 1])).await?;
    }
    // A plain member of the other guild is no address for an alliance letter.
    keeper.tell(0x70DE, &[&[3, 3][..], &wide("News"), &wide("Hello"), &[1], &text(&victim.name)].concat()).await?;
    keeper.hear(0xB0DE, "the letter to a plain ally", |body| body[..2] == [2, 3]).await?;

    // Recall: one comes from afar, the other one stays.
    fighter = fighter.again(world.field, 300).await?;
    fighter.hear(0x3101, "the roster", |_| true).await?;
    let mut far = false;
    master.use_item(23, RECALL, &[]).await?;
    for (person, accept) in [(&mut fighter, 1u8), (&mut keeper, 0)] {
        let offer = person.hear(0x7030, "the question of the scroll", |_| true).await?;
        person.tell(0x7031, &[&offer[..8], &[accept]].concat()).await?;
        if accept == 1 {
            person.success(0xB031, "the answer to the scroll").await?;
            far = true;
        }
    }
    check(far, "nobody was asked")?;
    let mut waiting = [&mut master, &mut keeper, &mut rival, &mut victim];
    tokio::try_join!(fighter.arrive(), idle(&mut waiting, Duration::from_secs(35)))?;
    fighter.sees(master.uid()).await.map_err(|error| format!("after the recall: {error}"))?;
    check(keeper.peer.count(RESET) == 0, "a member who declined was moved")?;

    // The other guild leaves, and with it the alliance ends.
    rival.tell(0x70FC, &[]).await?;
    rival.success(0xB0FC, "leaving the alliance").await?;
    keeper.skip(0x3101);
    let end = Instant::now() + Duration::from_secs(10);
    while number(world, "SELECT count(*) FROM local_alliance_guild WHERE guild_id=$1", dawn).await? > 0 {
        check(Instant::now() < end, "the alliance of one guild is still stored")?;
        sleep(Duration::from_millis(100)).await;
    }

    let mut quiet = [&mut keeper];
    tokio::select! {
        result = war(world, &mut master, &mut rival, fighter, victim, [dawn, dusk]) => result?,
        result = idle(&mut quiet, Duration::from_secs(3600)) => result?,
    }

    // The commander becomes master and loses the role.
    let npc = master.select(world.manager.0).await?;
    master.skip(0x3101);
    master.tell(0x7103, &[&npc[..], &id(&keeper)].concat()).await?;
    master.success(0xB103, "the new master").await?;
    let (old, new) = (master.id, keeper.id);
    for person in [&mut master, &mut keeper] {
        person.hear(0x3101, "the new master in the roster", |body| {
            let rows = roster(body);
            rows.get(&new).is_some_and(|row| row.rank == 0 && row.role == 0) && rows.get(&old).is_some_and(|row| row.rank != 0)
        }).await?;
    }
    master.tell(0x7103, &[&npc[..], &id(&master)].concat()).await?;
    master.hear(0xB103, "a second transfer by the old master", |body| body[0] == 2).await?;
    keeper.tell(0x70F4, &text(&master.name)).await?;
    keeper.success(0xB0F4, "the expelled member").await?;
    master.hear(0x38F5, "the own expulsion", |body| body[0] == 3).await?;
    for person in [master, keeper, rival] {
        person.leave();
    }
    Ok(())
}

/// One member uses the storage and the other one is told who it is.
async fn storage<'a>(world: &'a World, master: &mut Person<'a>, keeper: &mut Person<'a>, fighter: &mut Person<'a>, guild: i32) -> Done {
    let npc = keeper.select(world.manager.0).await?;
    fighter.select(world.manager.0).await?;
    fighter.tell(0x7250, &npc).await?;
    fighter.hear(0xB250, "the storage without the right", |body| body[0] == 2).await?;
    keeper.tell(0x7250, &npc).await?;
    keeper.success(0xB250, "the open storage").await?;
    keeper.tell(0x7252, &npc).await?;
    keeper.exact(0x3253, "the empty storage", &0u64.to_le_bytes()).await?;
    keeper.hear(0x3254, "the end of the content", |_| true).await?;
    keeper.skip(0xB034);
    keeper.peer.bag(0x20, &1234u64.to_le_bytes()).await?;
    keeper.hear(0xB034, "the stored gold", |body| body.starts_with(&[1, 0x20])).await?;
    keeper.peer.bag(0x1E, &[&[20, 0][..], &npc].concat()).await?;
    keeper.hear(0xB034, "the stored item", |body| body.starts_with(&[1, 0x1E])).await?;
    let used = [&refused(0x4c48)[..], &text(&keeper.name)].concat();
    master.tell(0x7250, &npc).await?;
    master.exact(0xB250, "the storage in use", &used).await?;
    keeper.tell(0x7251, &npc).await?;
    keeper.success(0xB251, "the closed storage").await?;
    master.tell(0x7250, &npc).await?;
    master.success(0xB250, "the storage after the other one").await?;
    master.tell(0x7252, &npc).await?;
    master.exact(0x3253, "the gold of the other one", &1234u64.to_le_bytes()).await?;
    master.hear(0x3254, "the end of the content", |_| true).await?;
    master.skip(0xB034);
    master.peer.bag(0x21, &1234u64.to_le_bytes()).await?;
    master.hear(0xB034, "the gold from the storage", |body| body.starts_with(&[1, 0x21])).await?;
    master.peer.bag(0x1F, &[&[0, 24][..], &npc].concat()).await?;
    master.hear(0xB034, "the item from the storage", |body| body.starts_with(&[1, 0x1F])).await?;
    master.tell(0x7251, &npc).await?;
    master.success(0xB251, "the closed storage").await?;
    let left = number(world, "SELECT count(*) FROM local_guild_storage_items WHERE guild_id=$1", guild).await?;
    check(left == 0, "the item is still in the storage")
}

async fn war<'a>(
    world: &'a World,
    master: &mut Person<'a>,
    rival: &mut Person<'a>,
    fighter: Person<'a>,
    victim: Person<'a>,
    guilds: [i32; 2],
) -> Done {
    // Ten minutes, 5,000 points, no gold.
    let terms = [&[0][..], &(10u32 << 20).to_le_bytes(), &[1], &0u32.to_le_bytes()].concat();
    master.tell(0x7110, &[&text("SocialDusk")[..], &terms].concat()).await?;
    rival.exact(0x3080, "the declaration", &[&[10][..], &master.uid(), &text("SocialDawn"), &terms].concat()).await?;
    rival.tell(0x3080, &YES).await?;
    master.success(0xB110, "the agreed war").await?;
    let start = master.hear(0x38F5, "the war", |body| body[0] == 0x19).await?;
    let number_of_war = start[1..5].to_vec();
    rival.hear(0x38F5, "the war of the other side", |body| body[0] == 0x19 && body[1..5] == number_of_war).await?;
    // Allies and enemies exclude each other.
    master.target(rival.uid()).await?;
    master.tell(0x70FB, &rival.uid()).await?;
    master.exact(0xB0FB, "an alliance with the enemy", &refused(0x4c3a)).await?;

    let (one, two) = tokio::join!(fighter.again(world.field, 2000), victim.again(beside(world.field, 2.0), 1));
    let (mut fighter, mut victim) = (one?, two?);
    for person in [&mut fighter, &mut victim] {
        person.hear(0x3109, "the war after the login", |body| body.first() == Some(&1) && body[1..5] == number_of_war).await?;
    }
    fighter.sees(victim.uid()).await?;
    let target = u32::from_le_bytes(victim.uid());
    fighter.fight(target, |person| person.peer.view.lock().unwrap().log.iter().any(|(code, body)| *code == 0x38F5 && body[0] == 0x1d)).await?;
    // Level 60, ten points for each.
    for (person, side) in [(&mut *master, 1u8), (&mut fighter, 1), (&mut *rival, 2), (&mut victim, 2)] {
        person.hear(0x38F5, "the kill", |body| body[0] == 0x1d && body[1] == side && body[2..6] == number_of_war && body[6..10] == 600u32.to_le_bytes()).await?;
    }
    rival.tell(0x7112, &number_of_war).await?;
    rival.success(0xB112, "giving up").await?;
    for person in [&mut *master, &mut fighter, &mut *rival, &mut victim] {
        person.hear(0x38F5, "the last minute", |body| body[0] == 0x1a && body[1..5] == number_of_war).await?;
    }
    let over = [&[0x1c][..], &number_of_war, &guilds[0].to_le_bytes()].concat();
    tokio::try_join!(
        master.within(80, 0x38F5, "the end of the war", |body| body == over),
        rival.within(80, 0x38F5, "the end of the war", |body| body == over),
        fighter.within(80, 0x38F5, "the end of the war", |body| body == over),
        victim.within(80, 0x38F5, "the end of the war", |body| body == over),
    )?;
    let end = Instant::now() + Duration::from_secs(10);
    while number(world, "SELECT count(*) FROM local_guild_war WHERE ended_at IS NULL AND guild_a=$1 OR ended_at IS NULL AND guild_b=$1", guilds[0]).await? > 0 {
        check(Instant::now() < end, "the end of the war was not stored")?;
        sleep(Duration::from_millis(100)).await;
    }
    fighter.leave();
    victim.leave();
    Ok(())
}

/// The master is away for 46 days. The members choose another one.
async fn election(world: &World) -> Done {
    let spot = beside(world.manager.1, 4.0);
    for player in 13..16 {
        level(world, player, 60).await?;
    }
    let mut master = Person::enter(world, 13, spot, 300).await?;
    let mut one = Person::enter(world, 14, spot, 300).await?;
    let mut two = Person::enter(world, 15, spot, 300).await?;
    let guild = found(&mut master, "SocialVote").await?;
    recruit(&mut master, &mut one, "SocialVote").await?;
    recruit(&mut master, &mut two, "SocialVote").await?;
    let npc = one.select(world.manager.0).await?;
    two.select(world.manager.0).await?;
    one.tell(0x7105, &npc).await?;
    one.exact(0xB105, "a vote while the master is here", &refused(0x4c33)).await?;
    let (absent, winner) = (master.id, one.id);
    master.leave();
    world.place(13, spot, 300).await?;
    sqlx::query("UPDATE characters SET last_logout=now()-interval '46 days' WHERE id=$1").bind(absent).execute(&world.pool).await?;
    one.tell(0x7105, &npc).await?;
    one.success(0xB105, "the vote").await?;
    let started = one.hear(0x3908, "the vote", |body| body[0] == 1).await?;
    let key = started[1..5].to_vec();
    two.hear(0x3908, "the vote of the other", |body| body[0] == 1 && body[1..5] == key).await?;
    for person in [&mut one, &mut two] {
        person.tell(0x7106, &key).await?;
        let list = person.hear(0xB106, "the candidates", |body| body[0] == 1).await?;
        // The absent master is no candidate.
        let seats: Vec<i32> = list[10..].chunks_exact(5).map(|row| i32::from_le_bytes(row[..4].try_into().unwrap())).collect();
        check(seats.len() == 2 && !seats.contains(&absent), format!("the candidates are {seats:?}"))?;
        let place = seats.iter().position(|seat| *seat == winner).ok_or("no such candidate")? as u8;
        person.tell(0x7107, &[&npc[..], &key, &[place]].concat()).await?;
        person.success(0xB107, "the vote").await?;
    }
    for person in [&mut one, &mut two] {
        person.hear(0x3908, "two votes", |body| body[0] == 4 && body[7] == 2).await?;
    }
    println!("SOCIAL vote takes ten minutes");
    let end = [&[3][..], &key, &[1], &winner.to_le_bytes()].concat();
    tokio::try_join!(
        one.within(630, 0x3908, "the result", |body| body == end),
        two.within(630, 0x3908, "the result", |body| body == end),
    )?;
    for person in [&mut one, &mut two] {
        person.hear(0x3101, "the elected master", |body| roster(body).get(&winner).is_some_and(|row| row.rank == 0)).await?;
    }
    let stored = number(world, "SELECT character_id::bigint FROM local_guild_member WHERE guild_id=$1 AND grade=3", guild).await?;
    check(stored == i64::from(winner), "the elected master is not stored")?;
    one.leave();
    two.leave();
    Ok(())
}

async fn academy(world: &World) -> Done {
    let spot = beside(world.keeper.1, 3.0);
    // The guardian, an apprentice and an assistant.
    for (player, own) in [(16, 60), (17, 20), (18, 45)] {
        level(world, player, own).await?;
    }
    let mut guardian = Person::enter(world, 16, spot, 300).await?;
    let mut pupil = Person::enter(world, 17, spot, 300).await?;
    let mut helper = Person::enter(world, 18, spot, 300).await?;
    let npc = guardian.select(world.keeper.0).await?;
    let before = gold(world, guardian.id).await?;
    guardian.tell(0x7470, &npc).await?;
    let founded = guardian.hear(0xB470, "the new academy", |_| true).await?;
    check(founded[0] == 1, format!("no academy: {}", super::hex(&founded)))?;
    check(gold(world, guardian.id).await? == before - 100_000, "the fee is wrong")?;
    for other in [&mut pupil, &mut helper] {
        guardian.target(other.uid()).await?;
        guardian.tell(0x7472, &other.uid()).await?;
        other.exact(0x3080, "the academy question", &[&[9][..], &guardian.uid(), &text(&guardian.name)].concat()).await?;
        other.tell(0x3080, &YES).await?;
        guardian.success(0xB472, "the new member").await?;
        other.hear(0x3C80, "the own academy", |body| body[..2] == [10, 1]).await?;
        guardian.hear(0x3C80, "the member in the list", |body| body[0] == 2).await?;
    }
    guardian.tell(0x7477, &[wide("Lessons"), wide("Every evening")].concat()).await?;
    guardian.success(0xB477, "the notice").await?;
    let notice = [&[7][..], &wide("Lessons"), &wide("Every evening")].concat();
    pupil.hear(0x3C80, "the notice of the guardian", |body| body == notice).await?;
    pupil.tell(0x7475, &[4]).await?;
    pupil.exact(0xB475, "a graduation below level 40", &refused(0x681a)).await?;
    pupil.tell(0x7474, &[]).await?;
    pupil.exact(0xB474, "leaving on the first day", &refused(0x6821)).await?;
    // The way to level 40 takes days.
    let student = pupil.id.to_le_bytes();
    pupil.leave();
    world.place(17, spot, 300).await?;
    level(world, 17, 40).await?;
    pupil = Person::enter(world, 17, spot, 300).await?;
    pupil.hear(0x3C81, "the academy after the login", |_| true).await?;
    // The list can come a moment before the own place is read again.
    sleep(Duration::from_secs(1)).await;
    guardian.skip(0x3C80);
    helper.skip(0x3C80);
    pupil.tell(0x7475, &[4]).await?;
    pupil.success(0xB475, "the graduation").await?;
    // Joined with 20: 20 points for the guardian and 2 for each assistant.
    let points = |person: &Person, points: u32| [&[5][..], &person.id.to_le_bytes(), &[3], &points.to_le_bytes()].concat();
    let (first, second) = (points(&guardian, 20), points(&helper, 2));
    for person in [&mut guardian, &mut helper] {
        let from = person.read[&0x3C80];
        for (what, wanted) in [("the graduate", [&[4][..], &student, &[0]].concat()), ("the honor", first.clone()), ("the honor of the assistant", second.clone())] {
            person.read.insert(0x3C80, from);
            person.hear(0x3C80, what, |body| body == wanted).await?;
        }
    }
    pupil.hear(0x3C80, "the own graduation", |body| body[0] == 4).await?;
    let rated = number(world, "SELECT evaluation::bigint FROM local_academy_standing WHERE character_id=$1", guardian.id).await?;
    check(rated == 4, format!("the evaluation is {rated}"))?;
    pupil.tell(0x7475, &[4]).await?;
    pupil.hear(0xB475, "a second graduation", |body| body[0] == 2).await?;

    // Without a place the list is empty. After three more graduates and a night it has one row.
    guardian.select(world.keeper.0).await?;
    guardian.tell(0x7478, &npc).await?;
    guardian.exact(0xB478, "the empty ranking", &[1, 0]).await?;
    sqlx::query("UPDATE local_academy_standing SET evaluation=16 WHERE character_id=$1").bind(guardian.id).execute(&world.pool).await?;
    sqlx::query("UPDATE local_academy_ranking_day SET day=day-1").execute(&world.pool).await?;
    guardian.within(80, 0x3C80, "the grade of the first place", |body| body == [12, 1]).await?;
    guardian.tell(0x7478, &npc).await?;
    let row = [&[1, 1][..], &1u32.to_le_bytes(), &[1], &text(&guardian.name), &[60, 60], &1u32.to_le_bytes(), &text("")].concat();
    guardian.exact(0xB478, "the ranking", &row).await?;
    guardian.tell(0x7471, &[]).await?;
    guardian.hear(0xB471, "disbanding in the first week", |body| body.starts_with(&[2, 0x1d, 0x68])).await?;
    for person in [guardian, pupil, helper] {
        person.leave();
    }
    Ok(())
}
