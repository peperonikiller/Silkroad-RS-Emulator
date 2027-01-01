//! Run only in a new, migrated portal_training_test database on loopback.
use super::*;
use crate::{population::LoginQueue, tasks::TaskCreator};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

pub(crate) fn exercise(app: &mut bevy::prelude::App, runtime: &Arc<tokio::runtime::Runtime>, pool: sqlx::PgPool) {
    let admin = Admin {
        loot: Default::default(),
        pool: pool.clone(),
        server: 1,
        cap: 110,
        jobs: true,
        crests: false,
        mastery_caps: [2, 2],
        shutdown: Default::default(),
        queue: app.world().resource::<LoginQueue>().clone(),
        tasks: TaskCreator::from(runtime.clone()),
        media: Default::default(),
        indexed: Default::default(),
    };
    let request = |v: Value| {
        let mut args = json!({"owner":1,"character":1,"op":"view"});
        args.as_object_mut().unwrap().extend(v.as_object().unwrap().clone());
        endpoint(State(admin.clone()), Json(serde_json::from_value(args).unwrap()))
    };
    let launch=runtime.block_on(async{
        sqlx::raw_sql("INSERT INTO servers(id,name,address,rpc_address,token) VALUES(1,'Fixture','localhost','localhost','fixture');
            INSERT INTO users(id,username,password) VALUES(1,'testpilot','unused');
            INSERT INTO user_servers(user_id,server_id,job) VALUES(1,1,1);
            INSERT INTO characters(id,charname,user_id,server_id,level,max_level,strength,intelligence,character_type,scale,sp,stat_points,region,x,y,z,return_teleport_id)
            VALUES(1,'TestPilot',1,1,70,70,89,89,1907,0,500000,6,25000,875,0,683,1);
            INSERT INTO character_masteries(character_id,mastery_id,level) VALUES(1,257,30);
            INSERT INTO character_items(character_id,item_obj_id,slot,amount) VALUES(1,61,19,4);
            INSERT INTO character_hunt(character_id,revision,settings) VALUES(1,1,'{}')").execute(&pool).await.unwrap();
        assert!(request(json!({"owner":2})).await.is_err());
        let view=request(json!({})).await.unwrap().0;
        assert_eq!(view["plus"],false);
        let stats=json!({"op":"str","target":2,"version":view["version"]});
        assert!(request(json!({"op":"int","target":7,"version":view["version"]})).await.is_err());
        let _ = request(stats.clone()).await.unwrap();
        assert!(request(stats).await.is_err());
        let view=request(json!({})).await.unwrap().0;
        assert_eq!((view["str"].as_i64(),view["points"].as_i64()),(Some(91),Some(4)));
        let _ = request(json!({"op":"mastery","target":257,"version":view["version"]})).await.unwrap();
        let view=request(json!({})).await.unwrap().0;
        assert_eq!(view["total"],31);
        let first=view["tree"].as_array().unwrap().iter().find(|v|v["can"]==true && v["type"]=="Attack" && v["need"].as_i64().unwrap()<10 && {
            let skill=WorldData::skills().find_id(v["next"].as_u64().unwrap() as u32).unwrap();
            WorldData::skills().iter().any(|s|s.group==skill.group && s.level==2 && s.mastery_level.is_some_and(|l|l.get()<=31) && !crate::agent::chain::is_follow_up(s.ref_id))
        }).unwrap();
        let _ = request(json!({"op":"skill","target":first["next"],"version":view["version"]})).await.unwrap();
        let view=request(json!({})).await.unwrap().0;
        let second=view["tree"].as_array().unwrap().iter().find(|v|v["id"]==first["next"]).unwrap();
        assert_eq!(second["can"],true);
        let settings=json!({"radius":30,"minutes":15,"minHp":0,"minMp":0,"pace":1000,"priority":"nearest","avoidBusy":true,
            "partyMobs":false,"defend":true,"ranks":[0,1],"monsters":[],"exclude":[],"loot":"all","items":[],"fullStop":false,
            "attack":"basic","buffs":false,"skills":[first["next"]],"buffSkills":[],"training":[6434.0,918.0],"destination":"world","autoStat":"int"});
        sqlx::query("UPDATE character_hunt SET settings=$1").bind(settings).execute(&pool).await.unwrap();
        let _ = request(json!({"op":"skill","target":second["next"],"version":view["version"]})).await.unwrap();
        let settings=sqlx::query_scalar::<_,Value>("SELECT settings FROM character_hunt").fetch_one(&pool).await.unwrap();
        assert_eq!(settings["skills"][0],second["next"]);
        let view=request(json!({})).await.unwrap().0;
        let launch=json!({"op":"launch","version":view["version"],"revision":2,"command":0});
        assert!(request(launch.clone()).await.is_err());
        sqlx::query("INSERT INTO character_boosters(character_id,kind,item_ref_id,percent,expires_at_ms)
            VALUES(1,4,24305,100,extract(epoch from now())*1000+600000)").execute(&pool).await.unwrap();
        launch
    });
    let result = runtime.spawn(request(launch));
    let start = Instant::now();
    let mut last = String::new();
    let mut stopping = false;
    let mut next = Duration::ZERO;
    while start.elapsed() < Duration::from_secs(150) {
        app.update();
        std::thread::sleep(Duration::from_millis(2));
        if start.elapsed() < next {
            continue;
        }
        next = start.elapsed() + Duration::from_millis(250);
        let status = runtime
            .block_on(
                sqlx::query_scalar::<_, Value>("SELECT status FROM character_hunt WHERE character_id=1")
                    .fetch_one(&pool),
            )
            .unwrap();
        let state = status["state"].as_str().unwrap_or_default();
        if last != state {
            eprintln!("Hunt state {state}");
            last = state.into();
        }
        if !stopping
            && status["offline"] == true
            && status["active"] == true
            && status["traveling"] == false
            && status["town"] == false
            && status["elapsed"].as_u64().unwrap_or_default() > 35
        {
            let world = app.world_mut();
            let Some(stats) = world.query::<&crate::comp::player::StatPoints>().iter(world).next() else {
                continue;
            };
            if stats.remaining_points() > 0 {
                continue;
            }
            runtime.block_on(sqlx::query("UPDATE character_hunt SET command=command+1,run_session=NULL,offline=false WHERE character_id=1").execute(&pool)).unwrap();
            stopping = true;
        }
        if stopping && !admin.queue.account_busy(1) {
            break;
        }
        if result.is_finished() && !admin.queue.account_busy(1) {
            break;
        }
    }
    let _ = runtime.block_on(result).unwrap().unwrap();
    assert!(stopping && !admin.queue.account_busy(1), "Last hunt state {last}");
    for _ in 0..10 {
        app.update();
        std::thread::sleep(Duration::from_millis(30));
    }
    let amount = runtime
        .block_on(
            sqlx::query_scalar::<_, i16>("SELECT amount FROM character_items WHERE character_id=1 AND item_obj_id=61")
                .fetch_one(&pool),
        )
        .unwrap();
    assert_eq!(amount, 3);
}
