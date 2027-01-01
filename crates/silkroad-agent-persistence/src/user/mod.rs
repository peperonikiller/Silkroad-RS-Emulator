mod postgres;

use chrono::{DateTime, Utc};
use sqlx::PgPool;

#[derive(Clone)]
pub struct UserPersistence {
    pool: PgPool,
}

impl UserPersistence {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn server_user(&self, id: u32, server_id: u16) -> Result<Option<ServerUser>, UserReadError> {
        postgres::load_server_user(&self.pool, id, server_id).await
    }

    pub async fn job_distribution(&self, server_id: u16) -> Result<ServerJobDistribution, UserReadError> {
        postgres::load_job_distribution(&self.pool, server_id).await
    }
}

#[derive(Clone, Debug)]
pub struct ServerUser {
    pub id: i32,
    pub username: String,
    pub permissions: GamePermissions,
    pub job: i16,
    pub premium_type: i16,
    pub premium_end: Option<DateTime<Utc>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GameRole {
    #[default]
    Player,
    GameMaster,
    GameAdministrator,
    EventMaster,
    Developer,
}

impl GameRole {
    fn from_database(role: &str) -> Self {
        match role {
            "gm" => Self::GameMaster,
            "ga" => Self::GameAdministrator,
            "em" => Self::EventMaster,
            "developer" => Self::Developer,
            _ => Self::Player,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct GamePermissions {
    role: GameRole,
    command_grants: Vec<i16>,
}

impl GamePermissions {
    /// A game master with these commands. Only tests build one, everybody else comes from the database.
    #[doc(hidden)]
    pub fn game_master_for_tests(command_grants: &[i16]) -> Self {
        Self { role: GameRole::GameMaster, command_grants: command_grants.to_vec() }
    }

    /// Apply only to the world session's copy, after loading the character by owner.
    /// A display name or web role alone must never authorize staff operations.
    pub fn for_character(&self, flagged: bool, name: &str) -> Self {
        let mut result = self.clone();
        if self.role == GameRole::Player {
            if flagged && name.starts_with("[GM]") && name.len() > 4 {
                result.role = GameRole::GameMaster;
            } else {
                result.command_grants.clear();
            }
        }
        result
    }

    pub fn effective_role(&self) -> GameRole {
        self.role
    }

    pub fn can_open_console(&self) -> bool {
        self.role != GameRole::Player
    }

    pub fn is_developer(&self) -> bool {
        self.role == GameRole::Developer
    }

    pub fn can_execute(&self, command_id: i16) -> bool {
        match self.role {
            GameRole::Player => false,
            GameRole::Developer => true,
            _ => self.command_grants.contains(&command_id),
        }
    }
}

#[cfg(test)]
mod permissions_tests {
    use super::*;

    #[test]
    fn character_scope_does_not_leak_to_other_slots() {
        let account = GamePermissions { role: GameRole::Player, command_grants: vec![6, 14] };
        let gm = account.for_character(true, "[GM]Test");
        assert_eq!(gm.effective_role(), GameRole::GameMaster);
        assert_eq!(account.effective_role(), GameRole::Player);
        assert!(gm.can_open_console() && gm.can_execute(6) && !gm.is_developer() && !gm.can_execute(7));
        for (flag, name) in [(false,"[GM]Test"), (true,"Test"), (false,"Test")] {
            let other = account.for_character(flag, name);
            assert!(!other.can_open_console() && !other.can_execute(6));
        }
        assert!(!account.can_open_console());
    }

    #[test]
    fn ordinary_or_unknown_role_denies_even_if_given_a_grant() {
        for name in ["player", "unknown"] {
            let permissions = GamePermissions {
                role: GameRole::from_database(name),
                command_grants: vec![6, 7, 14, 15],
            };
            assert!(!permissions.can_open_console());
            assert!(!permissions.can_execute(6));
        }
    }

    #[test]
    fn staff_roles_only_execute_granted_commands() {
        for name in ["gm", "ga", "em"] {
            let permissions = GamePermissions {
                role: GameRole::from_database(name),
                command_grants: vec![6],
            };
            assert!(permissions.can_open_console());
            assert!(permissions.can_execute(6));
            assert!(!permissions.can_execute(7));
            assert!(!permissions.is_developer());
        }
    }

    #[test]
    fn developer_role_has_console_and_supported_commands() {
        let permissions = GamePermissions {
            role: GameRole::from_database("developer"),
            command_grants: vec![],
        };
        assert!(permissions.can_open_console());
        assert!(permissions.is_developer());
        assert!([6, 7, 14, 15].into_iter().all(|id| permissions.can_execute(id)));
    }
}

impl PartialEq for ServerUser {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.username == other.username
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ServerJobDistribution {
    pub hunters: u32,
    pub thieves: u32,
}

#[derive(Debug, thiserror::Error)]
pub enum UserReadError {
    #[error("user database query failed: {0}")]
    Database(#[from] sqlx::Error),
}
