//! Claim server-issued rewards. The client supplies only message IDs.
use crate::{
    comp::{inventory::PlayerInventory, net::Client, player::Player},
    event::ClientDisconnectedEvent,
    ext::DbPool,
    game::chest::build_item_content_data,
    input::PlayerInputEvent,
    persistence::{flush_inventory, ProgressionWrites, WriteOutcome},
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
    let item = Item {
        magic: [0; 11],
        advanced: 0,
        sockets: [-1; 3],
        reference,
        type_data,
        variance: None,
    };
    (!crate::game::quest::is_quest_item(&item)).then_some(item)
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
enum Claimed {
    /// The items, and when each letter was sent.
    Stored(Vec<(u8, Item)>, Vec<i64>),
    /// Nothing was stored.
    Rejected,
    /// The connection was lost before COMMIT was answered.
    Uncertain,
}

async fn claim(db: sqlx::PgPool, actor: i32, ids: Vec<u64>, slots: Vec<u8>) -> Claimed {
    let attempt = async {
        let mut tx = db.begin().await?;
        let Some(items) = reserve(&mut tx, actor, &ids, &slots, item).await? else {
            tx.rollback().await?;
            return Ok(Claimed::Rejected);
        };
        let mut sent = Vec::new();
        for &id in &ids {
            let query = sqlx::query_scalar("SELECT extract(epoch from sent)::bigint FROM personal_mail WHERE id=$1");
            sent.push(query.bind(id as i64).fetch_one(&mut *tx).await?);
        }
        Ok(match WriteOutcome::of(tx.commit().await.map(|()| 1), actor as u32, "mail claim") {
            WriteOutcome::Stored => Claimed::Stored(items, sent),
            WriteOutcome::Rejected => Claimed::Rejected,
            WriteOutcome::Uncertain => Claimed::Uncertain,
        })
    };
    // Every error up to here happened before COMMIT was sent.
    attempt.await.unwrap_or_else(|error: sqlx::Error| {
        tracing::error!(%error, actor, "Mail claim rolled back");
        Claimed::Rejected
    })
}

/// Shows a stored claim in the live bag and unlocks it. Returns nothing and
/// keeps the bag locked if only a reload can tell what is stored.
fn settle(inv: &mut PlayerInventory, claimed: Claimed) -> Option<Vec<(u8, Item)>> {
    let items = match claimed {
        Claimed::Stored(items, _) => items,
        Claimed::Rejected => Vec::new(),
        Claimed::Uncertain => return None,
    };
    if !items.is_empty() {
        let mut next = inv.preview();
        for &(slot, it) in &items {
            let pos = next.slot_from_raw(slot).ok()?;
            if next.get_item_at(pos).is_some() || next.put_item_at(pos, it).is_err() {
                return None;
            }
        }
        inv.apply_quest_inventory(next);
    }
    inv.quest_pending = false;
    Some(items)
}

#[derive(Resource, Default)]
pub(super) struct Pending(Vec<(Entity, i32, Vec<u64>, Receiver<Claimed>)>);
pub(super) fn handle(
    mut requests: MessageReader<PlayerInputEvent<ClaimMail>>,
    mut players: Query<(&Client, &Player, &mut PlayerInventory)>,
    mut pending: ResMut<Pending>,
    mut writes: ResMut<ProgressionWrites>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
) {
    let reject = |c: &Client| {
        c.send(ClaimResult::Failure { error: 0xdc12 });
    };
    pending.0.retain_mut(|(e, actor, ids, rx)| {
        let claimed = match rx.try_recv() {
            Err(TryRecvError::Empty) => return true,
            Ok(claimed) => claimed,
            Err(TryRecvError::Closed) => Claimed::Uncertain,
        };
        let Ok((client, p, mut inv)) = players.get_mut(*e) else {
            return false;
        };
        if p.character.id as i32 != *actor {
            return false;
        }
        let sent = if let Claimed::Stored(_, sent) = &claimed { sent.clone() } else { Vec::new() };
        // Showing the items replaces the bag, so queue its own changes first.
        flush_inventory(&mut writes, &tasks, &pool, p, &mut inv);
        let Some(items) = settle(&mut inv, claimed) else {
            tracing::warn!(actor, "Mail claim has an unknown result. Reload required.");
            disconnect.write(ClientDisconnectedEvent(*e));
            return false;
        };
        if items.is_empty() {
            reject(client);
            return false;
        }
        for (slot, it) in items {
            client.send(InventoryOperationResult::success_gain_item(
                slot,
                build_item_content_data(&it),
            ));
        }
        client.send(ClaimResult::Success {
            messages: ids
                .iter()
                .zip(sent)
                .map(|(id, sent)| ClaimedMail { id: *id, expires: super::mail::end_of(sent, false) })
                .collect(),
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
        let rx = writes.enqueue(&tasks, p.user.id, claim(db, actor, batch, slots));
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

#[cfg(test)]
mod tests {
    use super::super::fixture::{join, received};
    use super::*;
    use silkroad_data::common::{RefCommon, RefOrigin};
    use silkroad_data::itemdata::{RefBiologicalType, RefItemData, RefItemRarity};
    use silkroad_definitions::TypeId;
    use skrillax_server::DetachedPeer;
    use std::{sync::Arc, time::Duration};
    use tokio::runtime::Runtime;

    fn potions() -> Item {
        let reference = RefItemData {
            common: RefCommon {
                service: true,
                ref_id: 12,
                id: "ITEM_TEST".into(),
                type_id: TypeId(3, 3, 1, 1),
                country: RefOrigin::General,
                despawn_time: Duration::ZERO,
            },
            price: 100,
            npc_sell_price: None,
            repair_cost: 0,
            broken_repair_cost: 0,
            rarity: RefItemRarity::General,
            can_drop: true,
            public_drop: false,
            can_trade: true,
            can_store: true,
            storage_unit_price: 0,
            standard_exchange_flags: false,
            max_stack_size: 50,
            durability_range: [0; 2],
            range: None,
            required_level: None,
            equip_requirements: Default::default(),
            biological_type: RefBiologicalType::Both,
            params: [0; 4],
            linked_skill: None,
            extra_params: [0; 4],
            stone_option: None,
            socket_skills: None,
            processing: None,
            combat: Default::default(),
        };
        Item {
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            reference: Box::leak(Box::new(reference)),
            type_data: ItemTypeData::Consumable { amount: 3 },
            variance: None,
        }
    }

    /// The pool points at a closed port, so every real query fails.
    fn app(runtime: &Arc<Runtime>) -> (App, Entity, DetachedPeer) {
        let _guard = runtime.enter();
        let pool = sqlx::postgres::PgPoolOptions::new()
            .acquire_timeout(Duration::from_millis(300))
            .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
        let mut app = App::new();
        app.insert_resource(TaskCreator::from(runtime.clone()))
            .insert_resource::<DbPool>(pool.into())
            .init_resource::<Pending>()
            .init_resource::<ProgressionWrites>()
            .add_message::<ClientDisconnectedEvent>()
            .add_message::<PlayerInputEvent<ClaimMail>>()
            .add_systems(Update, handle);
        let (player, peer) = join(&mut app, 1, "Claimer");
        app.world_mut().entity_mut(player).insert(PlayerInventory::for_test(20));
        (app, player, peer)
    }

    fn bag(app: &App, player: Entity) -> &PlayerInventory {
        app.world().get(player).unwrap()
    }

    fn replies(peer: &DetachedPeer) -> Vec<bool> {
        received::<ClaimResult>(peer)
            .iter()
            .map(|reply| matches!(reply, ClaimResult::Success { .. }))
            .collect()
    }

    /// Answers a running claim, or loses the answer. Returns the disconnects.
    fn answer(app: &mut App, player: Entity, claimed: Option<Claimed>) -> usize {
        let (tx, rx) = tokio::sync::oneshot::channel();
        match claimed {
            Some(claimed) => assert!(tx.send(claimed).is_ok()),
            None => drop(tx),
        }
        app.world_mut().get_mut::<PlayerInventory>(player).unwrap().quest_pending = true;
        app.world_mut().resource_mut::<Pending>().0.push((player, 1, vec![7], rx));
        app.update();
        app.world_mut().resource_mut::<Messages<ClientDisconnectedEvent>>().drain().count()
    }

    #[test]
    fn a_stored_claim_reaches_the_bag_and_a_rejected_one_unlocks_it() {
        let runtime = Arc::new(Runtime::new().unwrap());
        let (mut app, player, peer) = app(&runtime);
        assert_eq!(answer(&mut app, player, Some(Claimed::Rejected)), 0);
        assert!(!bag(&app, player).busy());
        assert_eq!(replies(&peer), [false]);

        assert_eq!(answer(&mut app, player, Some(Claimed::Stored(vec![(17, potions())], vec![0]))), 0);
        assert!(!bag(&app, player).busy());
        assert_eq!(bag(&app, player).items().count(), 1);
        assert_eq!(replies(&peer), [true]);
    }

    #[test]
    fn an_unknown_result_keeps_the_bag_locked_and_disconnects() {
        let runtime = Arc::new(Runtime::new().unwrap());
        for claimed in [Some(Claimed::Uncertain), None] {
            let (mut app, player, peer) = app(&runtime);
            assert_eq!(answer(&mut app, player, claimed), 1);
            assert!(bag(&app, player).busy());
            assert!(replies(&peer).is_empty(), "it is not reported as a failure");
        }
    }

    #[test]
    fn stored_items_that_do_not_fit_the_live_bag_force_a_reload() {
        let runtime = Arc::new(Runtime::new().unwrap());
        // The second item does not fit, so the first is not shown either.
        for slots in [[17, 17], [17, 200]] {
            let (mut app, player, peer) = app(&runtime);
            let items = slots.map(|slot| (slot, potions())).to_vec();
            assert_eq!(answer(&mut app, player, Some(Claimed::Stored(items, vec![0]))), 1);
            assert!(bag(&app, player).busy());
            assert_eq!(bag(&app, player).items().count(), 0);
            assert!(replies(&peer).is_empty());
        }
    }

    #[test]
    fn a_claim_that_never_reached_the_database_is_a_normal_failure() {
        let runtime = Arc::new(Runtime::new().unwrap());
        let (mut app, player, peer) = app(&runtime);
        app.world_mut()
            .write_message(PlayerInputEvent::new(player, ClaimMail { ids: vec![7] }));
        app.update();
        assert!(bag(&app, player).busy());
        for _ in 0..1000 {
            if !bag(&app, player).busy() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
            app.update();
        }
        assert!(!bag(&app, player).busy());
        assert_eq!(replies(&peer), [false]);
        assert_eq!(app.world().resource::<Messages<ClientDisconnectedEvent>>().len(), 0);
    }
}
