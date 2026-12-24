use crate::game::chest::LoadedAccountChest;
use crate::game::companions::PetKeeper;
use crate::game::jobs::Career;
use bevy::prelude::*;
use silkroad_agent_persistence::{
    CharacterReadError, CharacterWriteError, ListedCharacter, WorldJoinCharacter, WorldJoinError,
};
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

/// The character with everything that is loaded beside it.
pub(crate) struct Loaded {
    pub(crate) character: WorldJoinCharacter,
    pub(crate) chest: LoadedAccountChest,
    pub(crate) blocks: crate::game::block_list::BlockList,
    pub(crate) pets: Option<PetKeeper>,
    pub(crate) career: Option<Career>,
}

#[derive(Component)]
#[component(storage = "SparseSet")]
pub(crate) struct CharacterJoining {
    pub(crate) name: String,
    pub(crate) result: Receiver<Result<Loaded, WorldJoinError>>,
}

/// State of one client on the character selection.
///
/// It also owns the database jobs of that client. There is one place for each
/// kind of job, so a client that floods requests never has more than one of each
/// running. The database pool is shared with the saves of all other players.
#[derive(Component, Default)]
pub(crate) struct CharacterSelect {
    pub(crate) job_write: Option<Receiver<Result<Option<i16>, sqlx::Error>>>,
    pub(crate) characters: Option<Vec<ListedCharacter>>,
    /// Name that passed the last check. Only this one can be created.
    pub(crate) checked_name: Option<String>,
    pub(crate) list: Option<Receiver<Result<Vec<ListedCharacter>, CharacterReadError>>>,
    /// The list was requested again while it was loading. The running query may
    /// be older than the last change, so it is loaded once more afterwards.
    pub(crate) list_again: bool,
    pub(crate) name_check: Option<Receiver<Result<(String, bool), CharacterWriteError>>>,
    pub(crate) create: Option<Receiver<Result<(), CharacterWriteError>>>,
    pub(crate) delete: Option<Receiver<Result<bool, CharacterWriteError>>>,
    pub(crate) restore: Option<Receiver<Result<bool, CharacterWriteError>>>,
}

impl CharacterSelect {
    /// Whether a new list query has to start now. Repeated requests are merged.
    pub(crate) fn request_list(&mut self) -> bool {
        self.list_again = self.list.is_some();
        !self.list_again
    }
}

#[derive(Debug)]
pub(crate) struct JobCancelled;

/// Takes the result of a finished job and frees its place.
pub(crate) fn finished<T>(job: &mut Option<Receiver<T>>) -> Option<Result<T, JobCancelled>> {
    let result = match job.as_mut()?.try_recv() {
        Ok(result) => Ok(result),
        Err(TryRecvError::Empty) => return None,
        Err(TryRecvError::Closed) => Err(JobCancelled),
    };
    *job = None;
    Some(result)
}

#[test]
fn repeated_list_requests_run_one_query_at_a_time() {
    let mut select = CharacterSelect::default();
    assert!(select.request_list());
    let (done, job) = tokio::sync::oneshot::channel();
    select.list = Some(job);
    for _ in 0..1000 {
        assert!(!select.request_list());
    }
    assert!(finished(&mut select.list).is_none(), "the query is still running");
    assert!(select.list.is_some());
    let _ = done.send(Ok(Vec::new()));
    assert!(matches!(finished(&mut select.list), Some(Ok(Ok(_)))));
    assert!(select.list_again);
    assert!(select.request_list(), "the merged requests are answered with fresh data");
    assert!(!select.list_again);
}

#[test]
fn a_cancelled_job_frees_its_place() {
    let (done, job) = tokio::sync::oneshot::channel::<()>();
    let mut job = Some(job);
    drop(done);
    assert!(matches!(finished(&mut job), Some(Err(JobCancelled))));
    assert!(job.is_none());
}
