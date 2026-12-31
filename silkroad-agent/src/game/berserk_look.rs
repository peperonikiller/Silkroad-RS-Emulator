//! The client calls this item family WHAN_LOOK_CHANGE. It does not grant Berserk.
use super::*;
use crate::comp::{visibility::Visibility, EntityReference, GameEntity};
use silkroad_protocol::world::{CancelBerserkLook, EntityUpdateState};
use std::collections::HashMap;

pub(super) fn duration(item: u32) -> Option<isize> {
    match item {
        41201..=41203 | 41322..=41324 => Some(3600),
        41420..=41422 | 41426..=41428 => Some(7200),
        41423..=41425 | 41429..=41431 => Some(10800),
        _ => None,
    }
}

pub(super) fn effect(reference: &RefItemData, now: i64) -> Option<Boost> {
    let item = reference.common.ref_id;
    let seconds = duration(item)?;
    if reference.common.type_id != TypeId(3, 3, 13, 13) || reference.params[..2] != [6, seconds] {
        return None;
    }
    Some(Boost {
        kind: Kind::BerserkLook,
        item,
        until: now.checked_add(seconds as i64 * 1000)?,
        budget: Default::default(),
        // The shared table requires a positive value. No combat bonus uses this kind.
        percent: 1,
        refills: 0,
    })
}

fn active(boosters: &Boosters, now: i64) -> Option<Boost> {
    boosters.running.iter().copied().find(|b| b.kind == Kind::BerserkLook && b.until > now)
}

fn matching(boosters: &Boosters, request: CancelBerserkLook, now: i64) -> Option<Boost> {
    active(boosters, now).filter(|b| (request.state, request.active, request.item) == (0x14, 0, b.item))
}

pub(super) async fn remove(db: &mut sqlx::PgConnection, character: i32, look: Boost) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "DELETE FROM character_boosters WHERE character_id=$1 AND kind=$2 AND item_ref_id=$3 AND expires_at_ms=$4",
    )
    .bind(character)
    .bind(Kind::BerserkLook as i16)
    .bind(look.item as i32)
    .bind(look.until)
    .execute(db)
    .await?;
    Ok(result.rows_affected() == 1)
}

type Pending = HashMap<Entity, (Boost, Receiver<Result<bool, sqlx::Error>>)>;

fn cancel(
    mut requests: MessageReader<PlayerInputEvent<CancelBerserkLook>>,
    mut players: Query<(&Player, &mut Boosters), With<Client>>,
    mut pending: Local<Pending>,
    mut writes: ResMut<ProgressionWrites>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
) {
    pending.retain(|entity, (look, result)| {
        match result.try_recv() {
            Err(TryRecvError::Empty) => return true,
            Ok(Ok(true)) => {
                if let Ok((_, mut boosters)) = players.get_mut(*entity) {
                    boosters.running.retain(|boost| boost != look);
                }
            },
            Ok(Err(error)) => tracing::warn!(?error, "Could not cancel Berserk appearance"),
            _ => {},
        }
        false
    });
    let now = current_unix_ms();
    for request in requests.read() {
        let Ok((player, boosters)) = players.get(request.player) else { continue };
        if player.character.state != SpawningState::Finished || pending.contains_key(&request.player) {
            continue;
        }
        let Some(look) = matching(boosters, request.input, now) else { continue };
        let (pool, character) = ((**pool).clone(), player.character.id as i32);
        let result = writes.enqueue(&tasks, player.user.id, async move {
            let mut connection = pool.acquire().await?;
            remove(&mut connection, character, look).await
        });
        pending.insert(request.player, (look, result));
    }
}

/// 30BF follows the spawn. Repeat only for a newly visible character or a fresh loading screen.
fn show(
    mut loaded: MessageReader<PlayerInputEvent<FinishLoading>>,
    players: Query<(Entity, &GameEntity, &Boosters)>,
    viewers: Query<(Entity, &Client, &Player, &Visibility)>,
    mut seen: Local<HashMap<(Entity, EntityReference), (u32, i64)>>,
) {
    let now = current_unix_ms();
    for event in loaded.read() {
        seen.retain(|(viewer, _), _| *viewer != event.player);
    }
    let visible = |viewer, target: EntityReference, view: &Visibility| {
        viewer == target.0 || (view.entities_in_radius.contains(&target) && !view.unannounced.contains(&target))
    };
    seen.retain(|(viewer, target), (item, until)| {
        let Ok((_, client, player, view)) = viewers.get(*viewer) else { return false };
        if player.character.state != SpawningState::Finished || !visible(*viewer, *target, view) {
            return false;
        }
        let Ok((_, identity, boosts)) = players.get(target.0) else { return false };
        if *identity != target.1 {
            return false;
        }
        if active(boosts, now).is_some_and(|b| b.item == *item && b.until == *until) {
            return true;
        }
        client.send(EntityUpdateState::berserk_look(identity.unique_id, *item, None));
        false
    });
    for (entity, identity, boosts) in &players {
        let Some(look) = active(boosts, now) else { continue };
        let target = EntityReference(entity, *identity);
        for (viewer, client, player, view) in &viewers {
            if player.character.state == SpawningState::Finished && visible(viewer, target, view)
                && seen.insert((viewer, target), (look.item, look.until)).is_none()
            {
                let seconds = ((look.until - now) as u64).div_ceil(1000) as u32;
                client.send(EntityUpdateState::berserk_look(identity.unique_id, look.item, Some(seconds)));
            }
        }
    }
}

pub(super) fn install(app: &mut App) {
    app.add_message::<PlayerInputEvent<CancelBerserkLook>>()
        .add_systems(Update, cancel.after(use_scroll))
        .add_systems(PostUpdate, show.after(announce).after(crate::game::visibility::player_visibility_update));
}

#[test]
fn only_the_current_berserk_look_can_be_cancelled() {
    let mut boosts = Boosters::default();
    let look = Boost {
        kind: Kind::BerserkLook, item: 41201, until: 1000, percent: 1, refills: 0, budget: Default::default(),
    };
    boosts.start(vec![look]);
    let request = CancelBerserkLook { state: 0x14, active: 0, item: look.item };
    assert_eq!(matching(&boosts, request, 999), Some(look));
    assert_eq!(matching(&boosts, request, 1000), None);
    assert_eq!(matching(&boosts, CancelBerserkLook { state: 0x15, ..request }, 0), None);
    assert_eq!(matching(&boosts, CancelBerserkLook { active: 1, ..request }, 0), None);
    assert_eq!(matching(&boosts, CancelBerserkLook { item: 41202, ..request }, 0), None);
}

#[test]
fn berserk_look_reaches_the_owner_and_new_observers_then_ends_once() {
    use skrillax_server::{Connection, DetachedPeer};
    use silkroad_protocol::world::{BerserkLookState, UpdatedState};
    let mut app = App::new();
    app.add_message::<PlayerInputEvent<FinishLoading>>().add_systems(Update, show);
    let viewer = |app: &mut App| {
        let (connection, peer) = Connection::detached();
        let mut player = Player::for_test("Tester");
        player.character.state = SpawningState::Finished;
        (app.world_mut().spawn((Client(connection), player, Visibility::with_radius(500.0))).id(), peer)
    };
    let (owner, a) = viewer(&mut app);
    let (other, b) = viewer(&mut app);
    let identity = GameEntity { unique_id: 123, ref_id: 1 };
    let mut boosts = Boosters::default();
    boosts.start(vec![Boost {
        kind: Kind::BerserkLook, item: 41201, until: current_unix_ms() + 60_000,
        percent: 1, refills: 0, budget: Default::default(),
    }]);
    app.world_mut().entity_mut(owner).insert((identity, boosts));
    let next = |peer: &DetachedPeer| peer.sent().unwrap().into_packet::<EntityUpdateState>().ok().unwrap().update;
    app.update();
    assert!(matches!(next(&a), UpdatedState::BerserkLook(BerserkLookState::Active { item: 41201, .. })));
    assert!(b.sent().is_none());
    app.world_mut().get_mut::<Visibility>(other).unwrap().entities_in_radius.insert(EntityReference(owner, identity));
    app.update();
    assert!(a.sent().is_none());
    assert!(matches!(next(&b), UpdatedState::BerserkLook(BerserkLookState::Active { item: 41201, .. })));
    // Both the same look with a new expiry and a different look replace the old icon.
    for item in [41201, 41202] {
        app.world_mut().get_mut::<Boosters>(owner).unwrap().start(vec![Boost {
            kind: Kind::BerserkLook, item, until: current_unix_ms() + 3_600_000,
            percent: 1, refills: 0, budget: Default::default(),
        }]);
        app.update();
        app.update();
        for peer in [&a, &b] {
            assert!(matches!(next(peer), UpdatedState::BerserkLook(BerserkLookState::Ended { item: 41201 })));
            assert!(matches!(next(peer), UpdatedState::BerserkLook(BerserkLookState::Active {
                item: shown, seconds: 3595..=3600
            }) if shown == item));
            assert!(peer.sent().is_none());
        }
    }
    app.world_mut().get_mut::<Boosters>(owner).unwrap().running[0].until = 0;
    app.update();
    app.update();
    for peer in [&a, &b] {
        assert!(matches!(next(peer), UpdatedState::BerserkLook(BerserkLookState::Ended { item: 41202 })));
        assert!(peer.sent().is_none());
    }
}
