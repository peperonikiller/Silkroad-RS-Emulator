use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::exp::{Experienced, Leveled, SP};
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::{Health, Mana};
use crate::config::GameConfig;
use crate::event::ClientDisconnectedEvent;
use crate::ext::{CharacterPersistenceResource, DbPool};
use crate::game::quest::QuestJournal;
use crate::tasks::TaskCreator;
pub use apply::ApplyToDatabase;
pub(crate) use apply::VitalSnapshot;
use bevy::ecs::component::ComponentId;
use bevy::ecs::resource::IsResource;
use bevy::prelude::*;
use bevy::ptr::Ptr;
use bevy::time::common_conditions::on_timer;
use silkroad_game_base::{ChangeProvided, ChangeTracked, ToOptimizedChange};
use sqlx::PgPool;
use silkroad_agent_persistence::SavedProgression;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::mem;
use tokio::task::JoinHandle;
use tokio::sync::{oneshot, watch};
use std::ops::Deref;
use std::time::Duration;
use tracing::error;

mod apply;

#[derive(Component)]
pub struct Persistable;

#[derive(Component)]
struct PersistenceCollection<T: ChangeTracked + Component<Mutability = bevy::ecs::component::Mutable>> {
    changes: Vec<T::ChangeItem>,
}

impl<T: ChangeTracked + Component<Mutability = bevy::ecs::component::Mutable>> Default for PersistenceCollection<T> {
    fn default() -> Self {
        PersistenceCollection { changes: Vec::new() }
    }
}

struct PersistenceInfo {
    component: ComponentId,
    change_provider: fn(Ptr) -> Box<dyn ApplyToDatabase>,
}

#[derive(Resource, Default)]
struct PersistedComponents(Vec<PersistenceInfo>);

#[derive(Resource, Default)]
pub(crate) struct VitalWrites {
    pending: HashMap<u32, JoinHandle<()>>,
    // Includes the interval between COMMIT and applying its result in the world.
    held_balances: HashSet<u32>,
}

mod paired;
pub(crate) use paired::{BalanceWrite, PairedWrite};

/// Quest transitions, progression checkpoints, and rejoin snapshots must
/// observe the same order even when a socket closes with a write in flight.
#[derive(Resource, Default)]
pub(crate) struct ProgressionWrites(HashMap<i32, watch::Receiver<bool>>);

impl ProgressionWrites {
    /// A ground gold pickup has no inventory row. Queue its balance on
    /// the same account tail as trades, even when the periodic save is far
    /// away. Never overwrite an unrelated balance to make a trade succeed.
    pub(crate) fn ground_gold(
        &mut self,
        vitals: &mut VitalWrites,
        tasks: &TaskCreator,
        pool: &PgPool,
        account: i32,
        character: u32,
        pouch: &mut GoldPouch,
        after: u64,
    ) -> bool {
        let (Ok(old), Ok(new)) = (i64::try_from(pouch.amount()), i64::try_from(after)) else {
            return false;
        };
        if old == new || vitals.held_balances.contains(&character) {
            return false;
        }
        let previous = vitals.take_pending(character);
        let pool = pool.clone();
        let _ = self.enqueue(tasks, account, async move {
            if let Some(task) = previous {
                let _ = task.await;
            }
            let result = sqlx::query(
                "UPDATE characters SET gold=$1 WHERE id=$2 AND user_id=$3 AND gold IN ($4, $1) RETURNING id",
            )
            .bind(new)
            .bind(character as i32)
            .bind(account)
            .bind(old)
            .fetch_one(&pool)
            .await;
            if let Err(error) = result {
                error!(%error, character, "Ground gold save did not match the stored wallet");
            }
        });
        *pouch = GoldPouch::new(after);
        true
    }

    pub(crate) fn enqueue<T: Send + 'static>(
        &mut self,
        tasks: &TaskCreator,
        user_id: i32,
        work: impl Future<Output = T> + Send + 'static,
    ) -> oneshot::Receiver<T> {
        let (done, tail) = watch::channel(false);
        let previous = self.0.insert(user_id, tail);
        tasks.create_task(async move {
            if let Some(mut previous) = previous {
                let _ = previous.wait_for(|finished| *finished).await;
            }
            let result = work.await;
            let _ = done.send(true);
            result
        })
    }
}

impl VitalWrites {
    pub(crate) fn take_pending(&mut self, id: u32) -> Option<JoinHandle<()>> {
        self.pending.remove(&id)
    }

    pub(crate) fn enqueue(&mut self, tasks: &TaskCreator, pool: &PgPool, id: u32, mut snapshot: VitalSnapshot) {
        // A periodic or disconnect save can capture the pre-exchange wallet
        // while both inventory rows and balances are changing together.
        if self.held_balances.contains(&id) {
            snapshot.skip_balance();
        }
        let previous = self.pending.remove(&id);
        let pool = pool.clone();
        let task = tasks.spawn(async move {
            if let Some(previous) = previous {
                let _ = previous.await;
            }
            if let Err(error) = snapshot.apply(id, &pool).await {
                error!(%error, character_id = id, "Could not save character location and vitals");
            }
        });
        self.pending.insert(id, task);
    }
}

pub struct PersistencePlugin;

impl Plugin for PersistencePlugin {
    fn build(&self, app: &mut App) {
        let persist_interval = app
            .world()
            .get_resource::<GameConfig>()
            .expect("Game config should exist.")
            .persist_interval;
        app.init_resource::<PersistedComponents>()
            .init_resource::<VitalWrites>()
            .init_resource::<ProgressionWrites>()
            .add_systems(PostUpdate, (apply_changes_combined, record_character_logout))
            .add_systems(PostUpdate, save_inventory_changes.before(apply_changes_combined))
            .add_systems(
                PostUpdate,
                apply_changes_periodically.run_if(on_timer(Duration::from_secs(persist_interval))),
            );
    }
}

pub(crate) trait AppPersistanceExt {
    fn track_component<T: ChangeTracked + Component<Mutability = bevy::ecs::component::Mutable>>(
        &mut self,
    ) -> &mut Self
    where
        T::ChangeItem: ApplyToDatabase;

    fn track_change_component<T: ChangeProvided + Component>(&mut self) -> &mut Self
    where
        T::Change: ApplyToDatabase;
}

impl AppPersistanceExt for App {
    fn track_component<T: ChangeTracked + Component<Mutability = bevy::ecs::component::Mutable>>(&mut self) -> &mut Self
    where
        T::ChangeItem: ApplyToDatabase,
    {
        let persist_interval = self
            .world()
            .get_resource::<GameConfig>()
            .expect("Game config should exist.")
            .persist_interval;
        self.add_systems(
            PostUpdate,
            (
                add_change_tracker::<T>,
                collect_changes::<T>,
                apply_changes_exit::<T>.after(collect_changes::<T>),
            ),
        )
        .add_systems(
            PostUpdate,
            apply_changes::<T>
                .run_if(on_timer(Duration::from_secs(persist_interval)))
                .after(collect_changes::<T>),
        );
        self
    }

    fn track_change_component<T: ChangeProvided + Component>(&mut self) -> &mut Self
    where
        T::Change: ApplyToDatabase,
    {
        let comp = self.world_mut().register_component::<T>();
        let mut persistence_collection = self
            .world_mut()
            .get_resource_mut::<PersistedComponents>()
            .expect("Persistence plugin should be initialized.");

        persistence_collection.0.push(PersistenceInfo {
            component: comp,
            change_provider: |c| {
                let c: &T = unsafe { c.deref::<T>() };
                Box::new(c.as_change())
            },
        });
        self
    }
}

fn add_change_tracker<T: ChangeTracked + Component<Mutability = bevy::ecs::component::Mutable>>(
    mut cmd: Commands,
    query: Query<Entity, Added<T>>,
) {
    for entity in query.iter() {
        let comp: PersistenceCollection<T> = PersistenceCollection::default();
        cmd.entity(entity).insert(comp);
    }
}

fn collect_changes<T: ChangeTracked + Component<Mutability = bevy::ecs::component::Mutable>>(
    mut query: Query<(&mut T, &mut PersistenceCollection<T>)>,
) {
    for (mut change_source, mut change_collection) in query.iter_mut() {
        let mut changes = change_source.bypass_change_detection().changes();
        if !changes.is_empty() {
            change_collection.changes.append(&mut changes);
        }
    }
}

fn apply_changes<T: ChangeTracked + Component<Mutability = bevy::ecs::component::Mutable>>(
    mut query: Query<(&Player, &mut PersistenceCollection<T>)>,
    task_creator: Res<TaskCreator>,
    pool: Res<DbPool>,
) where
    T::ChangeItem: ApplyToDatabase,
{
    for (player, mut changes) in query.iter_mut() {
        let changes = mem::take(&mut changes.changes);
        let optimized = changes.optimize();
        let character_id = player.character.id;
        let pool = pool.deref().deref().clone();
        task_creator.spawn(async move {
            for change in optimized {
                if let Err(e) = change.apply(character_id, &pool).await {
                    error!(error = %e, character_id = character_id, "Could not apply update");
                }
            }
        });
    }
}

fn apply_changes_exit<T: ChangeTracked + Component<Mutability = bevy::ecs::component::Mutable>>(
    mut query: Query<(&Player, &mut PersistenceCollection<T>)>,
    mut event_reader: MessageReader<ClientDisconnectedEvent>,
    task_creator: Res<TaskCreator>,
    pool: Res<DbPool>,
) where
    T::ChangeItem: ApplyToDatabase,
{
    for event in event_reader.read() {
        if let Ok((player, mut changes)) = query.get_mut(event.0) {
            let changes = mem::take(&mut changes.changes);
            let optimized = changes.optimize();
            let character_id = player.character.id;
            let pool = pool.deref().deref().clone();
            task_creator.spawn(async move {
                for change in optimized {
                    if let Err(e) = change.apply(character_id, &pool).await {
                        error!(error = %e, character_id = character_id, "Could not apply update");
                    }
                }
            });
        }
    }
}

pub(crate) fn flush_inventory(
    writes: &mut ProgressionWrites,
    tasks: &TaskCreator,
    pool: &PgPool,
    player: &Player,
    inventory: &mut PlayerInventory,
) {
    let changes = inventory.changes();
    if changes.is_empty() {
        return;
    }
    let character_id = player.character.id;
    let pool = pool.clone();
    let _ = writes.enqueue(tasks, player.user.id, async move {
        for change in changes.optimize() {
            if let Err(error) = change.apply(character_id, &pool).await {
                error!(%error, character_id, "Could not save inventory change");
            }
        }
    });
}

fn save_inventory_changes(
    mut query: Query<(&Player, &mut PlayerInventory)>,
    mut writes: ResMut<ProgressionWrites>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
) {
    for (player, mut inventory) in &mut query {
        flush_inventory(&mut writes, &tasks, &pool, player, inventory.bypass_change_detection());
    }
}

fn record_character_logout(
    mut disconnections: MessageReader<ClientDisconnectedEvent>,
    query: Query<&Player>,
    task_creator: Res<TaskCreator>,
    character_persistence: Res<CharacterPersistenceResource>,
) {
    for event in disconnections.read() {
        let Ok(player) = query.get(event.0) else {
            continue;
        };

        let character_id = player.character.id;
        let character_persistence = (*character_persistence).clone();
        task_creator.spawn(async move {
            if let Err(error) = character_persistence.record_logout(character_id).await {
                error!(character_id, %error, "Could not update last played time");
            }
        });
    }
}

fn apply_changes_combined(
    components: Res<PersistedComponents>,
    mut disconnections: MessageReader<ClientDisconnectedEvent>,
    task_creator: Res<TaskCreator>,
    db_pool: Res<DbPool>,
    query: Query<(EntityRef, &Player, &Position, &Health, &Mana, &GoldPouch), Without<IsResource>>,
    mut vital_writes: ResMut<VitalWrites>,
    mut progression_writes: ResMut<ProgressionWrites>,
    repository: Res<CharacterPersistenceResource>,
) {
    for event in disconnections.read() {
        let Ok((entity, player, position, health, mana, gold)) = query.get(event.0) else {
            continue;
        };

        let character_id = player.character.id;
        vital_writes.enqueue(&task_creator, &db_pool, character_id, VitalSnapshot::new(position, health, mana, gold));
        save_progression(&mut progression_writes, &task_creator, &repository, player, &entity);
        execute_db_update(&components, &task_creator, &db_pool, entity, character_id);
    }
}

fn apply_changes_periodically(
    components: Res<PersistedComponents>,
    task_creator: Res<TaskCreator>,
    db_pool: Res<DbPool>,
    query: Query<(EntityRef, &Player, &Position, &Health, &Mana, &GoldPouch), Without<IsResource>>,
    mut vital_writes: ResMut<VitalWrites>,
    mut progression_writes: ResMut<ProgressionWrites>,
    repository: Res<CharacterPersistenceResource>,
) {
    vital_writes.pending.retain(|_, task| !task.is_finished());
    progression_writes.0.retain(|_, task| !*task.borrow() && task.has_changed().is_ok());
    for (entity, player, position, health, mana, gold) in query.iter() {
        let character_id = player.character.id;
        vital_writes.enqueue(&task_creator, &db_pool, character_id, VitalSnapshot::new(position, health, mana, gold));
        save_progression(&mut progression_writes, &task_creator, &repository, player, &entity);
        execute_db_update(&components, &task_creator, &db_pool, entity, character_id);
    }
}

fn save_progression(
    writes: &mut ProgressionWrites,
    tasks: &TaskCreator,
    repository: &CharacterPersistenceResource,
    player: &Player,
    entity: &EntityRef,
) {
    let (Some(level), Some(exp), Some(sp)) = (entity.get::<Leveled>(), entity.get::<Experienced>(), entity.get::<SP>()) else {
        return;
    };
    let snapshot = SavedProgression {
        level: level.current_level(),
        max_level: level.max_level_reached(),
        exp: exp.experience(),
        sp_exp: exp.sp_experience(),
        sp: sp.current(),
        settled_quests: entity.get::<QuestJournal>().map_or_else(Vec::new, QuestJournal::settled_rewards),
    };
    let id = player.character.id;
    let repository = repository.clone();
    let _ = writes.enqueue(tasks, player.user.id, async move {
        if let Err(error) = repository.save_progression(id, snapshot).await {
            error!(%error, character_id = id, "Could not save character progression");
        }
    });
}

fn execute_db_update(
    components: &PersistedComponents,
    task_creator: &TaskCreator,
    db_pool: &PgPool,
    entity: EntityRef,
    character_id: u32,
) {
    for config in components.0.iter() {
        let Ok(ptr) = entity.get_by_id(config.component) else {
            continue;
        };

        let change = (config.change_provider)(ptr);
        let pool = db_pool.clone();

        task_creator.spawn(async move {
            if let Err(e) = change.apply(character_id, &pool).await {
                error!(error = %e, character_id = character_id, "Could not apply update");
            }
        });
    }
}
