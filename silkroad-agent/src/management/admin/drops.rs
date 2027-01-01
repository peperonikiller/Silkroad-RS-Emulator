//! Operator-only preview and supplemental per-kill drops. No world commands.
use super::{catalogue::label, Admin, Failure, Json, State};
use crate::world::{monster_data, WorldData};
use serde::Deserialize;
use serde_json::{json, Value};
use silkroad_definitions::rarity::EntityRarityType;
use silkroad_game_base::ItemTypeData;
use silkroad_loot::{
    managed::{self, ManagedDrop},
    Kill, LootTables, SystemRandom,
};
use std::{collections::BTreeMap, fs, io::Write, path::Path};

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase", deny_unknown_fields)]
pub(super) enum Operation {
    Monsters {
        term: String,
    },
    Items {
        term: String,
    },
    View {
        monster: u32,
    },
    Simulate {
        monster: u32,
        kills: u32,
        level: u8,
        region: Option<u16>,
        seconds: u32,
        summoned: bool,
    },
    Save {
        monster: u32,
        item: u32,
        ppm: u32,
        previous: u32,
    },
}

pub(super) async fn handle(State(a): State<Admin>, Json(op): Json<Operation>) -> Result<Json<Value>, Failure> {
    static BUSY: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    if !WorldData::loaded() {
        return Err(Failure::Unavailable);
    }
    let guard = BUSY
        .try_lock()
        .map_err(|_| Failure::Conflict("Another drop request is running. Try again."))?;
    tokio::task::spawn_blocking(move || {
        let _guard = guard;
        run(a, op).map(Json)
    })
    .await
    .map_err(|_| Failure::Unavailable)?
}

fn run(a: Admin, op: Operation) -> Result<Value, Failure> {
    let dir = Path::new(&a.loot.directory);
    let mobs = WorldData::characters();
    let items = WorldData::items();
    let monster = match &op {
        Operation::Items { term } | Operation::Monsters { term } => {
            let key = term.trim().to_ascii_uppercase();
            if key.is_empty() || key.len() > 64 {
                return Err(Failure::Bad("Enter a name, code or ID."));
            }
            let matches = |id: u32, code: &str| {
                id.to_string() == key || code.contains(&key) || label(code).to_ascii_uppercase().contains(&key)
            };
            let row = |id: u32, code: &str| json!({"id":id,"code":code,"name":label(code)});
            let hits: Vec<_> = if matches!(op, Operation::Items { .. }) {
                items
                    .iter()
                    .filter(|i| {
                        i.common.service
                            && i.can_drop
                            && i.allows_ground_loot()
                            && matches(i.common.ref_id, &i.common.id)
                    })
                    .take(50)
                    .map(|i| row(i.common.ref_id, &i.common.id))
                    .collect()
            } else {
                mobs.iter()
                    .filter(|m| {
                        m.common.service && m.common.id.starts_with("MOB_") && matches(m.common.ref_id, &m.common.id)
                    })
                    .take(50)
                    .map(|m| row(m.common.ref_id, &m.common.id))
                    .collect()
            };
            return Ok(json!({"hits":hits}));
        },
        Operation::View { monster } | Operation::Simulate { monster, .. } | Operation::Save { monster, .. } => *monster,
    };
    let mob = mobs
        .find_id(monster)
        .filter(|m| m.common.service && m.common.id.starts_with("MOB_"))
        .ok_or(Failure::Bad("Unknown monster."))?;
    let code = &mob.common.id;
    let _lock = if matches!(op, Operation::Save { .. }) {
        let file = fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join("operator.drops.lock"))
            .map_err(|_| Failure::Unavailable)?;
        file.try_lock()
            .map_err(|_| Failure::Conflict("Another agent is saving."))?;
        Some(file)
    } else {
        None
    };
    let mut rows = managed::read_drops(dir).map_err(|_| Failure::Unavailable)?;
    if let Operation::Save {
        item, ppm, previous, ..
    } = op
    {
        let item = items.find_id(item).ok_or(Failure::Bad("Unknown item."))?;
        change(&mut rows, code, &item.common.id, ppm, previous)?;
    }
    let mut tables = LootTables::compile_preview(dir, a.loot.rate, items, mobs, WorldData::gold(), &rows)
        .map_err(|_| Failure::Bad("Definition rejected. Check item eligibility, monster and drop budget."))?;
    let unique = matches!(mob.rarity.kind(), EntityRarityType::Unique | EntityRarityType::Unique2);
    let coverage = tables
        .coverage(monster, unique)
        .ok_or(Failure::Bad("No compiled loot plan for this monster."))?;
    if let Operation::Simulate {
        kills,
        level,
        region,
        seconds,
        summoned,
        ..
    } = op
    {
        if !(1..=50000).contains(&kills)
            || level == 0
            || level > a.cap
            || seconds > 604800
            || (summoned && seconds != 0)
        {
            return Err(Failure::Bad("Check kill count, level and respawn time."));
        }
        if region.is_some() {
            let pk = pk2_sync::sync::readonly::Pk2::open_readonly(a.media.as_path(), crate::world::BLOWFISH_KEY)
                .map_err(|_| Failure::Unavailable)?;
            let regions = monster_data::region_table(&pk).map_err(|_| Failure::Unavailable)?;
            tables.bind_areas(monster_data::region_areas(&regions));
        }
        let eligible = a.loot.allows_monster_loot(level, mob.level);
        let mut gold = 0u64;
        let mut gear = 0u64;
        let mut ground = BTreeMap::<&str, u64>::new();
        let mut personal = BTreeMap::<&str, u64>::new();
        let mut empty = 0;
        let mut rng = SystemRandom;
        for _ in 0..kills {
            if !summoned {
                for item in tables.character_rewards(monster, &mut rng) {
                    if eligible || item.starts_with("ITEM_EVENT_") {
                        *personal.entry(item).or_default() += 1;
                    }
                }
            }
            if !eligible {
                empty += 1;
                continue;
            }
            let drops =
                tables.generate_with_respawn(monster, mob.rarity, Kill { region, summoned }, seconds.into(), &mut rng);
            empty += u32::from(drops.is_empty());
            for item in drops {
                match item.type_data {
                    ItemTypeData::Gold { amount } => {
                        gold += u64::from(amount);
                        continue;
                    },
                    ItemTypeData::Equipment { .. } => gear += 1,
                    _ => {},
                }
                *ground.entry(&item.reference.common.id).or_default() += u64::from(item.type_data.amount());
            }
        }
        return Ok(
            json!({ "kills":kills,"eligible":eligible,"gold":gold,"gear":gear,"empty":empty,"ground":ground,"personal":personal }),
        );
    }
    if matches!(op, Operation::Save { .. }) {
        save(dir, &rows)?;
    }
    let additions: Vec<_> = rows
        .iter()
        .filter(|r| &r.monster == code)
        .filter_map(|r| {
            items
                .find_code(&r.item)
                .map(|i| json!({"id":i.common.ref_id,"name":label(&r.item),"code":r.item,"ppm":r.ppm}))
        })
        .collect();
    Ok(
        json!({"monster":monster,"code":code,"level":mob.level,"cap":a.cap,"name":label(code),"rank":format!("{:?}",mob.rarity.kind()),"coverage":coverage,"additions":additions,"rate":a.loot.rate,"gap":a.loot.monster_drop_level_gap}),
    )
}

fn change(rows: &mut Vec<ManagedDrop>, monster: &str, item: &str, ppm: u32, previous: u32) -> Result<(), Failure> {
    if ppm > 1_000_000 || ppm == previous {
        return Err(Failure::Bad("Enter a changed probability between 0 and 100%."));
    }
    let pos = rows.iter().position(|r| r.monster == monster && r.item == item);
    if pos.map(|i| rows[i].ppm).unwrap_or(0) != previous {
        return Err(Failure::Conflict("This drop changed. Reload the monster."));
    }
    match pos {
        Some(i) if ppm == 0 => {
            rows.remove(i);
        },
        Some(i) => rows[i].ppm = ppm,
        None => rows.push(ManagedDrop {
            monster: monster.to_string(),
            item: item.to_string(),
            ppm,
        }),
    }
    Ok(())
}

fn save(dir: &Path, rows: &[ManagedDrop]) -> Result<(), Failure> {
    let text = managed::encode_drops(rows).map_err(|_| Failure::Unavailable)?;
    let tmp = dir.join("operator.drops.tmp");
    let mut f = fs::File::options()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(|_| Failure::Unavailable)?;
    let result = f.write_all(text.as_bytes()).and_then(|_| f.sync_all());
    drop(f);
    result
        .and_then(|_| fs::rename(&tmp, dir.join(managed::MANAGED_FILE)))
        .map_err(|_| {
            let _ = fs::remove_file(tmp);
            Failure::Unavailable
        })
}

#[test]
fn edit_guards_and_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let mut rows = Vec::new();
    assert!(change(&mut rows, "m", "i", 1000001, 0).is_err());
    change(&mut rows, "m", "i", 1, 0).unwrap();
    assert!(change(&mut rows, "m", "i", 10, 0).is_err());
    save(dir.path(), &rows).unwrap();
    assert_eq!(managed::read_drops(dir.path()).unwrap(), rows);
    change(&mut rows, "m", "i", 1000000, 1).unwrap();
    change(&mut rows, "m", "i", 0, 1000000).unwrap();
    save(dir.path(), &rows).unwrap();
    assert!(managed::read_drops(dir.path()).unwrap().is_empty());
}
