use crate::comp::gold::GoldPouch;
use crate::comp::inventory::{save_inventory, PlayerInventory};
use crate::comp::exp::{Experienced, Leveled, SP};
use crate::comp::mastery::MasteryKnowledge;
use crate::comp::player::{Player, StatPoints};
use crate::comp::pos::Position;
use crate::comp::skill::SkillBook;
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
use silkroad_agent_persistence::{SavedProgression, SavedStats};
use std::mem;
use std::sync::Arc;
use std::time::Duration;

mod apply;

#[derive(Component)]
pub struct Persistable;

/// A transaction is changing the skill points, skills or masteries of this
/// player. The live values are older than the stored ones until it is applied,
/// so snapshots leave them out. It stays on a player that has to reload.
#[derive(Component)]
pub(crate) struct ProgressHold;

#[derive(Component)]
pub(crate) struct PersistenceCollection<T: ChangeTracked + Component<Mutability = bevy::ecs::component::Mutable>> {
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

mod paired;
mod queue;
pub(crate) use paired::{BalanceHold, BalanceWrite, HeldForReload, PairedWrite};
pub(crate) use queue::{retry_rolled_back, ProgressionWrites, WriteOutcome};

#[derive(Resource, Default)]
pub(crate) struct VitalWrites {
    held_balances: paired::HeldBalances,
}

impl VitalWrites {
    pub(crate) fn held(&self, character: u32) -> bool {
        self.held_balances.contains(character)
    }

    pub(crate) fn enqueue(
        &mut self,
        writes: &mut ProgressionWrites,
        tasks: &TaskCreator,
        pool: &PgPool,
        account: i32,
        id: u32,
        mut snapshot: VitalSnapshot,
    ) {
        // A periodic or disconnect save can capture the pre-exchange wallet
        // while both inventory rows and balances are changing together.
        if self.held(id) {
            snapshot.skip_balance();
        }
        save_all(writes, tasks, pool, account, id, "location and vitals", vec![Box::new(snapshot)]);
    }
}

/// Save values that belong together. Each of them must be safe to repeat.
fn save_all(
    writes: &mut ProgressionWrites,
    tasks: &TaskCreator,
    pool: &PgPool,
    account: i32,
    character: u32,
    what: &'static str,
    changes: Vec<Box<dyn ApplyToDatabase>>,
) {
    if changes.is_empty() {
        return;
    }
    let changes: Arc<[_]> = changes.into();
    let pool = pool.clone();
    writes.save(tasks, account, what, move || {
        let (changes, pool) = (changes.clone(), pool.clone());
        async move {
            for change in changes.iter() {
                change.apply(character, &pool).await?;
            }
            Ok::<_, sqlx::Error>(())
        }
    });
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
            .add_systems(Update, queue::end_failed_sessions)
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
    mut writes: ResMut<ProgressionWrites>,
    task_creator: Res<TaskCreator>,
    pool: Res<DbPool>,
) where
    T::ChangeItem: ApplyToDatabase,
{
    for (player, mut changes) in query.iter_mut() {
        save_tracked(&mut writes, &task_creator, &pool, player, &mut changes);
    }
}

fn apply_changes_exit<T: ChangeTracked + Component<Mutability = bevy::ecs::component::Mutable>>(
    mut query: Query<(&Player, &mut PersistenceCollection<T>)>,
    mut event_reader: MessageReader<ClientDisconnectedEvent>,
    mut writes: ResMut<ProgressionWrites>,
    task_creator: Res<TaskCreator>,
    pool: Res<DbPool>,
) where
    T::ChangeItem: ApplyToDatabase,
{
    for event in event_reader.read() {
        if let Ok((player, mut changes)) = query.get_mut(event.0) {
            save_tracked(&mut writes, &task_creator, &pool, player, &mut changes);
        }
    }
}

fn save_tracked<T: ChangeTracked + Component<Mutability = bevy::ecs::component::Mutable>>(
    writes: &mut ProgressionWrites,
    tasks: &TaskCreator,
    pool: &PgPool,
    player: &Player,
    changes: &mut PersistenceCollection<T>,
) where
    T::ChangeItem: ApplyToDatabase,
{
    let changes = mem::take(&mut changes.changes)
        .optimize()
        .into_iter()
        .map(|change| Box::new(change) as Box<dyn ApplyToDatabase>)
        .collect();
    save_all(writes, tasks, pool, player.user.id, player.character.id, "skills or hotbar", changes);
}

/// Queue every learned skill that is not saved yet. A transaction that lowers
/// a rank must come after them, or the old rank would be stored again.
pub(crate) fn flush_skills(
    writes: &mut ProgressionWrites,
    tasks: &TaskCreator,
    pool: &PgPool,
    player: &Player,
    book: &mut SkillBook,
    collected: &mut PersistenceCollection<SkillBook>,
) {
    collected.changes.append(&mut book.changes());
    save_tracked(writes, tasks, pool, player, collected);
}

struct PointSnapshot(u32);

#[async_trait::async_trait]
impl ApplyToDatabase for PointSnapshot {
    async fn apply(&self, character_id: u32, pool: &PgPool) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE characters SET sp = $1 WHERE id = $2")
            .bind(i32::try_from(self.0).unwrap_or(i32::MAX))
            .bind(character_id as i32)
            .execute(pool)
            .await
            .map(drop)
    }
}

/// Queue the masteries and the skill points as they are now. From the next
/// moment a transaction holds them. If its result is lost the last save leaves
/// both out, so what was learned and paid for has to be stored before.
pub(crate) fn flush_points(
    writes: &mut ProgressionWrites,
    tasks: &TaskCreator,
    pool: &PgPool,
    player: &Player,
    points: &SP,
    masteries: Option<&MasteryKnowledge>,
) {
    let mut changes: Vec<Box<dyn ApplyToDatabase>> = Vec::new();
    if let Some(masteries) = masteries {
        changes.push(Box::new(masteries.as_change()));
    }
    changes.push(Box::new(PointSnapshot(points.current())));
    save_all(writes, tasks, pool, player.user.id, player.character.id, "masteries and skill points", changes);
}

pub(crate) fn flush_inventory(
    writes: &mut ProgressionWrites,
    tasks: &TaskCreator,
    pool: &PgPool,
    player: &Player,
    inventory: &mut PlayerInventory,
) {
    // A move or swap would do something else when it is repeated after a lost
    // acknowledgement. The final content of every touched slot does not.
    let changes: Arc<[_]> = inventory.take_final_slots().into();
    if changes.is_empty() {
        return;
    }
    let character_id = player.character.id;
    let pool = pool.clone();
    writes.save(tasks, player.user.id, "inventory", move || {
        let (changes, pool) = (changes.clone(), pool.clone());
        async move { save_inventory(&pool, character_id, &changes, None).await }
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
    mut writes: ResMut<ProgressionWrites>,
    task_creator: Res<TaskCreator>,
    character_persistence: Res<CharacterPersistenceResource>,
) {
    for event in disconnections.read() {
        let Ok(player) = query.get(event.0) else {
            continue;
        };

        let character_id = player.character.id;
        let character_persistence = (*character_persistence).clone();
        writes.save(&task_creator, player.user.id, "last played time", move || {
            let character_persistence = character_persistence.clone();
            async move { character_persistence.record_logout(character_id).await }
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
        vital_writes.enqueue(
            &mut progression_writes, &task_creator, &db_pool, player.user.id, character_id,
            VitalSnapshot::new(position, health, mana, gold),
        );
        save_progression(&mut progression_writes, &task_creator, &repository, player, &entity);
        execute_db_update(&components, &mut progression_writes, &task_creator, &db_pool, entity, player);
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
    progression_writes.forget_finished();
    for (entity, player, position, health, mana, gold) in query.iter() {
        let character_id = player.character.id;
        vital_writes.enqueue(
            &mut progression_writes, &task_creator, &db_pool, player.user.id, character_id,
            VitalSnapshot::new(position, health, mana, gold),
        );
        save_progression(&mut progression_writes, &task_creator, &repository, player, &entity);
        execute_db_update(&components, &mut progression_writes, &task_creator, &db_pool, entity, player);
    }
}

fn save_progression(
    writes: &mut ProgressionWrites,
    tasks: &TaskCreator,
    repository: &CharacterPersistenceResource,
    player: &Player,
    entity: &EntityRef,
) {
    let Some(snapshot) = progression_snapshot(entity) else { return };
    let id = player.character.id;
    let repository = repository.clone();
    writes.save(tasks, player.user.id, "progression", move || {
        let (repository, snapshot) = (repository.clone(), snapshot.clone());
        async move { repository.save_progression(id, snapshot).await }
    });
}

/// Without the skill points while a transaction holds them.
fn progression_snapshot(entity: &EntityRef) -> Option<SavedProgression> {
    let (level, exp, sp) = (entity.get::<Leveled>()?, entity.get::<Experienced>()?, entity.get::<SP>()?);
    Some(SavedProgression {
        level: level.current_level(),
        max_level: level.max_level_reached(),
        exp: exp.experience(),
        sp_exp: exp.sp_experience(),
        sp: (!entity.contains::<ProgressHold>()).then_some(sp.current()),
        stats: entity.get::<StatPoints>().map(|points| SavedStats {
            strength: points.stats().strength(),
            intelligence: points.stats().intelligence(),
            points: points.remaining_points(),
        }),
        settled_quests: entity.get::<QuestJournal>().map_or_else(Vec::new, QuestJournal::settled_rewards),
    })
}

fn execute_db_update(
    components: &PersistedComponents,
    writes: &mut ProgressionWrites,
    task_creator: &TaskCreator,
    db_pool: &PgPool,
    entity: EntityRef,
    player: &Player,
) {
    if entity.contains::<ProgressHold>() {
        return;
    }
    let changes = components
        .0
        .iter()
        .filter_map(|config| Some((config.change_provider)(entity.get_by_id(config.component).ok()?)))
        .collect();
    save_all(writes, task_creator, db_pool, player.user.id, player.character.id, "masteries", changes);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_leaves_out_skill_points_while_a_transaction_holds_them() {
        let mut world = World::new();
        let player = world.spawn((Leveled::new(20, 20), Experienced::new(5, 6), SP::new(100))).id();
        let saved = |world: &World| progression_snapshot(&world.entity(player).into()).unwrap();
        assert_eq!(saved(&world).sp, Some(100));
        world.entity_mut(player).insert(ProgressHold);
        assert_eq!((saved(&world).sp, saved(&world).level), (None, 20));
        world.entity_mut(player).remove::<ProgressHold>();
        assert_eq!(saved(&world).sp, Some(100));
    }
}
