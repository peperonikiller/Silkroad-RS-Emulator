use super::{catalogue, Admin, Failure, Search};
use crate::{comp::inventory::PlayerInventory, game::quest::inventory_size, world::WorldData};
use axum::{extract::State, Json};
use serde::Deserialize;
use serde_json::{json, Value};
use silkroad_agent_persistence::{QuestState, StoredQuest};
use sqlx::{Postgres, Transaction};

pub(super) async fn players(State(admin): State<Admin>, Json(search): Json<Search>) -> Result<Json<Value>, Failure> {
    let result = sqlx::query_as::<_, (i32, i32, String, i16, i32, i64, String)>(
        "SELECT id,user_id,charname,level,sp,gold,xmin::text FROM characters
        WHERE server_id=$1 AND deletion_end IS NULL AND (id::text=$2 OR strpos(lower(charname),lower($2))>0)
        ORDER BY (id::text=$2) DESC,(lower(charname)=lower($2)) DESC, lower(charname),id LIMIT 18 OFFSET $3",
    )
    .bind(admin.server)
    .bind(search.query()?)
    .bind(search.offset)
    .fetch_all(&admin.pool)
    .await?;
    let players = result
        .into_iter()
        .map(|(id, user, name, level, sp, gold, revision)| {
            json!({
                "id":id,"name":name,"level":level,"sp":sp,"gold":gold.to_string(),"revision":revision,"busy":admin.queue.account_busy(user)
            })
        })
        .collect::<Vec<_>>();
    Ok(Json(json!({"players":players,"cap":admin.cap})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Change {
    id: i32,
    revision: String,
    request: String,
    action: Action,
}

#[derive(Deserialize)]
#[serde(tag = "kind", deny_unknown_fields)]
enum Action {
    Set { level: i16, sp: i32 },
    Give { item: i32, quantity: i32 },
    Gold { mode: GoldMode, amount: String },
}

type Tx<'a> = Transaction<'a, Postgres>;

#[derive(Deserialize)]
enum GoldMode { Set, Add, Remove }

fn balance(old: i64, mode: GoldMode, amount: &str) -> Result<i64, Failure> {
    let invalid = || Failure::Bad("Enter a non-negative whole amount within the gold limit.");
    if amount.is_empty() || !amount.bytes().all(|b| b.is_ascii_digit()) {
        return Err(invalid());
    }
    let value: i64 = amount.parse().map_err(|_| invalid())?;
    match mode {
        GoldMode::Set => Some(value),
        GoldMode::Add => old.checked_add(value),
        GoldMode::Remove => old.checked_sub(value),
    }.filter(|v| *v >= 0 && *v != old).ok_or_else(invalid)
}

async fn grant(tx: &mut Tx<'_>, server: i32, id: i32, item: i32, quantity: i32) -> Result<Vec<i16>, Failure> {
    let invalid = Failure::Bad("Choose an active item from the catalogue.");
    let Some(model) = WorldData::items().find_id(item as u32) else {
        return Err(invalid);
    };
    let Some(stack) = catalogue::stack(model) else {
        return Err(invalid);
    };
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM smc_item_lookup WHERE server_id=$1 AND item_id=$2 AND code=$3)",
    )
    .bind(server)
    .bind(item)
    .bind(&model.common.id)
    .fetch_one(&mut **tx)
    .await?;
    if !exists {
        return Err(invalid);
    }
    if !(1..=32767).contains(&quantity) {
        return Err(Failure::Bad("Choose 1 to 32,767 items."));
    }
    let quests =
        sqlx::query_scalar::<_, i32>("SELECT quest_id FROM character_quests WHERE character_id=$1 AND state=$2")
            .bind(id)
            .bind(QuestState::Completed as i16)
            .fetch_all(&mut **tx)
            .await?
            .into_iter()
            .map(|q| StoredQuest::new(q as u32, QuestState::Completed))
            .collect::<Vec<_>>();
    let occupied = sqlx::query_scalar::<_, i16>("SELECT slot FROM character_items WHERE character_id=$1")
        .bind(id)
        .fetch_all(&mut **tx)
        .await?;
    // Use fresh bag slots. Never overwrite or merge stacks with different attributes.
    let slots = (17..inventory_size(&quests) as i16)
        .filter(|s| !occupied.contains(s))
        .take((quantity as usize).div_ceil(stack as usize))
        .collect::<Vec<_>>();
    if (slots.len() as i32) * i32::from(stack) < quantity {
        return Err(Failure::Conflict(
            "Not enough empty inventory slots. No items were added.",
        ));
    }
    let durability = PlayerInventory::uses_equipment_data(model)
        .ok_or(invalid)?
        .then(|| model.max_durability(0) as i32);
    let mut left = quantity;
    for slot in &slots {
        let amount = left.min(stack as i32);
        sqlx::query(
            "INSERT INTO character_items(character_id,item_obj_id,slot,amount,durability,variance)
            VALUES($1,$2,$3,$4,$5,0)",
        )
        .bind(id)
        .bind(item)
        .bind(*slot)
        .bind(amount as i16)
        .bind(durability)
        .execute(&mut **tx)
        .await?;
        left -= amount;
    }
    Ok(slots)
}

async fn check_lower(tx: &mut Tx<'_>, id: i32, level: i16) -> Result<(), Failure> {
    let mastery: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM character_masteries WHERE character_id=$1 AND level>$2)")
            .bind(id)
            .bind(level)
            .fetch_one(&mut **tx)
            .await?;
    let gear =
        sqlx::query_scalar::<_, i32>("SELECT item_obj_id FROM character_items WHERE character_id=$1 AND (slot<17 OR slot=253)")
            .bind(id)
            .fetch_all(&mut **tx)
            .await?;
    if mastery
        || gear.iter().any(|id| {
            WorldData::items()
                .find_id(*id as u32)
                .is_none_or(|item| item.required_level.is_some_and(|n| n.get() as i16 > level))
        })
    {
        return Err(Failure::Conflict("A mastery or equipped item requires a higher level."));
    }
    Ok(())
}

pub(super) async fn change(State(admin): State<Admin>, Json(change): Json<Change>) -> Result<Json<Value>, Failure> {
    let Change {
        id,
        revision,
        request,
        action,
    } = change;
    if request.len() != 36 || uuid::Uuid::parse_str(&request).is_err() {
        return Err(Failure::Bad("Invalid confirmation ID."));
    }
    if matches!(action, Action::Give { .. }) {
        admin.index().await?;
    }
    let stale = Failure::Conflict("Character changed. Search again to review current values.");
    let mut tx = admin.pool.begin().await?;
    let Some((account, old_level, old_sp, free, old_gold, version)) = sqlx::query_as::<_, (i32, i16, i32, i16, i64, String)>(
        "SELECT user_id,level,sp,stat_points,gold,xmin::text FROM characters
         WHERE server_id=$1 AND id=$2 AND deletion_end IS NULL FOR UPDATE",
    )
    .bind(admin.server)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    else {
        return Err(stale);
    };
    if revision != version {
        return Err(stale);
    }
    let _hold = admin
        .queue
        .hold_offline(account)
        .ok_or(Failure::Conflict("Log the account out completely before editing."))?;
    if !admin.tasks.idle() {
        return Err(Failure::Conflict("A character save is in progress. Try again shortly."));
    }
    let mut gold = old_gold;
    let (level, sp, item, qty) = match action {
        Action::Gold { mode, amount } => {
            gold = balance(old_gold, mode, &amount)?;
            (old_level, old_sp, None, None)
        },
        Action::Set { level, sp } => {
            if level < 1 || level > admin.cap as i16 || sp < 0 {
                return Err(Failure::Bad("Level or skill points out of range."));
            }
            if level < old_level {
                if free < (old_level - level) * 3 {
                    return Err(Failure::Conflict(
                        "Lowering a level requires three unspent stat points per level.",
                    ));
                }
                check_lower(&mut tx, id, level).await?;
            }
            (level, sp, None, None)
        },
        Action::Give { item, quantity } => (old_level, old_sp, Some(item), Some(quantity)),
    };
    let receipt=sqlx::query("INSERT INTO smc_player_actions(request_id,server_id,character_id,old_level,old_sp,new_level,new_sp,item_id,quantity)
        VALUES($1::text::uuid,$2,$3,$4,$5,$6,$7,$8,$9) ON CONFLICT DO NOTHING")
        .bind(&request).bind(admin.server).bind(id).bind(old_level).bind(old_sp).bind(level).bind(sp).bind(item).bind(qty)
        .execute(&mut *tx).await?;
    if receipt.rows_affected() != 1 {
        return Err(Failure::Conflict("This change was already applied."));
    }
    if old_gold != gold {
        sqlx::query("UPDATE smc_player_actions SET old_gold=$2,new_gold=$3 WHERE request_id=$1::text::uuid")
            .bind(&request).bind(old_gold).bind(gold).execute(&mut *tx).await?;
    }
    let slots = if let (Some(item), Some(qty)) = (item, qty) {
        grant(&mut tx, admin.server, id, item, qty).await?
    } else {
        vec![]
    };
    // Follow normal level-up stats. Advancing xmin on grants also invalidates other open reviews.
    let version: String = sqlx::query_scalar(
        "UPDATE characters SET gold=$5,sp=$2,level=$3,max_level=greatest(max_level,$3),
        exp=CASE WHEN level=$3 THEN exp ELSE 0 END,strength=strength+$4,intelligence=intelligence+$4,
        stat_points=stat_points+3*$4 WHERE id=$1 RETURNING xmin::text",
    )
    .bind(id)
    .bind(sp)
    .bind(level)
    .bind(level - old_level)
    .bind(gold)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(
        json!({"id":id,"revision":version,"level":level,"sp":sp,"gold":gold.to_string(),"slots":slots}),
    ))
}
