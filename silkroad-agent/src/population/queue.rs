use crate::population::capacity::{CapacityController, PlayingToken, QueueToken};
use bevy::prelude::*;
use rand::{rng, RngExt};
use silkroad_agent_persistence::ServerUser;
use std::collections::HashMap;
use std::ops::Add;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use thiserror::Error;

const MAX_TOKEN_TRIES: u8 = 10;

#[derive(Error, Debug)]
pub enum ReservationError {
    #[error("There are no more spots available")]
    NoSpotsAvailable,
    #[error("The user is still playing")]
    AlreadyPlaying,
    #[error("Couldn't find a unique session token")]
    AllTokensTaken,
    #[error("The given token does not exist")]
    NoSuchToken,
}

struct Reservation<T> {
    token: u32,
    content: T,
    timeout: Instant,
    // We simply keep this such that it will only be dropped when the reservation is over.
    // We don't _really_ need it otherwise.
    spot_token: QueueToken,
}

/// Session state lasts exactly as long as the account's playing token.
#[derive(Default)]
struct SessionFlags {
    replaced: AtomicBool,
    offline_hunt: AtomicBool,
}
type Sessions = Arc<Mutex<HashMap<i32, Arc<SessionFlags>>>>;

/// Held by the one session of an account until its connection is gone.
pub struct SessionToken {
    user_id: i32,
    flags: Arc<SessionFlags>,
    sessions: Sessions,
    spot: Option<PlayingToken>,
}

impl SessionToken {
    pub(crate) fn is_replaced(&self) -> bool {
        self.flags.replaced.load(Ordering::Acquire)
    }

    pub(crate) fn mark_offline_hunt(&self) {
        self.flags.offline_hunt.store(true, Ordering::Release);
    }
}

impl Drop for SessionToken {
    fn drop(&mut self) {
        // Free the spot first, so a waiting sign-in finds it when the account is free.
        self.spot.take();
        if let Ok(mut sessions) = self.sessions.lock() {
            sessions.remove(&self.user_id);
        }
    }
}

#[derive(Default)]
struct QueueState {
    reservations: Vec<Reservation<ServerUser>>,
    editing: std::collections::HashSet<i32>,
    draining: bool,
}

pub(crate) struct EditHold(LoginQueue, i32);

impl Drop for EditHold {
    fn drop(&mut self) {
        self.0.state.lock().unwrap().editing.remove(&self.1);
    }
}

#[derive(Clone, Resource)]
pub struct LoginQueue {
    capacity: CapacityController,
    state: Arc<Mutex<QueueState>>,
    sessions: Sessions,
    reservation_valid_time: u64,
}

impl LoginQueue {
    pub fn new(capacity: CapacityController, reservation_valid_time: u64) -> Self {
        LoginQueue {
            capacity,
            state: Arc::default(),
            sessions: Arc::default(),
            reservation_valid_time,
        }
    }

    /// Reserves the only spot of this account.
    ///
    /// The caller has checked the password, so the newest sign-in wins. An unused
    /// reservation is replaced at once. A running session is asked to close, and
    /// [`ReservationError::AlreadyPlaying`] is returned until it is gone. That way a
    /// player whose connection was lost is not locked out by the old session.
    pub(crate) fn reserve_spot(&self, content: ServerUser) -> Result<(u32, Duration), ReservationError> {
        let mut state = self.state.lock().expect("Reservation mutex should not be poisoned");
        if state.draining || state.editing.contains(&content.id) {
            return Err(ReservationError::NoSpotsAvailable);
        }
        let reservations = &mut state.reservations;
        Self::cleanup_registrations(reservations);

        let sessions = self.sessions.lock().expect("Session mutex should not be poisoned");
        if let Some(flags) = sessions.get(&content.id) {
            flags.replaced.store(true, Ordering::Release);
            return Err(ReservationError::AlreadyPlaying);
        }
        drop(sessions);

        let previous = reservations.iter().position(|reservation| reservation.content.id == content.id);
        let queue_token = match previous {
            Some(index) => Some(reservations.remove(index).spot_token),
            None => self.capacity.add_queue(),
        };
        let queue_token = match queue_token {
            Some(token) => token,
            None => return Err(ReservationError::NoSpotsAvailable),
        };

        let current_time = Instant::now();
        let timeout = current_time.add(Duration::from_secs(self.reservation_valid_time));
        let mut rng = rng();
        let mut id = rng.random_range(u32::MIN..u32::MAX);
        let mut tries = 0u8;
        while reservations.iter().any(|reservation| reservation.token == id) {
            if tries >= MAX_TOKEN_TRIES {
                // TODO make this never happen
                return Err(ReservationError::AllTokensTaken);
            }

            id = rng.random_range(u32::MIN..u32::MAX);
            tries += 1;
        }

        let reservation = Reservation {
            token: id,
            timeout,
            content,
            spot_token: queue_token,
        };
        reservations.push(reservation);
        Ok((id, Duration::from_secs(self.reservation_valid_time - 1)))
    }

    /// Starts the session of a reservation. The token alone is not enough, the
    /// client also has to name the account it belongs to.
    pub(crate) fn hand_in_reservation(
        &self,
        token: u32,
        username: &str,
    ) -> Result<(SessionToken, ServerUser), ReservationError> {
        let mut state = self.state.lock().expect("Reservation mutex should not be poisoned");
        let reservations = &mut state.reservations;
        Self::cleanup_registrations(reservations);

        match reservations.iter().position(|reservation| {
            reservation.token == token && reservation.content.username.eq_ignore_ascii_case(username)
        }) {
            Some(index) => {
                let reservation = reservations.remove(index);
                let user_id = reservation.content.id;
                let flags = Arc::new(SessionFlags::default());
                self.sessions
                    .lock()
                    .expect("Session mutex should not be poisoned")
                    .insert(user_id, flags.clone());
                let session = SessionToken {
                    user_id,
                    flags,
                    sessions: self.sessions.clone(),
                    spot: Some(self.capacity.start_playing(reservation.spot_token)),
                };
                Ok((session, reservation.content))
            },
            _ => Err(ReservationError::NoSuchToken),
        }
    }

    pub(crate) fn drain(&self) -> bool {
        let mut state = self.state.lock().expect("Reservation mutex should not be poisoned");
        state.draining = true;
        state.reservations.clear();
        self.capacity.admitted() == 0
    }

    // Check and close admission under the reservation lock. A new login either wins
    // the lock and blocks the restart, or finds admission closed.
    pub(crate) fn try_idle_restart(&self) -> bool {
        let mut state = self.state.lock().unwrap();
        Self::cleanup_registrations(&mut state.reservations);
        // A detached hunt can only exit through the normal disconnect/save
        // pipeline. Keep its capacity until that completes. Never admit a
        // restart over a live player, unattended stall, or login in flight.
        let sessions = self.sessions.lock().unwrap();
        if state.draining || !state.editing.is_empty() || !state.reservations.is_empty()
            || usize::from(self.capacity.admitted()) != sessions.len()
            || sessions.values().any(|s| !s.offline_hunt.load(Ordering::Acquire)) {
            return false;
        }
        state.draining = true;
        true
    }

    fn busy(&self, state: &mut QueueState, user: i32) -> bool {
        Self::cleanup_registrations(&mut state.reservations);
        state.draining || state.editing.contains(&user)
            || state.reservations.iter().any(|r| r.content.id == user)
            || self.sessions.lock().unwrap().contains_key(&user)
    }

    /// Portal starts never evict an existing login or reservation.
    pub(crate) fn begin_hunt(&self, user_id: i32) -> Option<SessionToken> {
        let mut state = self.state.lock().unwrap();
        if self.busy(&mut state, user_id) { return None; }
        let spot = self.capacity.add_queue()?;
        let flags = Arc::new(SessionFlags::default());
        self.sessions.lock().unwrap().insert(user_id, flags.clone());
        Some(SessionToken { user_id, flags, sessions: self.sessions.clone(),
            spot: Some(self.capacity.start_playing(spot)) })
    }

    pub(crate) fn account_busy(&self, user: i32) -> bool {
        self.busy(&mut self.state.lock().unwrap(), user)
    }

    pub(crate) fn hold_offline(&self, user: i32) -> Option<EditHold> {
        let mut state = self.state.lock().unwrap();
        if self.busy(&mut state, user) {
            return None;
        }
        state.editing.insert(user);
        Some(EditHold(self.clone(), user))
    }

    pub(crate) fn offline_hunters(&self) -> usize {
        self.sessions.lock().unwrap().values().filter(|s| s.offline_hunt.load(Ordering::Acquire)).count()
    }

    pub(crate) fn status(&self) -> (bool, u16, usize) {
        let mut state = self.state.lock().expect("Reservation mutex should not be poisoned");
        Self::cleanup_registrations(&mut state.reservations);
        let reserved = state.reservations.len();
        (!state.draining, self.capacity.admitted() - reserved as u16, reserved)
    }

    fn cleanup_registrations(reservations: &mut Vec<Reservation<ServerUser>>) {
        let now = Instant::now();
        reservations.retain(|reservation| reservation.timeout > now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(id: i32, username: &str) -> ServerUser {
        ServerUser {
            id,
            username: username.into(),
            permissions: Default::default(),
            job: 0,
            premium_type: 0,
            premium_end: None,
        }
    }

    fn queue(capacity: u16) -> LoginQueue {
        LoginQueue::new(CapacityController::new(capacity), 30)
    }

    #[test]
    fn manual_restart_can_drain_only_detached_hunters() {
        let queue = queue(3);
        let (token, _) = queue.reserve_spot(user(1, "hunter")).unwrap();
        let (hunter, _) = queue.hand_in_reservation(token, "hunter").unwrap();
        hunter.mark_offline_hunt();
        assert_eq!(queue.offline_hunters(), 1);
        let (token, _) = queue.reserve_spot(user(2, "online")).unwrap();
        assert!(!queue.try_idle_restart());
        let (online, _) = queue.hand_in_reservation(token, "online").unwrap();
        assert!(!queue.try_idle_restart());
        drop(online);
        let edit = queue.hold_offline(3).unwrap();
        assert!(!queue.try_idle_restart());
        drop(edit);
        assert!(queue.try_idle_restart());
        assert!(!queue.drain(), "still saving the offline hunter");
        assert!(queue.reserve_spot(user(2, "online")).is_err());
        drop(hunter);
        assert!(queue.drain());
        assert_eq!(queue.offline_hunters(), 0);
    }

    #[test]
    fn web_hunt_does_not_replace_a_session_or_bypass_capacity() {
        let q = queue(1);
        let lease = q.begin_hunt(1).unwrap();
        assert!(q.begin_hunt(1).is_none());
        assert!(!lease.is_replaced());
        assert!(q.begin_hunt(2).is_none());
        drop(lease);
        let _hold = q.hold_offline(1).unwrap();
        assert!(q.begin_hunt(1).is_none());
        assert!(q.begin_hunt(2).is_some());
    }

    #[test]
    fn dashboard_admission_interlock() {
        let queue = queue(2);
        let hold = queue.hold_offline(1).unwrap();
        assert!(queue.reserve_spot(user(1, "one")).is_err());
        assert!(!queue.try_idle_restart());
        drop(hold);
        let (token, _) = queue.reserve_spot(user(1, "one")).unwrap();
        assert!(queue.hold_offline(1).is_none());
        assert!(!queue.try_idle_restart());
        let (session, _) = queue.hand_in_reservation(token, "one").unwrap();
        assert!(queue.hold_offline(1).is_none());
        assert!(queue.hold_offline(2).is_some());
        assert!(!queue.try_idle_restart());
        assert!(!session.is_replaced());
        drop(session);
        assert!(queue.try_idle_restart());
        assert!(!queue.try_idle_restart());
        assert!(queue.reserve_spot(user(2, "two")).is_err());
        assert!(queue.hold_offline(2).is_none());
    }

    #[test]
    fn one_account_never_uses_more_than_one_spot() {
        let queue = queue(2);
        let mut last = 0;
        for _ in 0..10 {
            last = queue.reserve_spot(user(1, "one")).unwrap().0;
        }
        assert_eq!(queue.status(), (true, 0, 1));
        let (session, _) = queue.hand_in_reservation(last, "one").unwrap();
        for _ in 0..10 {
            assert!(matches!(
                queue.reserve_spot(user(1, "one")),
                Err(ReservationError::AlreadyPlaying)
            ));
        }
        assert_eq!(queue.status(), (true, 1, 0));
        assert!(queue.reserve_spot(user(2, "two")).is_ok());
        drop(session);
        assert_eq!(queue.status(), (true, 0, 1));
    }

    #[test]
    fn only_the_newest_reservation_is_valid() {
        let queue = queue(1);
        let (old, _) = queue.reserve_spot(user(1, "one")).unwrap();
        let (new, _) = queue.reserve_spot(user(1, "one")).unwrap();
        if old != new {
            assert!(queue.hand_in_reservation(old, "one").is_err());
        }
        assert!(queue.hand_in_reservation(new, "one").is_ok());
    }

    #[test]
    fn signing_in_again_replaces_the_running_session() {
        let queue = queue(1);
        let (token, _) = queue.reserve_spot(user(1, "one")).unwrap();
        let (session, _) = queue.hand_in_reservation(token, "one").unwrap();
        assert!(!session.is_replaced());
        assert!(queue.reserve_spot(user(1, "one")).is_err());
        assert!(session.is_replaced());
        drop(session);
        let (token, _) = queue.reserve_spot(user(1, "one")).unwrap();
        let (session, _) = queue.hand_in_reservation(token, "one").unwrap();
        assert!(!session.is_replaced());
    }

    #[test]
    fn a_token_belongs_to_its_account() {
        let queue = queue(1);
        let (token, _) = queue.reserve_spot(user(1, "Player")).unwrap();
        for wrong in ["", "other", "Player2"] {
            assert!(matches!(
                queue.hand_in_reservation(token, wrong),
                Err(ReservationError::NoSuchToken)
            ));
        }
        // A wrong guess leaves the reservation usable for its owner.
        assert!(queue.hand_in_reservation(token, "Player").is_ok());
    }
}
