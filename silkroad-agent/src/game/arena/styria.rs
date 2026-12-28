//! Hunter versus Thief match. World effects are applied by the arena runner.
use super::flag::Thing;
use super::maps::Spot;
use super::matches::{Act, Member, Object, Outcome, Place};
use crate::comp::{
    exp::Leveled, gold::GoldPouch, inventory::PlayerInventory, net::Client, player::Player, pos::Position,
};
use crate::game::events::rewards::Reward;
use crate::game::inventory::checkout::{Draft, Progress, Receipt, Store};
use crate::game::jobs::{self, Career};
use crate::world::WorldData;
use bevy::prelude::*;
use rand::RngExt;
use silkroad_protocol::battle_arena::{ArenaPayout, BattleArenaEvent, BattleArenaNotice};
use std::time::Duration;

pub(super) fn enough(counts: [usize; 2]) -> bool {
    counts.into_iter().all(|n| (10..=100).contains(&n))
}

// Local placements around the perpendicular bisector of the two gates.
pub(super) const CAMPS: [Spot; 2] = [(32242, 830., -1832., 80.), (31985, 920., -1832., 1810.)];
const CHESTS: [Spot; 3] = [
    (31985, 1835., -1832., 1914.),
    (31985, 1836., -1832., 1570.),
    (32241, 1834., -1832., 340.),
];
const JARS: [Spot; 4] = [
    (31985, 1380., -1832., 1620.),
    (32242, 360., -1832., 280.),
    (31986, 360., -1832., 1620.),
    (32241, 1380., -1832., 280.),
];

struct Opening {
    player: Entity,
    here: Position,
    end: Duration,
}
#[derive(Default)]
struct BoxState {
    id: u32,
    at: Option<Spot>,
    next: Duration,
    opening: Option<Opening>,
}

#[derive(Default)]
pub(super) struct Clash {
    boxes: [BoxState; 2],
    wave: u64,
    pub departed: [u32; 2],
    pub lost: std::collections::HashSet<Entity>,
}

impl Clash {
    pub fn objects(&self) -> Vec<Object> {
        self.boxes
            .iter()
            .zip([40460, 40463])
            .filter_map(|(b, ref_id)| {
                Some(Object {
                    thing: Thing::Treasure(b.id),
                    ref_id,
                    at: Place::Fixed(b.at?),
                })
            })
            .collect()
    }

    pub fn open(&mut self, id: u32, player: Entity, here: Position, now: Duration) -> bool {
        if self
            .boxes
            .iter()
            .any(|b| b.opening.as_ref().is_some_and(|o| o.player == player))
        {
            return false;
        }
        let Some(b) = self
            .boxes
            .iter_mut()
            .find(|b| b.id == id && b.at.is_some() && b.opening.is_none())
        else {
            return false;
        };
        b.opening = Some(Opening {
            player,
            here,
            end: now + Duration::from_secs(5),
        });
        true
    }

    pub fn track(&mut self, player: Entity, here: Position) {
        for b in &mut self.boxes {
            b.opening.take_if(|o| o.player == player && here.gap_to(&o.here) > 25.);
        }
    }

    pub fn disrupt(&mut self, player: Entity) {
        for b in &mut self.boxes {
            b.opening.take_if(|o| o.player == player);
        }
    }

    pub fn advance(
        &mut self,
        game: u64,
        now: Duration,
        elapsed: Duration,
        scores: [u32; 2],
        members: &mut [Member],
        acts: &mut Vec<Act>,
    ) -> bool {
        let wave = elapsed.as_secs() / 360;
        if wave > self.wave {
            self.wave = wave;
            for side in 0..2 {
                if scores[side] <= scores[1 - side] {
                    acts.push(Act::Comeback(game, side));
                }
            }
        }
        let mut changed = false;
        for (idx, b) in self.boxes.iter_mut().enumerate() {
            if b.at.is_none() && now >= b.next {
                let places = if idx == 0 { &CHESTS[..] } else { &JARS[..] };
                b.id = if b.id == 0 { idx as u32 + 1 } else { b.id + 2 };
                b.at = Some(places[rand::rng().random_range(0..places.len())]);
            }
            let Some(o) = b.opening.as_ref() else { continue };
            let Some(m) = members.iter_mut().find(|m| m.player == o.player && m.alive && m.loaded) else {
                b.opening = None;
                continue;
            };
            if now < o.end {
                continue;
            }
            b.opening = None;
            b.at = None;
            b.next = now + Duration::from_secs(30);
            if idx == 0 {
                changed = true;
                m.score += 200;
                acts.push(Act::Battle(
                    m.player,
                    BattleArenaEvent::Notice(BattleArenaNotice::PointsGained { points: 200 }),
                ));
            } else if rand::rng().random_bool(0.5) {
                acts.push(Act::Jar(m.player));
            }
        }
        changed
    }
}

#[derive(Component)]
pub(super) struct Prize {
    pub outcome: Outcome,
    pub team: usize,
}
#[derive(Component)]
pub(super) struct Jar;

fn payout(level: u8, outcome: Outcome) -> (u32, u8, u8) {
    let base =
        [160, 380, 670, 1200, 1680, 2500, 3530, 4600, 6100, 8320, 11040, 150800][usize::from(level.min(110) / 10)];
    match outcome {
        Outcome::Win => (base * 20, 5, 1),
        Outcome::Loss => (base * 3, 1, 0),
        Outcome::Draw => (base * 6, 2, 0),
    }
}

fn prize_for(prize: &Prize, level: u8, client_table: bool) -> (u32, u8, u8, &'static str) {
    let codes = ["ITEM_TRADE_BLUESTONE", "ITEM_TRADE_BLACKSTONE"];
    if client_table {
        let (exp, stones, runes) = payout(level, prize.outcome);
        return (exp, stones, runes, codes[prize.team]);
    }
    match prize.outcome {
        Outcome::Win => (92_000, 5, 1, codes[1]),
        Outcome::Loss | Outcome::Draw => (5_040, 1, 0, codes[0]),
    }
}

pub(super) fn settle(
    settings: Res<crate::config::GameConfig>,
    mut players: Query<
        (
            Entity,
            &Client,
            &Player,
            &Leveled,
            &Career,
            &mut PlayerInventory,
            &GoldPouch,
            Option<&Prize>,
        ),
        Or<(With<Prize>, With<Jar>)>,
    >,
    mut store: Store,
    mut commands: Commands,
) {
    for (entity, client, player, level, career, mut bag, gold, prize) in &mut players {
        if bag.busy() {
            continue;
        }
        let mut draft = Draft::new(&bag, *gold);
        let mut give = |code, count| {
            Reward::item(code, count, 1.)
                .give(&mut draft, WorldData::items())
                .is_ok()
        };
        let result = if let Some(prize) = prize {
            commands.entity(entity).remove::<Prize>();
            let (job_exp, stones, runes, code) = prize_for(prize, career.level(), settings.arena.styria_client_rewards);
            let fits = bag.empty_slot().is_some()
                && give(code, stones.into())
                && (runes == 0
                    || (give("ITEM_MALL_TRADE_MAGICRUNE_SEAL", 1) && give("ITEM_MALL_TRADE_STRENTHRUNE_SEAL", 1)));
            if !fits {
                draft = Draft::new(&bag, *gold);
            }
            if let Some(g) = jobs::for_quest(career, job_exp.into(), level.current_level()) {
                draft.progress = Some(Progress::Styria(jobs::Gain {
                    before: g.before,
                    after: g.after,
                }));
            }
            let payout = ArenaPayout::Styria {
                result: prize.outcome.battle(),
                job_exp: if draft.progress.is_some() { job_exp } else { 0 },
                stones: if fits { stones } else { 0 },
                magic: if fits { runes } else { 0 },
                reinforcement: if fits { runes } else { 0 },
            };
            // A full bag at the job cap leaves no inventory or XP writes to commit.
            // The match still ended and a win still counts.
            if !fits && draft.progress.is_none() {
                if prize.outcome == Outcome::Win {
                    commands.write_message(crate::game::titles::Achieved {
                        player: entity,
                        deed: crate::game::titles::catalog::Deed::StyriaWin,
                    });
                }
                client.send(BattleArenaEvent::Finished(payout));
                continue;
            }
            Some(payout)
        } else {
            commands.entity(entity).remove::<Jar>();
            if !give("ITEM_ETC_JOBEXP_STONE", 1) {
                continue;
            }
            None
        };
        store.submit(entity, player, &mut bag, draft, Receipt::Styria(result), client);
    }
}

// A respawn begins inside its own gate. An outside step can never enter either camp.
use crate::comp::monster::SpawnedBy;
use crate::game::contest::{ContestKind, Contests};
use silkroad_game_base::{GlobalLocation, LocalLocation};
fn gate(point: GlobalLocation) -> Option<usize> {
    if !matches!(point.region().id(), 31985 | 31986 | 32241 | 32242) {
        return None;
    }
    [(32242, 1243., 7.), (31985, 507., 1902.)]
        .iter()
        .position(|&(id, x, z)| {
            let centre = LocalLocation(silkroad_definitions::Region::new(id), cgmath::Vector2::new(x, z)).to_global();
            let delta = point.0 - centre.0;
            delta.x * delta.x + delta.y * delta.y <= 200. * 200.
        })
}
pub(super) fn safe(point: GlobalLocation) -> bool {
    gate(point).is_some()
}
pub(crate) fn forbidden(from: GlobalLocation, to: GlobalLocation) -> bool {
    gate(to).is_some_and(|team| gate(from) != Some(team))
}

pub(crate) fn permits(origin: Option<&SpawnedBy>, contests: Option<&Contests>) -> bool {
    match origin {
        Some(SpawnedBy::Styria { game, team }) => {
            contests.and_then(|c| c.side(ContestKind::Arena, *game)) == Some((*team).into())
        },
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::contest::Side;
    fn location(id: u16, x: f32, z: f32) -> GlobalLocation {
        LocalLocation(silkroad_definitions::Region::new(id), cgmath::Vector2::new(x, z)).to_global()
    }
    #[test]
    fn job_war_table_and_limits() {
        let winner = Prize {
            outcome: Outcome::Win,
            team: 0,
        };
        assert_eq!(prize_for(&winner, 40, false), (92000, 5, 1, "ITEM_TRADE_BLACKSTONE"));
        assert_eq!(prize_for(&winner, 40, true), (33600, 5, 1, "ITEM_TRADE_BLUESTONE"));
        assert_eq!(payout(70, Outcome::Win), (92000, 5, 1));
        assert_eq!(payout(49, Outcome::Loss), (5040, 1, 0));
        assert_eq!(payout(70, Outcome::Draw), (27600, 2, 0));
        for (counts, ok) in [
            ([10, 10], true),
            ([10, 100], true),
            ([9, 100], false),
            ([100, 101], false),
        ] {
            assert_eq!(enough(counts), ok);
        }
    }
    #[test]
    fn two_gates_and_team_only_monsters() {
        let spawn = location(32242, 1243., 7.);
        let road = location(32242, 901., 8.);
        assert!(safe(spawn));
        assert!(!forbidden(spawn, road));
        assert!(forbidden(road, spawn));
        assert!(forbidden(road, location(31985, 507., 1902.)));
        let mut sides = Contests::default();
        let mob = SpawnedBy::Styria { game: 5, team: 1 };
        for (id, side, allowed) in [(4, 1, false), (5, 0, false), (5, 1, true)] {
            sides.join(Side {
                kind: ContestKind::Arena,
                id,
                side,
            });
            assert_eq!(permits(Some(&mob), Some(&sides)), allowed);
        }
    }
    #[test]
    fn contested_chest_interrupt_then_complete_once_and_comeback_waves() {
        let p = Entity::from_raw_u32(10).unwrap();
        let q = Entity::from_raw_u32(11).unwrap();
        let here = Position::new(
            location(31985, 1835., 1914.).with_y(-1832.),
            silkroad_game_base::Heading::from(0u16),
        );
        let mut member = Member::new(p, 1, 1, 10, "a".into());
        member.loaded = true;
        let mut members = [member];
        let mut c = Clash::default();
        let mut out = vec![];
        let t = Duration::from_secs;
        c.advance(9, t(0), t(0), [0, 0], &mut members, &mut out);
        assert!(c.open(1, p, here, t(0)));
        assert!(!c.open(1, q, here, t(1)));
        c.disrupt(p);
        assert!(c.open(1, p, here, t(2)));
        for (n, expected) in [(6, 0), (7, 200), (8, 200), (360, 200), (361, 200), (720, 200)] {
            c.advance(
                9,
                t(n),
                t(n),
                if n < 720 { [200, 0] } else { [200, 200] },
                &mut members,
                &mut out,
            );
            assert_eq!(members[0].score, expected);
        }
        let waves: Vec<_> = out
            .iter()
            .filter_map(|a| if let Act::Comeback(9, s) = a { Some(*s) } else { None })
            .collect();
        assert_eq!(waves, vec![1, 0, 1]);
        assert!(!c.open(1, p, here, t(721)));
    }
    #[test]
    #[ignore = "requires local 1.696 navigation"]
    fn packed_styria_objective_ground() {
        let media = std::path::PathBuf::from(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap());
        let data =
            pk2_sync::sync::readonly::Pk2::open_readonly(media.with_file_name("Data.pk2"), crate::world::BLOWFISH_KEY)
                .unwrap();
        let mesh =
            silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&data, super::super::maps::contains).unwrap();
        let nav = crate::ext::Navmesh::from(mesh);
        let mut missing = 0;
        for (r, x, y, z) in CAMPS.into_iter().chain(CHESTS).chain(JARS) {
            let height = nav.walkable_height_near(location(r, x, z), y);
            eprintln!("{r} {x} {z} {height:?}");
            if height.is_none() {
                missing += 1;
            }
        }
        assert_eq!(missing, 0);
    }
}

#[tokio::test]
#[ignore = "local 1.696 archives and isolated database"]
async fn packed_styria_checkout() -> Result<(), sqlx::Error> {
    use crate::game::inventory::checkout::persist_test_draft;
    let items = crate::world::packed_test_items();
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap())
        .await?;
    sqlx::raw_sql(
        "SET search_path=pg_temp,pg_catalog;
        CREATE TEMP TABLE characters(id int PRIMARY KEY, user_id int, deletion_end timestamp, gold bigint);
        CREATE TEMP TABLE character_jobs(character_id int PRIMARY KEY, level smallint, exp bigint);
        CREATE TEMP TABLE character_items (
            character_id int, slot smallint, item_obj_id int, upgrade_level smallint,
            variance bigint, amount smallint, durability int, magic bigint[], advanced smallint,
            sockets bigint[], PRIMARY KEY(character_id,slot));
        INSERT INTO characters VALUES(1,5,NULL,100);
        INSERT INTO character_jobs VALUES(1,70,50)",
    )
    .execute(&pool)
    .await?;
    let live = crate::game::spend_item::bag(&[]);
    let mut draft = Draft::new(&live, GoldPouch::new(100));
    for (code, count) in [
        ("ITEM_TRADE_BLACKSTONE", 5),
        ("ITEM_MALL_TRADE_MAGICRUNE_SEAL", 1),
        ("ITEM_MALL_TRADE_STRENTHRUNE_SEAL", 1),
        ("ITEM_ETC_JOBEXP_STONE", 1),
        ("ITEM_TRADE_BLUESTONE", 1),
    ] {
        assert!(Reward::item(code, count, 1.).give(&mut draft, items).is_ok(), "{code}");
    }
    let gain = jobs::Gain {
        before: (70, 50),
        after: (70, 92050),
    };
    draft.progress = Some(Progress::Styria(gain));
    persist_test_draft(&pool, &live, &mut draft).await?;
    let rows = sqlx::query_as::<_, (i32, i16)>("SELECT item_obj_id,amount FROM character_items ORDER BY item_obj_id")
        .fetch_all(&pool)
        .await?;
    assert_eq!(rows, [(35025, 1), (35026, 5), (35135, 1), (35141, 1), (40581, 1)]);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT exp FROM character_jobs")
            .fetch_one(&pool)
            .await?,
        92050
    );
    Ok(())
}
