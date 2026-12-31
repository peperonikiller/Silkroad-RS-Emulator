//! One FIFO per shard, shared by both gateway listeners. The agent alone
//! allocates capacity. A waiting connection owns no session or agent token.
use silkroad_gateway_protocol::{QueueUpdateStatus, SecurityError};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::sync::Notify;

const MAX_WAITING: usize = 4096;
const INITIAL_MS: u32 = 30_000;

#[derive(Clone, Default)]
pub(crate) struct Queues(Arc<Mutex<HashMap<u16, Line>>>);

#[derive(Default)]
struct Line {
    members: VecDeque<(u32, Arc<Notify>)>,
    full_since: Option<Instant>,
    ms_per_place: Option<u32>,
}

pub(crate) struct Ticket {
    queues: Queues,
    shard: u16,
    user: u32,
    pub(crate) turn: Arc<Notify>,
}

impl Queues {
    pub(crate) fn join(&self, shard: u16, user: u32) -> Result<Ticket, SecurityError> {
        let mut queues = self.0.lock().unwrap();
        let line = queues.entry(shard).or_default();
        if line.members.iter().any(|(id, _)| *id == user) {
            return Err(SecurityError::AlreadyConnected);
        }
        if line.members.len() >= MAX_WAITING {
            return Err(SecurityError::QueueLimitReached);
        }
        let turn = Arc::new(Notify::new());
        line.members.push_back((user, turn.clone()));
        Ok(Ticket {
            queues: self.clone(),
            shard,
            user,
            turn,
        })
    }
}

impl Ticket {
    pub(crate) fn status(&self) -> (bool, QueueUpdateStatus) {
        let queues = self.queues.0.lock().unwrap();
        let line = &queues[&self.shard];
        let position = line.members.iter().position(|(id, _)| *id == self.user).unwrap() + 1;
        (
            line.full_since.is_some(),
            QueueUpdateStatus::new(
                line.members.len() as u16,
                line.ms_per_place.unwrap_or(INITIAL_MS),
                position as u16,
            ),
        )
    }

    pub(crate) fn full(&self) {
        self.queues
            .0
            .lock()
            .unwrap()
            .get_mut(&self.shard)
            .unwrap()
            .full_since
            .get_or_insert_with(Instant::now);
    }

    pub(crate) fn admitted(&self) {
        let mut queues = self.queues.0.lock().unwrap();
        let line = queues.get_mut(&self.shard).unwrap();
        if let Some(start) = line.full_since.as_mut() {
            // 00BC755A multiplies by position in a 32-bit field.
            let sample = start.elapsed().as_millis().clamp(1_000, 900_000) as u32;
            line.ms_per_place = Some(line.ms_per_place.map_or(sample, |old| (3 * old + sample) / 4));
            *start = Instant::now();
        }
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        let mut queues = self.queues.0.lock().unwrap();
        let line = queues.get_mut(&self.shard).unwrap();
        let index = line.members.iter().position(|(id, _)| *id == self.user).unwrap();
        line.members.remove(index);
        if line.members.is_empty() {
            queues.remove(&self.shard);
        } else if index == 0 {
            line.members[0].1.notify_one();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn independent_lines_wake_the_next_connection_after_cancel_or_admission() {
        let q = Queues::default();
        let first = q.join(1, 10).unwrap();
        first.full();
        let second = q.join(1, 11).unwrap();
        let third = q.join(1, 12).unwrap();
        assert!(matches!(q.join(1, 11), Err(SecurityError::AlreadyConnected)));
        assert!(!q.join(2, 11).unwrap().status().0);
        assert_eq!(third.status().1.current_position, 3);
        drop(first);
        tokio::time::timeout(std::time::Duration::from_secs(1), second.turn.notified())
            .await
            .unwrap();
        assert_eq!(second.status().1.current_position, 1);
        assert_eq!(third.status().1.total_in_queue, 2);
        second.admitted();
        drop(second);
        assert_eq!(third.status().1.current_position, 1);
        assert_eq!(third.status().1.expected_wait_time, 1000);
        drop(third);
        assert!(q.0.lock().unwrap().is_empty());
    }

    #[test]
    fn bounded_and_middle_disconnect_preserves_order() {
        let q = Queues::default();
        let mut tickets: Vec<_> = (0..MAX_WAITING as u32).map(|id| q.join(7, id).unwrap()).collect();
        assert!(matches!(q.join(7, 9999), Err(SecurityError::QueueLimitReached)));
        tickets.remove(1);
        assert_eq!(tickets[1].status().1.current_position, 2);
        assert_eq!(
            q.join(7, 9999).unwrap().status().1.current_position as usize,
            MAX_WAITING
        );
    }
}
