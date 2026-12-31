use crate::config::GameConfig;
use crate::population::ReservationError;
use crate::world::WorldData;
use crate::{CapacityController, LoginQueue};
use axum::extract::{FromRef, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{serve, Json, Router};
use serde::Serialize;
use silkroad_agent_persistence::{ServerUser, UserPersistence};
use silkroad_data::quest::QuestCategory;
use silkroad_rpc::{ReserveRequest, ReserveResponse, ServerStatusReport};
use std::time::Duration;
use tokio::net::TcpListener;
use tracing::error;

#[derive(Clone)]
struct Settings(u16, String);

#[derive(Serialize)]
struct AgentStatus {
    #[serde(flatten)]
    report: ServerStatusReport,
    accepting: bool,
    sessions: u16,
    total_slots: u16,
    offline_hunters: usize,
    reservations: usize,
    world: Option<WorldStatus>,
}

async fn handle_capacity(
    State(capacity): State<CapacityController>,
    State(queue): State<LoginQueue>,
    State(world): State<Option<WorldStatus>>,
) -> Json<AgentStatus> {
    let (accepting, sessions, reservations) = queue.status();
    Json(AgentStatus {
        report: ServerStatusReport {
            healthy: accepting,
            population: capacity.usage().into(),
        },
        accepting,
        sessions,
        total_slots: capacity.total_slots(),
        offline_hunters: queue.offline_hunters(),
        reservations,
        world,
    })
}

async fn handle_spot_request(
    State(settings): State<Settings>,
    State(user_persistence): State<UserPersistence>,
    State(login_queue): State<LoginQueue>,
    headers: HeaderMap,
    Json(reservation): Json<ReserveRequest>,
) -> Json<ReserveResponse> {
    let Some(passed_token) = headers.get("TOKEN") else {
        return Json(ReserveResponse::Error("Missing auth token.".to_string()));
    };
    let Ok(passed_token) = passed_token.to_str() else {
        return Json(ReserveResponse::Error("Invalid auth token.".to_string()));
    };

    if passed_token != settings.1 {
        return Json(ReserveResponse::Error("Invalid auth token.".to_string()));
    }

    let user = match user_persistence.server_user(reservation.user_id, settings.0).await {
        Ok(Some(user)) => user,
        Ok(None) => return Json(ReserveResponse::NotFound),
        Err(e) => {
            error!(user_id = reservation.user_id, "Could not fetch user from db: {}", e);
            return Json(ReserveResponse::NotFound);
        },
    };
    match reserve(&login_queue, user).await {
        Ok((id, duration)) => Json(ReserveResponse::Success {
            token: id,
            alive: duration.as_secs(),
        }),
        Err(ReservationError::AllTokensTaken) | Err(ReservationError::NoSpotsAvailable) => Json(ReserveResponse::Full),
        Err(ReservationError::NoSuchToken) => Json(ReserveResponse::NotFound), // This should never happen.
        Err(ReservationError::AlreadyPlaying) => Json(ReserveResponse::Duplicate),
    }
}

/// An account that is still playing gets its old session closed. That takes the
/// game loop a moment, so wait for it instead of making the player sign in twice.
async fn reserve(queue: &LoginQueue, user: ServerUser) -> Result<(u32, Duration), ReservationError> {
    let mut tries = 0;
    loop {
        match queue.reserve_spot(user.clone()) {
            Err(ReservationError::AlreadyPlaying) if tries < 30 => {
                tries += 1;
                tokio::time::sleep(Duration::from_millis(100)).await;
            },
            result => return result,
        }
    }
}

#[derive(Clone, Serialize)]
pub(crate) struct WorldStatus {
    loaded_regions: usize,
    max_level: u8,
    exp_rate: f32,
    sp_rate: f32,
    loot_rate: f64,
    disabled_regions: usize,
    unique_spawns: bool,
    quests: QuestStatus,
}

#[derive(Clone, Serialize)]
struct QuestStatus {
    normal: QuestGroupStatus,
    daily: QuestGroupStatus,
    event: QuestGroupStatus,
}

#[derive(Clone, Serialize)]
struct QuestGroupStatus {
    definitions: usize,
    available: usize,
}

impl WorldStatus {
    pub(crate) fn new(game: &GameConfig, loaded_regions: usize, available_normal_quests: usize) -> Self {
        let catalogue = WorldData::quests();
        let group = |category, available| QuestGroupStatus {
            definitions: catalogue.in_category(category).count(),
            available,
        };
        Self {
            loaded_regions,
            max_level: game.max_level,
            exp_rate: game.drop.experience,
            sp_rate: game.drop.sp_experience,
            loot_rate: game.loot.rate,
            disabled_regions: game.disabled_regions.len(),
            unique_spawns: game.unique_spawns_enabled,
            quests: QuestStatus {
                normal: group(QuestCategory::Normal, available_normal_quests),
                daily: group(QuestCategory::Daily, 0),
                event: group(QuestCategory::Event, 0),
            },
        }
    }
}

pub(crate) struct WebServer;

#[derive(Clone, FromRef)]
struct ServerState {
    user_persistence: UserPersistence,
    login_queue: LoginQueue,
    capacity: CapacityController,
    settings: Settings,
    world: Option<WorldStatus>,
}

impl WebServer {
    pub async fn run(
        server_id: u16,
        user_persistence: UserPersistence,
        login_queue: LoginQueue,
        capacity: CapacityController,
        token: String,
        listener: TcpListener,
        world: Option<WorldStatus>,
        admin: Router,
    ) {
        let state = ServerState {
            user_persistence,
            login_queue,
            capacity,
            settings: Settings(server_id, token),
            world,
        };

        let router = Router::new()
            .route("/status", get(handle_capacity))
            .route("/request", post(handle_spot_request))
            .with_state(state)
            .merge(admin);

        serve(listener, router.into_make_service())
            .await
            .expect("Should be able to bind webserver socket");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn signing_in_again_waits_for_the_old_session_to_close() {
        let user = ServerUser {
            id: 1,
            username: "player".into(),
            permissions: Default::default(),
            job: 0,
            premium_type: 0,
            premium_end: None,
        };
        let queue = LoginQueue::new(CapacityController::new(1), 30);
        let (token, _) = reserve(&queue, user.clone()).await.unwrap();
        let (session, _) = queue.hand_in_reservation(token, "player").unwrap();
        let waiting = tokio::spawn({
            let queue = queue.clone();
            async move { reserve(&queue, user).await }
        });
        while !session.is_replaced() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(!waiting.is_finished());
        drop(session);
        let (token, _) = waiting.await.unwrap().unwrap();
        assert!(queue.hand_in_reservation(token, "player").is_ok());
    }
}
