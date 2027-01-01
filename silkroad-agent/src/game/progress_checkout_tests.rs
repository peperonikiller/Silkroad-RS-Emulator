use super::*;
use crate::game::crafting::{self, KnownRecipes};
use crate::game::withdrawal;
use crate::persistence::ProgressHold;
use std::sync::Arc;
use tokio::runtime::Runtime;

fn run(progress: Progress, outcome: Outcome) -> (App, Entity) {
    let runtime = Arc::new(Runtime::new().unwrap());
    let tasks = TaskCreator::from(runtime.clone());
    let _guard = runtime.enter();
    let mut app = App::new();
    app.init_resource::<Pending>()
        .init_resource::<Time>()
        .init_resource::<VitalWrites>()
        .add_message::<ClientDisconnectedEvent>()
        .add_systems(Update, finish);
    let mut bag = PlayerInventory::for_test(20);
    let mut draft = Draft::new(&bag, GoldPouch::new(500));
    draft.gold.spend(100);
    draft.progress = Some(progress.clone());
    bag.quest_pending = true;
    let entity = app
        .world_mut()
        .spawn((
            bag,
            GoldPouch::new(500),
            // 30 points were gained while the transaction ran.
            SP::new(1030),
            SkillBook::new(&[(10, 3)]),
            MasteryKnowledge::new(&[(257, 9)]),
            KnownRecipes::default(),
            crate::comp::player::StatPoints::new(silkroad_game_base::Stats::new(80, 70), 2),
            ProgressHold::new(&SP::new(1000)),
        ))
        .id();
    let receipt = match progress {
        Progress::Recipe { recipe } => Receipt::Crafting(crafting::Reply::Learned { recipe, code: String::new() }),
        _ => Receipt::Withdrawal(withdrawal::Reply::Skill { skill: 101 }),
    };
    let write = ProgressionWrites::default()
        .enqueue_wallet(&mut app.world_mut().resource_mut::<VitalWrites>(), &tasks, 1, 11, async { outcome })
        .unwrap();
    app.world_mut().resource_mut::<Pending>().0.push(Order { entity, draft, receipt, write, discarding: false });
    let start = std::time::Instant::now();
    while app.world().resource::<Pending>().0.first().is_some_and(|order| !order.discarding) {
        assert!(start.elapsed() < Duration::from_secs(5));
        app.update();
        std::thread::yield_now();
    }
    (app, entity)
}

type State = (u64, u32, Vec<(u32, u8)>, Option<u8>, bool);

fn state(app: &App, entity: Entity) -> State {
    let player = app.world().entity(entity);
    (
        player.get::<GoldPouch>().unwrap().amount(),
        player.get::<SP>().unwrap().current(),
        player.get::<SkillBook>().unwrap().entries().collect(),
        player.get::<MasteryKnowledge>().unwrap().level_of(257),
        player.contains::<ProgressHold>(),
    )
}

#[test]
fn progress_changes_only_after_the_commit_and_keeps_later_gains() {
    let skill = |to| Progress::Skill { group: 10, from: 3, to, refund: 320, sp: 1320 };
    let mastery = Progress::Mastery { mastery: 257, to: 4, refund: 50, sp: 1050 };
    let (app, player) = run(skill(1), Outcome::Saved);
    assert_eq!(state(&app, player), (400, 1350, vec![(10, 1)], Some(9), false));
    let (mut app, player) = run(skill(0), Outcome::Saved);
    assert_eq!(state(&app, player), (400, 1350, vec![], Some(9), false));
    let mut book = app.world_mut().get_mut::<SkillBook>(player).unwrap();
    assert!(silkroad_game_base::ChangeTracked::changes(&mut *book).is_empty(), "it is stored already");
    let reset = Progress::Reset { skills: vec![(10, 3)], masteries: vec![257], refund: 400, sp: 1400 };
    let (app, player) = run(reset.clone(), Outcome::Saved);
    assert_eq!(state(&app, player), (400, 1430, vec![], Some(0), false));
    let (app, player) = run(mastery.clone(), Outcome::Saved);
    assert_eq!(state(&app, player), (400, 1080, vec![(10, 3)], Some(4), false));
    for progress in [skill(1), mastery, reset] {
        let (app, player) = run(progress.clone(), Outcome::RolledBack);
        assert_eq!(state(&app, player), (500, 1030, vec![(10, 3)], Some(9), false));
        // Unknown result: nothing moves, and the final save must leave it out.
        let (app, player) = run(progress, Outcome::Reload);
        assert_eq!(state(&app, player), (500, 1030, vec![(10, 3)], Some(9), true));
        assert!(app.world().get::<PlayerInventory>(player).unwrap().busy());
    }
}

#[test]
fn spent_stat_points_become_free_only_after_the_commit() {
    let reset = Progress::Stats {
        strength: 30, intelligence: 5, left: SavedStats { strength: 50, intelligence: 65, points: 37 },
    };
    for (outcome, expected) in
        [(Outcome::Saved, (50, 65, 37)), (Outcome::RolledBack, (80, 70, 2)), (Outcome::Reload, (80, 70, 2))]
    {
        let (app, player) = run(reset.clone(), outcome);
        let points = app.world().get::<crate::comp::player::StatPoints>(player).unwrap();
        assert_eq!((points.stats().strength(), points.stats().intelligence(), points.remaining_points()), expected);
    }
}

#[test]
fn a_learned_recipe_leaves_the_hold_of_a_contribution_alone() {
    let (app, player) = run(Progress::Recipe { recipe: 5 }, Outcome::Saved);
    assert_eq!(state(&app, player), (400, 1030, vec![(10, 3)], Some(9), true));
}

#[test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL, temporary tables only"]
fn progress_and_gold_are_stored_together_or_not_at_all() -> Result<(), sqlx::Error> {
    Runtime::new().unwrap().block_on(async {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .after_connect(|conn, _| {
                Box::pin(async move {
                    sqlx::query("SET search_path=pg_temp,pg_catalog").execute(conn).await?;
                    Ok(())
                })
            })
            .connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap())
            .await?;
        sqlx::raw_sql(
            "CREATE TEMP TABLE characters (id int PRIMARY KEY, user_id int, deletion_end timestamp, gold bigint, sp int);
             CREATE TEMP TABLE character_skills (character_id int, skill_group_id int, level smallint,
                PRIMARY KEY (skill_group_id, character_id));
             CREATE TEMP TABLE character_masteries (character_id int, mastery_id int, level smallint,
                PRIMARY KEY (character_id, mastery_id));
             INSERT INTO characters VALUES (11, 1, NULL, 2000, 5);
             INSERT INTO character_skills VALUES (11, 10, 3), (11, 20, 1), (11, 30, 2), (11, 40, 1)",
        )
        .execute(&pool)
        .await?;
        let schema = include_str!("../../../migrations/20261227000014_crafting.sql");
        sqlx::raw_sql(&schema.replace("CREATE TABLE", "CREATE TEMP TABLE")).execute(&pool).await?;
        sqlx::raw_sql(include_str!("../../../migrations/20261231230000_recipe_cooldowns.sql")).execute(&pool).await?;
        let schema = include_str!("../../../migrations/20261231231500_stall_decorations.sql");
        sqlx::raw_sql(&schema.replace("CREATE TABLE", "CREATE TEMP TABLE")).execute(&pool).await?;
        let schema = include_str!("../../../migrations/20261231237000_collection_books.sql");
        sqlx::raw_sql(&schema.replace("CREATE TABLE", "CREATE TEMP TABLE")).execute(&pool).await?;
        let bag = PlayerInventory::for_test(20);
        let mut gold = 2000;
        let later = chrono::Utc::now().timestamp() + 3600;
        for (progress, stored) in [
            (Progress::Recipe { recipe: 5 }, true),
            (Progress::Recipe { recipe: 5 }, false),
            // The second use of one rest is refused, also when the first one is not known here.
            (Progress::RecipeUsed { recipe: 5, ready_at: later }, true),
            (Progress::RecipeUsed { recipe: 5, ready_at: later }, false),
            (Progress::RecipeUsed { recipe: 6, ready_at: later }, false),
            (Progress::StallDecoration(Decoration(3847)), true),
            (Progress::StallDecoration(Decoration(3848)), true),
            (Progress::Talisman(Talisman { theme: 1, page: 0 }), true),
            (Progress::Talisman(Talisman { theme: 1, page: 7 }), true),
            (Progress::Talisman(Talisman { theme: 1, page: 0 }), false),
            (Progress::Talisman(Talisman { theme: 4, page: 1 }), true),
            (Progress::Skill { group: 10, from: 2, to: 1, refund: 1, sp: 6 }, false),
            (Progress::Skill { group: 10, from: 3, to: 1, refund: 1, sp: 6 }, true),
            (Progress::Skill { group: 10, from: 1, to: 0, refund: 1, sp: 7 }, true),
            (Progress::Mastery { mastery: 257, to: 4, refund: 1, sp: 8 }, true),
            (Progress::Mastery { mastery: 257, to: 0, refund: 1, sp: 9 }, true),
            (Progress::Reset { skills: vec![(10, 1), (30, 2)], masteries: vec![257, 258], refund: 1, sp: 99 }, false),
            (Progress::Reset { skills: vec![(20, 1), (30, 2)], masteries: vec![257, 258], refund: 1, sp: 10 }, true),
            (Progress::Reset { skills: vec![], masteries: vec![257], refund: 0, sp: 10 }, true),
        ] {
            let mut draft = Draft::new(&bag, GoldPouch::new(gold));
            draft.gold.spend(100);
            draft.progress = Some(progress.clone());
            let outcome = Commit::prepare(1, 11, &bag, &mut draft).unwrap().write(&pool).await?;
            assert_eq!(matches!(outcome, Outcome::Saved), stored, "{progress:?}");
            gold -= if stored { 100 } else { 0 };
            let row: (i64, i64) = sqlx::query_as("SELECT gold, count(*) FROM characters GROUP BY gold").fetch_one(&pool).await?;
            assert_eq!(row, (gold as i64, 1), "{progress:?}");
        }
        let sp: i32 = sqlx::query_scalar("SELECT sp FROM characters").fetch_one(&pool).await?;
        let skills: i64 = sqlx::query_scalar("SELECT count(*) FROM character_skills").fetch_one(&pool).await?;
        let masteries: Vec<(i32, i16)> =
            sqlx::query_as("SELECT mastery_id, level FROM character_masteries ORDER BY mastery_id").fetch_all(&pool).await?;
        // Group 40 was not named by any change.
        assert_eq!((sp, skills), (10, 1));
        assert_eq!(masteries, [(257, 0), (258, 0)]);
        let decorations: Vec<i32> =
            sqlx::query_scalar("SELECT item_ref_id FROM character_stall_decorations").fetch_all(&pool).await?;
        assert_eq!(decorations, [3848]);
        let books: Vec<(i16, i32)> =
            sqlx::query_as("SELECT theme, pages FROM character_collections ORDER BY theme").fetch_all(&pool).await?;
        assert_eq!(books, [(1, 0x81), (4, 2)]);
        Ok(())
    })
}
