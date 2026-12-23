//! Claim server-issued rewards. The client supplies only message IDs.
use crate::{
    comp::{inventory::PlayerInventory, net::Client, player::Player},
    ext::DbPool,
    game::chest::build_item_content_data,
    input::PlayerInputEvent,
    persistence::{flush_inventory, ProgressionWrites},
    tasks::TaskCreator,
    world::WorldData,
};
use bevy::prelude::*;
use silkroad_definitions::type_id::{ObjectConsumable, ObjectItem, ObjectType};
use silkroad_game_base::{Item, ItemTypeData, SpawningState};
use silkroad_protocol::{inventory::InventoryOperationResult, mail::*};
use std::collections::HashSet;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

pub(super) fn item(id: i32, n: i16) -> Option<Item> {
    let reference = WorldData::items().find_id(id as u32)?;
    if n <= 0 || !reference.common.service {
        return None;
    }
    let type_data = match ObjectType::from_type_id(&reference.common.type_id)? {
        ObjectType::Item(ObjectItem::Equippable(_)) if n == 1 => ItemTypeData::Equipment { upgrade_level: 0, durability: None },
        ObjectType::Item(ObjectItem::Consumable(ObjectConsumable::Quest(_))) => return None,
        ObjectType::Item(ObjectItem::Consumable(_)) if n as u16 <= reference.max_stack_size.max(1) => {
            ItemTypeData::Consumable { amount: n as u16 }
        },
        _ => return None,
    };
    Some(Item {
        magic: [0; 11],
        advanced: 0,
        sockets: [-1; 3],
        reference,
        type_data,
        variance: None,
    })
}
// Check eligibility and reserve empty bag slots in the same transaction as the claim.
// Returning None never commits a partially successful batch.
async fn reserve<T>(
    db: &mut sqlx::PgConnection,
    actor: i32,
    ids: &[u64],
    slots: &[u8],
    decode: impl Fn(i32, i16) -> Option<T>,
) -> Result<Option<Vec<(u8, T)>>, sqlx::Error> {
    if ids.is_empty()
        || ids.len() > 30
        || slots.len() < ids.len()
        || ids.iter().collect::<HashSet<_>>().len() != ids.len()
    {
        return Ok(None);
    }
    let mut items = Vec::new();
    for (&id, &slot) in ids.iter().zip(slots) {
        let row=sqlx::query_as::<_,(i32,i16)>("SELECT item_ref,quantity FROM personal_mail WHERE id=$1 AND recipient=$2 AND item_ref IS NOT NULL AND NOT claimed FOR UPDATE").bind(id as i64).bind(actor).fetch_optional(&mut *db).await?;
        let Some((r, n)) = row else { return Ok(None) };
        let Some(it) = decode(r, n) else { return Ok(None) };
        let inserted=sqlx::query("INSERT INTO character_items(character_id,slot,item_obj_id,amount,upgrade_level) VALUES($1,$2,$3,$4,0) ON CONFLICT(character_id,slot) DO NOTHING").bind(actor).bind(slot as i16).bind(r).bind(n).execute(&mut *db).await?;
        if inserted.rows_affected() != 1 {
            return Ok(None);
        }
        sqlx::query("UPDATE personal_mail SET claimed=true,opened=true WHERE id=$1 AND recipient=$2")
            .bind(id as i64)
            .bind(actor)
            .execute(&mut *db)
            .await?;
        items.push((slot, it));
    }
    Ok(Some(items))
}
type ResultItems = Result<Option<Vec<(u8, Item)>>, sqlx::Error>;
#[derive(Default)]
pub(super) struct Pending(Vec<(Entity, i32, Vec<u64>, Receiver<ResultItems>)>);
pub(super) fn handle(
    mut requests: MessageReader<PlayerInputEvent<ClaimMail>>,
    mut players: Query<(&Client, &Player, &mut PlayerInventory)>,
    mut pending: Local<Pending>,
    mut writes: ResMut<ProgressionWrites>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
) {
    let reject = |c: &Client| {
        c.send(ClaimResult::Failure { error: 0xdc12 });
    };
    pending.0.retain_mut(|(e, actor, ids, rx)| {
        let result = match rx.try_recv() {
            Err(TryRecvError::Empty) => return true,
            v => v,
        };
        let Ok((client, p, mut inv)) = players.get_mut(*e) else {
            return false;
        };
        if p.character.id as i32 != *actor {
            return false;
        }
        inv.quest_pending = false;
        let Ok(Ok(Some(items))) = result else {
            reject(client);
            return false;
        };
        let mut next = inv.preview();
        for &(slot, it) in &items {
            let Ok(pos) = next.slot_from_raw(slot) else {
                reject(client);
                return false;
            };
            if next.get_item_at(pos).is_some() || next.put_item_at(pos, it).is_err() {
                tracing::error!("Mail inventory changed during claim");
                reject(client);
                return false;
            }
        }
        inv.apply_quest_inventory(next);
        for (slot, it) in items {
            client.send(InventoryOperationResult::success_gain_item(
                slot,
                build_item_content_data(&it),
            ));
        }
        client.send(ClaimResult::Success {
            messages: ids.iter().map(|id| ClaimedMail { id: *id, expires: 0 }).collect(),
        });
        false
    });
    for req in requests.read() {
        let Ok((client, p, mut inv)) = players.get_mut(req.player) else {
            continue;
        };
        let ids = &req.input.ids;
        if inv.busy() || p.character.state != SpawningState::Finished || ids.is_empty() || ids.len() > 30 {
            reject(client);
            continue;
        }
        let slots: Vec<_> = (17..inv.size() as u8)
            .filter(|s| {
                inv.slot_from_raw(*s)
                    .ok()
                    .is_some_and(|pos| inv.get_item_at(pos).is_none())
            })
            .take(ids.len())
            .collect();
        if slots.len() < ids.len() {
            reject(client);
            continue;
        }
        flush_inventory(&mut writes, &tasks, &pool, p, &mut inv);
        inv.quest_pending = true;
        let actor = p.character.id as i32;
        let db = (**pool).clone();
        let batch = ids.clone();
        let rx = writes.enqueue(&tasks, p.user.id, async move {
            let mut tx = db.begin().await?;
            let items = reserve(&mut tx, actor, &batch, &slots, item).await?;
            if items.is_some() {
                tx.commit().await?
            } else {
                tx.rollback().await?
            }
            Ok(items)
        });
        pending.0.push((req.player, actor, ids.clone(), rx));
    }
}

#[tokio::test]
#[ignore = "temporary PostgreSQL tables only"]
async fn mail_claim_atomicity() -> Result<(), sqlx::Error> {
    use sqlx::Acquire;
    let pool = sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await?;
    let mut tx = pool.begin().await?;
    sqlx::raw_sql("CREATE TEMP TABLE personal_mail(id bigint,recipient int,item_ref int,quantity smallint,opened bool default false,claimed bool default false);
 CREATE TEMP TABLE character_items(character_id int,slot smallint,item_obj_id int,amount smallint,upgrade_level int,primary key(character_id,slot));
 INSERT INTO personal_mail(id,recipient,item_ref,quantity) VALUES(7,10,101,3),(8,10,102,1)").execute(&mut *tx).await?;
    let decode = |r, n| Some((r, n));
    for (who, ids, slots) in [
        (11, vec![7], vec![17]),
        (10, vec![7, 7], vec![17, 18]),
        (10, vec![7, 8], vec![17]),
        (10, vec![7, 999], vec![17, 18]),
    ] {
        let mut sub = tx.begin().await?;
        assert!(reserve(&mut sub, who, &ids, &slots, decode).await?.is_none());
        sub.rollback().await?;
    }
    assert_eq!(
        reserve(&mut tx, 10, &[7], &[17], decode).await?,
        Some(vec![(17, (101, 3))])
    );
    assert!(reserve(&mut tx, 10, &[7], &[18], decode).await?.is_none());
    assert!(reserve(&mut tx, 10, &[8], &[17], decode).await?.is_none());
    assert!(reserve(&mut tx, 10, &[8], &[18], decode).await?.is_some());
    tx.rollback().await
}
