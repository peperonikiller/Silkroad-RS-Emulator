use crate::agent::component::Agent;
use crate::agent::state::Dead;
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::player::{Player, PlayerBundle};
use crate::comp::pos::Position;
use crate::comp::skill::Hotbar;
use crate::comp::visibility::Visibility;
use crate::comp::{GameEntity, Playing};
use crate::game::companions::PetKeeper;
use crate::game::jobs::Career;
use crate::config::{ConfiguredMastery, GameConfig, MasteryConfig};
use crate::ext::{CharacterPersistenceResource, DbPool, EntityIdPool, Navmesh};
use crate::game::block_list::BlockList;
use crate::game::chest::{load_account_chest, AccountChest};
use crate::game::daylight::DaylightCycle;
use crate::game::hwan::BerserkLevel;
use crate::game::macro_settings::MacroSession;
use crate::game::starter_gear::StarterGearResource;
use crate::input::PlayerInputEvent;
use crate::login::job_distribution::JobDistribution;
use crate::event::ClientDisconnectedEvent;
use crate::login::{jobs, names, CharacterJoining, CharacterSelect, Loaded};
use crate::population::{LoginQueue, ReservationError};
use crate::server_plugin::ServerId;
use crate::sync::LastSynchronizedEquipment;
use crate::tasks::TaskCreator;
use crate::game::quest::{QuestJournal, QuestSession, StarterQuests};
use crate::persistence::ProgressionWrites;
use crate::world::WorldData;
use bevy::prelude::*;
use cgmath::{Vector2, Vector3};
use chrono::{TimeZone, Utc};
use silkroad_agent_persistence::{CharacterOwner, CharacterRace, CharacterReadError, NewCharacter, NewCharacterItem, WorldJoinError};
use silkroad_cluster_proto::login_control::AttemptLimiter;
use silkroad_data::common::RefOrigin;
use silkroad_data::masterydata::RefMasteryData;
use silkroad_data::DataEntry;
use silkroad_definitions::type_id::{ObjectEntity, ObjectRace, ObjectType};
use silkroad_game_base::{Character, Heading, LocalLocation, LocalPosition, Race};
use silkroad_protocol::titles::{AchievementUpdate, OwnedTitles, TitleResponse, TitleUpdate};
use silkroad_protocol::auth::{AuthRequest, AuthResponse, AuthResult, AuthResultError, UnknownLargePacket};
use silkroad_protocol::character::{
    CharacterJoinRequest, CharacterJoinResponse, CharacterListAction, CharacterListContent, CharacterListError,
    CharacterListRequest, CharacterListRequestAction, CharacterListResponse, CharacterListResult,
};
use silkroad_protocol::inventory::{
    BagContent, InventoryItemData,
};
use silkroad_protocol::skill::{HotbarItem, MasteryData};

use silkroad_protocol::spawn::{CharacterSpawn, CharacterSpawnEnd, CharacterSpawnStart};
use silkroad_protocol::world::{ActionState, AliveState, BodyState, CelestialSync, CelestialUpdate, EntityState};
use silkroad_protocol::PackedSilkroadTime;
use silkroad_starter_gear::{StarterGear, StarterGearSelectionError, StarterSelection};
use std::collections::HashSet;
use std::net::IpAddr;
use std::time::{Duration, Instant};
use tokio::sync::oneshot::error::TryRecvError;
use tracing::{debug, warn};

mod skills;

pub(crate) fn handle_list_request(
    pool: Res<DbPool>,
    mut query: Query<(&Client, &Playing, &mut CharacterSelect)>,
    task_creator: Res<TaskCreator>,
    character_persistence: Res<CharacterPersistenceResource>,
    job_distribution: Res<JobDistribution>,
    server_id: Res<ServerId>,
    settings: Res<GameConfig>,
    starter_gear: Res<StarterGearResource>,
    mut reader: MessageReader<PlayerInputEvent<CharacterListRequest>>,
) {
    for event in reader.read() {
        let Ok((client, playing, mut character_list)) = query.get_mut(event.player) else {
            tracing::warn!(player = ?event.player, "Skipped stale character selection input");
            continue;
        };
        match &event.input.action {
            CharacterListRequestAction::Create {
                character_name,
                ref_id,
                scale,
                chest,
                pants,
                boots,
                weapon,
            } => {
                if character_list.create.is_some() {
                    continue;
                }
                if let Err(error) = names::check_new_name(character_name) {
                    character_list.checked_name = None;
                    client.send(CharacterListResponse::new(
                        CharacterListAction::Create, CharacterListResult::error(error),
                    ));
                    continue;
                }
                if !can_create_character_with_name(&character_list, &character_name) {
                    debug!(id = ?client.0.id(), "Tried to create character without checking name first.");
                    client.send(CharacterListResponse::new(
                        CharacterListAction::Create,
                        CharacterListResult::error(CharacterListError::InvalidCharacterData),
                    ));
                    continue;
                }

                character_list.checked_name = None;
                let character = match create_character_from(
                    playing.0.id,
                    server_id.0,
                    character_name.to_string(),
                    *ref_id,
                    *scale,
                    *chest,
                    *pants,
                    *boots,
                    *weapon,
                    &starter_gear.0,
                ) {
                    Ok(character) => character,
                    Err(error) => {
                        warn!(
                            ?error,
                            reference_id = ref_id,
                            "Rejected invalid character creation data"
                        );
                        client.send(CharacterListResponse::new(
                            CharacterListAction::Create,
                            CharacterListResult::error(CharacterListError::InvalidCharacterData),
                        ));
                        continue;
                    },
                };
                if settings.disabled_regions.contains(&character.region) {
                    warn!(region = character.region, "Starting region is closed");
                    client.send(CharacterListResponse::new(
                        CharacterListAction::Create,
                        CharacterListResult::error(CharacterListError::InvalidCharacterData),
                    ));
                    continue;
                }
                let character_persistence = (*character_persistence).clone();
                character_list.create =
                    Some(task_creator.create_task(async move { character_persistence.create(character).await }));
            },
            CharacterListRequestAction::List => {
                tracing::info!(id = ?client.id(), "Roster requested");
                jobs::request_character_list(
                    &mut character_list,
                    playing,
                    &server_id,
                    &task_creator,
                    &character_persistence,
                );
            },
            CharacterListRequestAction::Delete { character_name } => {
                if character_list.delete.is_some() {
                    continue;
                }
                if !has_user_character_with_name(&character_list, character_name) {
                    client.send(CharacterListResponse::new(
                        CharacterListAction::Delete,
                        CharacterListResult::error(CharacterListError::InvalidName),
                    ));
                    continue;
                }

                let owner = CharacterOwner {
                    user_id: playing.0.id,
                    server_id: server_id.0,
                };
                let name = character_name.to_string();
                let deletion_minutes = settings.deletion_time;
                let character_persistence = (*character_persistence).clone();
                character_list.delete = Some(task_creator.create_task(async move {
                    character_persistence
                        .start_deletion(owner, &name, deletion_minutes)
                        .await
                }));
            },
            CharacterListRequestAction::CheckName { character_name } => {
                if character_list.name_check.is_some() {
                    continue;
                }
                character_list.checked_name = None;
                if let Err(error) = names::check_new_name(character_name) {
                    client.send(CharacterListResponse::new(
                        CharacterListAction::CheckName,
                        CharacterListResult::error(error),
                    ));
                    continue;
                }
                let server_id = server_id.0;
                let name = character_name.to_string();
                let character_persistence = (*character_persistence).clone();
                character_list.name_check = Some(task_creator.create_task(async move {
                    let available = character_persistence.is_name_available(server_id, &name).await?;
                    Ok((name, available))
                }));
            },
            CharacterListRequestAction::Restore { character_name } => {
                if character_list.restore.is_some() {
                    continue;
                }
                if !has_user_character_with_name(&character_list, character_name) {
                    client.send(CharacterListResponse::new(
                        CharacterListAction::Restore,
                        CharacterListResult::error(CharacterListError::InvalidName),
                    ));
                    continue;
                }

                let owner = CharacterOwner {
                    user_id: playing.0.id,
                    server_id: server_id.0,
                };
                let name = character_name.to_string();
                let character_persistence = (*character_persistence).clone();
                character_list.restore =
                    Some(task_creator.create_task(async move { character_persistence.restore(owner, &name).await }));
            },
            CharacterListRequestAction::ShowJobSpread => {
                let (hunter_perc, thief_perc) = job_distribution.spread();
                send_job_spread(client, hunter_perc, thief_perc);
            },
            CharacterListRequestAction::AssignJob { character_name, job } => {
                let job = i16::from(*job);
                if character_list.job_write.is_some() {
                    continue;
                }
                if !matches!(job, 1 | 2) || !has_user_character_with_name(&character_list, character_name) {
                    client.send(CharacterListResponse::new(CharacterListAction::AssignJob,
                        CharacterListResult::error(CharacterListError::JobConfirmationFailed)));
                    continue;
                }
                let db = (*pool).clone();
                let user = playing.0.id;
                let shard = i32::from(server_id.0);
                character_list.job_write = Some(task_creator.create_task(async move {
                    super::jobs::save_job(&db, user, shard, job).await
                }));
            },
        }
    }
}

pub(crate) fn handle_join(
    query: Query<(Entity, &Client, &Playing, Option<&CharacterJoining>), With<CharacterSelect>>,
    active: Query<&Player>,
    character_persistence: Res<CharacterPersistenceResource>,
    pool: Res<DbPool>,
    task_creator: Res<TaskCreator>,
    mut progression: ResMut<ProgressionWrites>,
    server_id: Res<ServerId>,
    settings: Res<GameConfig>,
    mut cmd: Commands,
    mut reader: MessageReader<PlayerInputEvent<CharacterJoinRequest>>,
) {
    if reader.is_empty() {
        return;
    }
    // Two sessions for the same character would have competing progression
    // snapshots, including a reward that was committed but not yet settled.
    let mut in_use: HashSet<_> = active.iter()
        .map(|player| (player.user.id, player.character.name.clone()))
        .chain(query.iter().filter_map(|(_, _, playing, joining)| {
            Some((playing.0.id, joining?.name.clone()))
        }))
        .collect();
    for event in reader.read() {
        let Ok((entity, client, playing, joining)) = query.get(event.player) else {
            continue;
        };
        if joining.is_some() {
            continue;
        }

        let owner = CharacterOwner {
            user_id: playing.0.id,
            server_id: server_id.0,
        };
        let name = event.input.character_name.clone();
        tracing::info!(id = ?client.id(), "Character join requested");
        if !in_use.insert((owner.user_id, name.clone())) {
            refuse_join(client, CharacterListError::FailedToJoinWorld);
            continue;
        }
        let pending_name = name.clone();
        let character_persistence = (*character_persistence).clone();
        let pool = (*pool).clone();
        let use_blocks = settings.systems.block_list;
        let companions = settings.systems.companions;
        let jobs = settings.systems.jobs;
        let receiver = progression.enqueue_join(&task_creator, owner.user_id, async move {
            let character = character_persistence.world_join(owner, &name).await?;
            let mut chest = match load_account_chest(&pool, owner.user_id).await {
                Ok(chest) => chest,
                Err(error) => {
                    warn!(user_id = owner.user_id, %error, "Failed to load account chest; using empty default");
                    Default::default()
                },
            };
            let blocks = if use_blocks { BlockList::load(&pool, character.id).await.map_err(CharacterReadError::from)? } else { BlockList::default() };
            if companions {
                crate::game::companions::storage::load_states(&pool, owner.user_id, &mut chest)
                    .await.map_err(CharacterReadError::from)?;
            }
            // Without its pets a player can join, but every used scroll stays locked.
            let pets = if companions {
                crate::game::companions::load(&pool, character.id)
                    .await
                    .inspect_err(|error| warn!(character_id = character.id, %error, "Failed to load pets"))
                    .ok()
                    .map(PetKeeper::from_stored)
            } else {
                None
            };
            // Without its career the character plays on, but as if it had no job.
            let career = if jobs {
                crate::game::jobs::load(&pool, character.id)
                    .await
                    .inspect_err(|error| warn!(character_id = character.id, %error, "Failed to load the job"))
                    .ok()
            } else {
                None
            };
            Ok(Loaded { character, chest, blocks, pets, career })
        });
        cmd.entity(entity).insert(CharacterJoining { name: pending_name, result: receiver });
    }
}

/// Start locks the character list (00FE5AD1). A refused join only shows its
/// message (00FEEEED) and leaves the lock, so nobody could try again or leave.
/// Every reply to a list request opens it (00FEEE98), and `Nothing` is the only
/// error without a message of its own (00FF8230).
fn refuse_join(client: &Client, error: CharacterListError) {
    client.send(CharacterJoinResponse::error(error));
    client.send(CharacterListResponse::new(
        CharacterListAction::List,
        CharacterListResult::error(CharacterListError::Nothing),
    ));
}

pub(crate) fn handle_character_join_received(
    mut query: Query<(Entity, &Client, &Playing, &mut CharacterJoining)>,
    mut cmd: Commands,
    mut allocator: ResMut<EntityIdPool>,
    settings: Res<GameConfig>,
    starter_quests: Res<StarterQuests>,
    navmesh: Res<Navmesh>,
    daycycle: Res<DaylightCycle>,
) {
    for (entity, client, playing, mut joining) in query.iter_mut() {
        let Loaded { character: mut loaded, chest: loaded_chest, blocks, pets, career } = match joining.result.try_recv() {
            Ok(Ok(data)) => data,
            Ok(Err(WorldJoinError::NotFound)) => {
                refuse_join(client, CharacterListError::FailedToJoinWorld);
                cmd.entity(entity).remove::<CharacterJoining>();
                continue;
            },
            Ok(Err(WorldJoinError::PendingDeletion)) => {
                refuse_join(client, CharacterListError::InvalidName);
                cmd.entity(entity).remove::<CharacterJoining>();
                continue;
            },
            Ok(Err(error)) => {
                warn!(
                    user_id = playing.0.id,
                    ?error,
                    "Could not load character for world join"
                );
                refuse_join(client, CharacterListError::FailedToJoinWorld);
                cmd.entity(entity).remove::<CharacterJoining>();
                continue;
            },
            Err(TryRecvError::Empty) => continue,
            Err(error) => {
                warn!(
                    user_id = playing.0.id,
                    ?error,
                    "Character world-join task was cancelled"
                );
                refuse_join(client, CharacterListError::FailedToJoinWorld);
                cmd.entity(entity).remove::<CharacterJoining>();
                continue;
            },
        };

        if settings.disabled_regions.contains(&loaded.location.region) {
            warn!(
                character_id = loaded.id,
                region = loaded.location.region,
                "Character is in a closed region"
            );
            refuse_join(client, CharacterListError::FailedToJoinWorld);
            cmd.entity(entity).remove::<CharacterJoining>();
            continue;
        }

        let Some(character_data) = WorldData::characters().find_id(loaded.reference_id) else {
            warn!(
                reference_id = loaded.reference_id,
                "Character references unknown world data"
            );
            refuse_join(client, CharacterListError::FailedToJoinWorld);
            cmd.entity(entity).remove::<CharacterJoining>();
            continue;
        };
        let Some(inventory) = PlayerInventory::from_loaded(&loaded.items, crate::game::quest::unlocked_capacity(&loaded.quests, loaded.mall_bag_expanded)) else {
            warn!(
                character_id = loaded.id,
                "Character inventory contains unknown item data"
            );
            refuse_join(client, CharacterListError::FailedToJoinWorld);
            cmd.entity(entity).remove::<CharacterJoining>();
            continue;
        };
        let Some(unique_id) = allocator.request_id() else {
            refuse_join(client, CharacterListError::ReachedCapacity);
            cmd.entity(entity).remove::<CharacterJoining>();
            continue;
        };

        let quest_journal = QuestJournal::restore(&mut loaded, &starter_quests, settings.max_level);
        let berserk_level = BerserkLevel(loaded.berserk_level);
        let macro_session = MacroSession::restore(std::mem::take(&mut loaded.macro_settings));
        let player = Player::from_loaded(playing.0.clone(), &loaded);
        let gold = GoldPouch::new(loaded.gold);
        // Normalize legacy Rust shortcuts without discarding unknown client actions.
        for (_, kind, data) in &mut loaded.hotbar {
            if *kind == 2 {
                *kind = HotbarItem::SKILL;
            } else if *kind == 1 {
                if let Some(item) = loaded.items.iter().find(|it| (17..=241).contains(&it.slot) && it.reference_id == *data) {
                    *kind = HotbarItem::INVENTORY;
                    *data = u32::from(item.slot);
                }
            }
        }
        let hotbar = Hotbar::from_list(&loaded.hotbar);
        let location = loaded.location;
        let spawn_xy = LocalLocation((location.region).into(), Vector2::new(location.x, location.z));
        let spawn_y = match navmesh.height_for(spawn_xy) {
            // The place is checked below, on the floor where the player was.
            _ if spawn_xy.0.is_dungeon() => location.y,
            Some(terrain_y) if location.y < terrain_y - 5.0 => terrain_y,
            _ => location.y,
        };
        let position = Position::new(
            LocalPosition(
                (location.region).into(),
                Vector3::new(location.x, spawn_y, location.z),
            )
            .to_global(),
            Heading::from(location.heading),
        );
        let position = crate::game::arena::rescue(position, &player, &navmesh);
        let position =
            crate::game::caves::settle(position, player.character.race, player.return_teleport_id, &navmesh);
        let agent = Agent::from_character_data(character_data);
        let game_entity = GameEntity {
            ref_id: loaded.reference_id,
            unique_id,
        };
        let last_synchronized_equipment = LastSynchronizedEquipment::from_inventory(&inventory);

        let bundle = PlayerBundle::new(
            player,
            game_entity,
            inventory,
            gold,
            agent,
            position,
            Visibility::with_radius(500.),
            hotbar,
        );
        let dead = bundle.player.character.current_hp == 0;
        client.send(CharacterJoinResponse::success());
        let markers = send_spawn(
            client,
            &bundle.game_entity,
            &bundle.player.character,
            &bundle.player.user,
            bundle.player.preferences.guide_flags,
            berserk_level,
            BodyState::None,
            0,
            crate::game::arena::TeamMarks::default(),
            &bundle.inventory,
            &bundle.pos,
            &bundle.agent,
            settings.max_level,
            crate::game::events::client_flags(&settings),
            &settings.masteries,
            &bundle.hotbar,
            &macro_session,
            &quest_journal,
            &starter_quests,
            &blocks,
            pets.as_ref(),
            career.as_ref(),
            daycycle.snapshot(),
        );
        let mut quest_session = QuestSession::default();
        quest_session.reset_projection(markers);

        cmd.entity(entity)
            .insert((
                bundle,
                last_synchronized_equipment,
                quest_journal,
                quest_session,
                macro_session,
                AccountChest::from_loaded(&loaded_chest),
                blocks,
                berserk_level,
            ))
            .remove::<CharacterSelect>()
            .remove::<CharacterJoining>();
        if dead {
            cmd.entity(entity).insert(Dead);
        }
        if let Some(mut pets) = pets {
            pets.target_trade = career.as_ref().is_some_and(|c| c.target_trade);
            pets.working = career.is_some() && playing.0.job != 0;
            cmd.entity(entity).insert(pets);
        }
        if let Some(career) = career {
            cmd.entity(entity).insert(career);
        }
    }
}

/// Counts wrong session tokens. A token is a random number that is valid for
/// seconds, so a few attempts are plenty for a real client.
#[derive(Resource)]
pub(crate) struct SessionGuesses {
    connections: AttemptLimiter<Entity>,
    sources: AttemptLimiter<IpAddr>,
}

impl Default for SessionGuesses {
    fn default() -> Self {
        let minute = Duration::from_secs(60);
        Self {
            connections: AttemptLimiter::new(3, minute, minute),
            sources: AttemptLimiter::new(20, minute, minute),
        }
    }
}

impl SessionGuesses {
    /// Returns whether this attempt may be checked. Loopback is only limited per
    /// connection, because a local proxy would make all players share it.
    fn begin(&mut self, connection: Entity, source: IpAddr, now: Instant) -> bool {
        self.connections.begin(&connection, now).is_some()
            && (source.is_loopback() || self.sources.begin(&source, now).is_some())
    }

    fn accepted(&mut self, connection: Entity, source: IpAddr, now: Instant) {
        self.connections.clear(&connection);
        if !source.is_loopback() {
            self.sources.refund(&source, now);
        }
    }
}

/// Disconnects sessions whose account signed in again. They save and leave like
/// any other lost connection, and the new sign-in waits for that.
pub(crate) fn close_replaced_sessions(
    query: Query<(Entity, &Playing)>,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
) {
    for (entity, playing) in &query {
        if playing.1.is_replaced() {
            tracing::info!(user_id = playing.0.id, "Closing a session, the account signed in again");
            disconnect.write(ClientDisconnectedEvent(entity));
        }
    }
}

pub(crate) fn handle_auth(
    query: Query<(Entity, &Client), Without<Playing>>,
    mut cmd: Commands,
    login_queue: Res<LoginQueue>,
    mut guesses: ResMut<SessionGuesses>,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
    mut reader: MessageReader<PlayerInputEvent<AuthRequest>>,
) {
    // Playing is inserted through deferred commands. Process each connection
    // at most once per tick, without holding up unrelated connections.
    let mut accepted = HashSet::new();
    for event in reader.read() {
        let Ok((entity, client)) = query.get(event.player) else {
            continue;
        };
        if accepted.contains(&entity) {
            continue;
        }
        let source = client.remote_address().ip();
        let now = Instant::now();
        if !guesses.begin(entity, source, now) {
            warn!(id = ?client.id(), %source, "Closing a connection after too many wrong session tokens");
            send_login_result(client, AuthResult::error(AuthResultError::InvalidData));
            disconnect.write(ClientDisconnectedEvent(entity));
            continue;
        }
        match login_queue.hand_in_reservation(event.input.token, &event.input.username) {
            Ok((token, user)) => {
                guesses.accepted(entity, source, now);
                accepted.insert(entity);
                tracing::info!(id = ?client.id(), "Agent authentication accepted");
                cmd.entity(entity)
                    .insert(Playing(user, token))
                    .insert(CharacterSelect::default());
                send_login_result(client, AuthResult::success());
            },
            Err(err) => match err {
                ReservationError::NoSuchToken | ReservationError::AlreadyPlaying => {
                    send_login_result(client, AuthResult::error(AuthResultError::InvalidData));
                },
                ReservationError::NoSpotsAvailable | ReservationError::AllTokensTaken => {
                    send_login_result(client, AuthResult::error(AuthResultError::ServerFull));
                },
            },
        }
    }
}

fn send_login_result(client: &Client, result: AuthResult) {
    client.send(AuthResponse::new(result))
}

fn has_user_character_with_name(charselect: &CharacterSelect, character_name: &str) -> bool {
    charselect
        .characters
        .as_ref()
        .map(|chars| chars.iter().any(|character| character.name == character_name))
        .unwrap_or(false)
}

fn can_create_character_with_name(charselect: &CharacterSelect, name: &str) -> bool {
    if let Some(ref checked_name) = charselect.checked_name {
        if checked_name != name {
            return false;
        }
        true
    } else {
        false
    }
}

fn send_job_spread(client: &Client, hunters: u8, thieves: u8) {
    client.send(CharacterListResponse::new(
        CharacterListAction::ShowJobSpread,
        CharacterListResult::ok(CharacterListContent::jobspread(hunters, thieves)),
    ));
}

fn configured_mastery_matches(configured: &ConfiguredMastery, mastery: &RefMasteryData) -> bool {
    if configured.ref_id != mastery.ref_id {
        return false;
    }

    match configured.secondary_id {
        None => mastery.secondary.is_none(),
        Some(secondary_id) => mastery.secondary.map_or(0, |id| id.get()) == secondary_id,
    }
}

fn mastery_data_for_spawn(
    race: Race,
    persisted_masteries: &[(u32, u8)],
    mastery_references: &[RefMasteryData],
    config: &MasteryConfig,
) -> Vec<MasteryData> {
    let configured_masteries = match race {
        Race::Chinese => &config.chinese,
        Race::European => &config.european,
    };

    configured_masteries
        .iter()
        .filter_map(|configured| {
            mastery_references
                .iter()
                .find(|mastery| configured_mastery_matches(configured, mastery))
        })
        .map(|mastery| {
            let id = mastery.ref_id();
            let level = persisted_masteries
                .iter()
                .find_map(|(persisted_id, level)| (*persisted_id == id).then_some(*level))
                .unwrap_or(0);
            MasteryData::new(id, level)
        })
        .collect()
}

// The 1.696 spawn packet has a one-byte count. Preserve every quest by
// streaming the rest as ordinary 0x30D6 updates after CharacterSpawnEnd.
fn spawn_marker_batches<T>(markers: &[T]) -> (&[T], &[T]) {
    markers.split_at(markers.len().min(usize::from(u8::MAX)))
}

pub(crate) fn send_spawn(
    client: &Client,
    entity: &GameEntity,
    character_data: &Character,
    user: &silkroad_agent_persistence::ServerUser,
    guide_flags: u64,
    berserk_level: BerserkLevel,
    body_state: BodyState,
    pvp_team: u8,
    teams: crate::game::arena::TeamMarks,
    inventory: &PlayerInventory,
    position: &Position,
    agent: &Agent,
    max_level: u8,
    event_flags: u32,
    mastery_config: &MasteryConfig,
    hotbar: &Hotbar,
    macros: &MacroSession,
    journal: &QuestJournal,
    starter_quests: &StarterQuests,
    blocks: &BlockList,
    pets: Option<&PetKeeper>,
    career: Option<&Career>,
    clock: CelestialSync,
) -> Vec<silkroad_protocol::quest::QuestMapMarker> {
    client.send(CharacterSpawnStart);

    let entity_state = EntityState {
        alive: if character_data.current_hp == 0 {
            AliveState::Dead
        } else {
            AliveState::Spawning
        },
        unknown1: 0,
        action_state: ActionState::None,
        body_state,
        unknown2: 0,
        walk_speed: agent.walking_speed,
        run_speed: agent.running_speed,
        berserk_speed: EntityState::NORMAL_PLAYER_ACTION_DURATION,
        active_buffs: vec![],
    };

    let mut inventory_items = Vec::new();
    let mut avatar_items = Vec::new();
    let mut job_items = Vec::new();
    for (slot, item) in inventory.items() {
        let avatar = crate::game::avatars::cell(slot);
        let job = crate::game::jobs::gear::cell(slot);
        let mut content_data = crate::game::chest::build_item_content_data(item);
        if let Some(state) = pets.and_then(|pets| pets.resting_scroll(item)) {
            content_data.pet_state = Some(state);
        }
        let entry = InventoryItemData {
            slot: avatar.or(job).unwrap_or_else(|| slot.into()),
            rent_data: crate::game::devil::rent(item),
            content_data,
        };
        if avatar.is_some() {
            avatar_items.push(entry);
        } else if job.is_some() {
            job_items.push(entry);
        } else {
            inventory_items.push(entry);
        }
    }

    let mut skills = skills::SpawnSkills::new(&character_data.skills, WorldData::skills(), crate::agent::chain::is_follow_up);

    let now = Utc::now();
    let mut spawn = CharacterSpawn::new(
        silkroad_protocol::spawn::pack_client_server_time(now),
        entity.ref_id,
        character_data.scale,
        character_data.level,
        character_data.max_level,
        character_data.exp,
        character_data.sp_exp,
        character_data.gold,
        character_data.sp,
        character_data.stat_points,
        character_data.berserk_points,
        character_data.current_hp,
        character_data.current_mp,
        character_data.beginner_mark,
        0,
        0,
        0,
        berserk_level.0,
        pvp_team,
        0,
        Utc.with_ymd_and_hms(2000, 1, 1, 0, 0, 0).unwrap(),
        0,
        max_level,
        BagContent::new(inventory.size() as u8, inventory_items),
        BagContent::new(5, avatar_items),
        mastery_data_for_spawn(
            character_data.race,
            &character_data.masteries,
            WorldData::masteries(),
            mastery_config,
        ),
        std::mem::take(&mut skills.learned),
        journal.completed(),
        starter_quests.active(journal),
        entity.unique_id,
        position.as_protocol(),
        position.as_standing(),
        entity_state,
        character_data.name.clone(),
        Career::information(career, user.job),
        0,
        None,
        0xFF,
        // 009F4FD0 returns this as the own ID. The party (00712F40), drops and
        // the arena compare it with the unique IDs that the server sends there.
        entity.unique_id,
        user.permissions.can_open_console(),
        skills.shortcuts(hotbar),
    );
    spawn.job_bag = BagContent::new(crate::game::jobs::gear::CELLS, job_items);
    if let Some(career) = career {
        spawn.specialty_bag = career.specialty_bag(user.job, character_data.skills.iter().copied());
    }
    spawn.unknown_18 = guide_flags;
    (spawn.unknown_8fa, spawn.unknown_17) = (teams.battle, teams.capture);
    spawn.unknown_21 |= event_flags;
    // DD88B6 sets the same 32-bit identifier checked by the party panel.
    spawn.unknown_20 = crate::game::party::world_layer(&position);
    [spawn.blocked_mail, spawn.blocked_whispers, spawn.blocked_party_matching] = blocks.names();
    let markers = starter_quests.markers(
        character_data.race, character_data.level, journal, position.as_protocol().region,
    );
    spawn.collection_book = journal.book.themes();
    spawn.attendance_events = crate::game::attendance::active_events(now.date_naive());
    let (snapshot, additional) = spawn_marker_batches(&markers);
    spawn.quest_markers = snapshot.to_vec();
    client.send(spawn);

    finish_spawn(client, entity.unique_id, clock);
    for &marker in additional {
        client.send(marker);
    }
    send_spawn_extras(client, entity.unique_id, macros, &skills);
    markers
}

/// 34A6 creates the player object in the client and 3020 gives it its ID. One
/// frame later the client builds its windows and sends 34C6. The market window
/// keeps the ID from that moment, so 3020 cannot wait for 34C6.
fn finish_spawn(client: &Client, unique_id: u32, clock: CelestialSync) {
    client.send(CharacterSpawnEnd);
    client.send(CelestialUpdate::new(unique_id, clock.day, clock.hour, clock.minute));
}

fn send_spawn_extras(client: &Client, unique_id: u32, macros: &MacroSession, skills: &skills::SpawnSkills) {
    client.send(skills.macros(macros.projection()));
    client.send(AchievementUpdate::from(UnknownLargePacket::known()));
    client.send(TitleUpdate::List { titles: OwnedTitles::default() });
    client.send(TitleResponse::Worn { unique_id, title: 0 });
}

pub(crate) fn create_character_from(
    user_id: i32,
    server_id: u16,
    character_name: String,
    ref_id: u32,
    scale: u8,
    chest: u32,
    pants: u32,
    boots: u32,
    weapon: u32,
    starter_gear: &StarterGear,
) -> Result<NewCharacter, CharacterCreationError> {
    let character_reference = WorldData::characters()
        .find_id(ref_id)
        .ok_or(CharacterCreationError::UnknownCharacter(ref_id))?;
    if !character_reference.common.service
        || !matches!(
            ObjectType::from_type_id(&character_reference.common.type_id),
            Some(ObjectType::Entity(ObjectEntity::Player))
        )
    {
        return Err(CharacterCreationError::InvalidCharacter(ref_id));
    }

    let (race, object_race) = match character_reference.common.country {
        RefOrigin::Chinese => (CharacterRace::Chinese, ObjectRace::Chinese),
        RefOrigin::European => (CharacterRace::European, ObjectRace::European),
        RefOrigin::General => return Err(CharacterCreationError::InvalidCharacter(ref_id)),
    };
    let gate = starter_gate(match race {
        CharacterRace::Chinese => Race::Chinese,
        CharacterRace::European => Race::European,
    })?;
    let items = starter_gear.prepare(StarterSelection {
        race: object_race,
        chest,
        pants,
        boots,
        weapon,
    })?;

    Ok(NewCharacter {
        owner: CharacterOwner { user_id, server_id },
        name: character_name,
        race,
        reference_id: ref_id,
        scale,
        level: 1,
        max_level: 1,
        strength: 20,
        intelligence: 20,
        stat_points: 0,
        current_hp: 200,
        current_mp: 200,
        x: f32::from(gate.spawn_x),
        y: f32::from(gate.spawn_y),
        z: f32::from(gate.spawn_z),
        region: gate.spawn_region.id(),
        beginner_mark: true,
        gold: 5_000_000,
        items: items
            .into_iter()
            .map(|item| NewCharacterItem {
                reference_id: item.reference_id,
                upgrade_level: item.upgrade_level,
                variance: None,
                slot: item.slot,
                amount: item.amount,
            })
            .collect(),
    })
}

pub(crate) fn starter_gate(race: Race) -> Result<&'static silkroad_data::teleport::TeleportLocation, CharacterCreationError> {
    let (gate_id, gate_code) = match race {
        Race::Chinese => (1, "GATE_CH"),
        Race::European => (20, "GATE_EU"),
    };
    WorldData::teleports()
        .get(&gate_id)
        .filter(|gate| gate.active && gate.code == gate_code)
        .ok_or(CharacterCreationError::MissingStartGate(gate_code))
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum CharacterCreationError {
    #[error("unknown character reference {0}")]
    UnknownCharacter(u32),
    #[error("character reference {0} is not an active playable character")]
    InvalidCharacter(u32),
    #[error(transparent)]
    StarterGear(#[from] StarterGearSelectionError),
    #[error("missing active starter gate {0}")]
    MissingStartGate(&'static str),
}

#[cfg(test)]
mod tests {
    use super::*;
    use silkroad_protocol::character::CharacterJoinResult;
    use std::num::NonZeroU8;

    #[test]
    fn spawn_marker_count_fits_one_byte_without_losing_quest_updates() {
        for count in [0, 254, 255, 256, 275, 706] {
            let markers: Vec<_> = (0..count).collect();
            let (snapshot, additional) = spawn_marker_batches(&markers);
            assert_eq!(snapshot.len(), count.min(255));
            assert_eq!(additional.len(), count.saturating_sub(255));
            assert!(snapshot.iter().chain(additional).eq(markers.iter()));
        }
    }

    /// The client compares this value with the member IDs of its party
    /// (00712F40), with the owner of a drop and with the fallen player of an
    /// arena match. The server uses the unique ID in all of them.
    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
    fn the_client_learns_its_unique_id_as_its_own_id() {
        let path = std::env::var_os("SILKROAD_MEDIA_PK2").unwrap();
        WorldData::load_data_from(&pk2_sync::sync::readonly::Pk2::open_readonly(path, "169841").unwrap()).unwrap();
        let (connection, peer) = skrillax_server::Connection::detached();
        let me = crate::chat::fixture::player(7, "One");
        let place = silkroad_game_base::GlobalPosition(cgmath::Vector3::new(2000.0, 0.0, 2000.0));
        send_spawn(
            &Client(connection),
            &GameEntity { unique_id: 5001, ref_id: 1907 },
            &me.character,
            &me.user,
            0,
            BerserkLevel(3),
            BodyState::None,
            0xff,
            crate::game::arena::TeamMarks::default(),
            &crate::game::spend_item::bag(&[]),
            &Position::new(place, silkroad_game_base::Heading(0.0)),
            // Returning with a running buff keeps the movement bonus only.
            &Agent::new(16.0, 88.5, 177.0),
            110,
            0,
            &MasteryConfig::default(),
            &Hotbar::default(),
            &MacroSession::default(),
            &QuestJournal::default(),
            &StarterQuests::default(),
            &BlockList::default(),
            None,
            None,
            CelestialSync { day: 3, hour: 18, minute: 5 },
        );
        let spawns = crate::chat::fixture::received::<CharacterSpawn>(&peer);
        assert_eq!(spawns.iter().map(|spawn| (spawn.jid, spawn.berserk_level)).collect::<Vec<_>>(), [(5001, 3)]);
        let state = &spawns[0].entity_state;
        assert_eq!((state.walk_speed, state.run_speed, state.berserk_speed), (16.0, 88.5, 100.0));
    }

    #[test]
    fn a_refused_join_opens_the_character_list_again() {
        let (connection, peer) = skrillax_server::Connection::detached();
        let client = Client(connection);
        for error in [CharacterListError::FailedToJoinWorld, CharacterListError::ReachedCapacity] {
            refuse_join(&client, error);
            let refusal = peer.sent().unwrap();
            let refusal = refusal.as_packet::<CharacterJoinResponse>().unwrap();
            assert!(matches!(refusal.result, CharacterJoinResult::Failure { error: told } if told == error));
            let list = peer.sent().unwrap();
            let list = list.as_packet::<CharacterListResponse>().unwrap();
            assert_eq!(list.action, CharacterListAction::List);
            assert!(matches!(list.result, CharacterListResult::Failure { error: CharacterListError::Nothing }));
            assert!(peer.sent().is_none());
        }
    }

    #[test]
    fn the_client_learns_its_id_right_behind_the_spawn() {
        let (connection, peer) = skrillax_server::Connection::detached();
        finish_spawn(&Client(connection), 2800, CelestialSync { day: 3, hour: 18, minute: 5 });
        assert!(peer.sent().unwrap().as_packet::<CharacterSpawnEnd>().is_some());
        let own = *peer.sent().unwrap().as_packet::<CelestialUpdate>().unwrap();
        assert_eq!((own.unique_id, own.moon_position, own.hour, own.minute), (2800, 3, 18, 5));
        assert!(peer.sent().is_none());
    }

    #[test]
    fn wrong_tokens_are_limited_per_connection_and_address() {
        let mut world = World::new();
        let mut guesses = SessionGuesses::default();
        let source = IpAddr::from([203, 0, 113, 5]);
        let now = Instant::now();
        let first = world.spawn_empty().id();
        assert!((0..3).all(|_| guesses.begin(first, source, now)));
        assert!(!guesses.begin(first, source, now));
        let others: Vec<_> = (0..20).map(|_| world.spawn_empty().id()).collect();
        let checked = others.iter().filter(|entity| guesses.begin(**entity, source, now)).count();
        assert_eq!(checked, 17);
        let player = world.spawn_empty().id();
        assert!(guesses.begin(player, IpAddr::from([198, 51, 100, 7]), now));
        // Reconnecting with valid tokens is never limited.
        for _ in 0..100 {
            let entity = world.spawn_empty().id();
            let home = IpAddr::from([198, 51, 100, 8]);
            assert!(guesses.begin(entity, home, now));
            guesses.accepted(entity, home, now);
        }
    }

    #[test]
    fn only_the_checked_name_can_be_created() {
        let mut select = CharacterSelect::default();
        assert!(!can_create_character_with_name(&select, "GuildTest"));
        select.checked_name = Some("GuildTest".into());
        assert!(can_create_character_with_name(&select, "GuildTest"));
        assert!(!can_create_character_with_name(&select, "guildtest"));
    }

    fn mastery(ref_id: u16, secondary_id: Option<u8>) -> RefMasteryData {
        RefMasteryData {
            enabled: true,
            ref_id,
            secondary: secondary_id.and_then(NonZeroU8::new),
            id: format!("mastery-{ref_id}-{secondary_id:?}"),
            weapons: Vec::new(),
        }
    }

    fn mastery_config(chinese: &[(u16, Option<u8>)], european: &[(u16, Option<u8>)]) -> MasteryConfig {
        let configured = |(ref_id, secondary_id): &(u16, Option<u8>)| ConfiguredMastery {
            ref_id: *ref_id,
            secondary_id: *secondary_id,
        };

        MasteryConfig {
            chinese: chinese.iter().map(configured).collect(),
            european: european.iter().map(configured).collect(),
            ..Default::default()
        }
    }

    fn mastery_levels(masteries: Vec<MasteryData>) -> Vec<(u32, u8)> {
        masteries
            .into_iter()
            .map(|mastery| (mastery.id, mastery.level))
            .collect()
    }

    #[test]
    fn chinese_spawn_uses_configured_masteries_at_persisted_or_zero_level() {
        let references = vec![
            mastery(257, None),
            mastery(258, None),
            mastery(259, None),
            mastery(277, Some(0)),
            mastery(277, Some(1)),
            mastery(277, Some(2)),
            mastery(277, Some(3)),
            mastery(276, None),
            mastery(513, None),
        ];

        let config = mastery_config(
            &[(276, None), (277, Some(2)), (257, None), (277, Some(0))],
            &[(513, None)],
        );
        let actual = mastery_levels(mastery_data_for_spawn(
            Race::Chinese,
            &[(257, 4), (277, 7), (513, 9)],
            &references,
            &config,
        ));

        assert_eq!(actual, vec![(276, 0), (277, 7), (257, 4), (277, 7)]);

        let trained = mastery_data_for_spawn(Race::Chinese, &[(276, 17)], &references, &config);
        assert_eq!(mastery_levels(trained), vec![(276, 17), (277, 0), (257, 0), (277, 0)]);
    }

    #[test]
    fn european_spawn_uses_only_the_european_configuration() {
        let references = vec![
            mastery(257, None),
            mastery(513, None),
            mastery(514, None),
            mastery(515, None),
            mastery(516, None),
            mastery(517, None),
            mastery(518, None),
        ];

        let config = mastery_config(&[(257, None)], &[(518, None), (515, None)]);
        let actual = mastery_levels(mastery_data_for_spawn(
            Race::European,
            &[(515, 3)],
            &references,
            &config,
        ));

        assert_eq!(actual, vec![(518, 0), (515, 3)]);
    }
}
