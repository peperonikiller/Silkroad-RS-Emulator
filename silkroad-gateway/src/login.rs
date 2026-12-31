use bcrypt::{hash, verify, DEFAULT_COST};
use silkroad_cluster_proto::config::{LoginControlConfig, SecondaryPasswordConfig};
use silkroad_cluster_proto::login_control::AttemptLimiter;
use sqlx::PgPool;
use std::net::IpAddr;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tracing::{error, warn};

/// No account can have a longer name, so longer ones are refused before they
/// reach the database or the attempt counters.
const MAX_USERNAME_BYTES: usize = 64;

#[derive(sqlx::FromRow, Clone, PartialEq)]
pub(crate) struct LoginDbResult {
    pub(crate) id: i32,
    password: String,
    passcode: Option<String>,
}

impl std::fmt::Debug for LoginDbResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LoginDbResult([REDACTED])")
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum LoginResult {
    Success(LoginDbResult),
    MissingPasscode,
    InvalidCredentials {
        max_attempts: u32,
        current_attempts: u32,
    },
    Blocked,
    /// The database could not answer. This says nothing about the credentials.
    Unavailable,
}

pub(crate) enum RegistrationResult {
    Success,
    UsernameTaken,
    DatabaseError,
}

/// Limits wrong guesses.
///
/// Wrong passwords count per source address, and per account *and* source
/// address. They never lock an account for everyone: that would let anybody who
/// knows an account name keep its owner out. The cost is that guesses spread over
/// many addresses are only limited per address.
///
/// Passcodes count per account from any address. Whoever gets that far already
/// proved to know the password, so a stranger cannot use this to lock a player out.
///
/// Loopback is not limited by address. The launcher service relays all HTTPS
/// sign-ins from there, so a single guesser would lock out every player. The
/// service has its own request limit.
pub(crate) struct LoginLimits {
    enabled: bool,
    max_attempts: u32,
    state: Mutex<LimitState>,
}

struct LimitState {
    sources: AttemptLimiter<IpAddr>,
    accounts: AttemptLimiter<(IpAddr, String)>,
    passcodes: AttemptLimiter<String>,
}

impl Default for LoginLimits {
    fn default() -> Self {
        Self::new(&LoginControlConfig::default(), &SecondaryPasswordConfig::default())
    }
}

impl LoginLimits {
    pub(crate) fn new(login: &LoginControlConfig, passcode: &SecondaryPasswordConfig) -> Self {
        let lockout = Duration::from_secs(u64::from(passcode.lockout_minutes) * 60);
        LoginLimits {
            enabled: login.enabled,
            max_attempts: login.max_account_attempts.max(1),
            state: Mutex::new(LimitState {
                sources: AttemptLimiter::new(
                    login.max_ip_attempts,
                    Duration::from_secs(login.ip_window_secs),
                    Duration::from_secs(login.ip_penalty_secs),
                ),
                accounts: AttemptLimiter::new(
                    login.max_account_attempts,
                    Duration::from_secs(login.account_window_secs),
                    Duration::from_secs(login.account_penalty_secs),
                ),
                passcodes: AttemptLimiter::new(passcode.max_attempts, lockout, lockout),
            }),
        }
    }

    fn state(&self) -> MutexGuard<'_, LimitState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn counts(&self, source: IpAddr) -> bool {
        self.enabled && !source.is_loopback()
    }

    /// Counts a password attempt before it is checked. Returns the number of
    /// attempts so far, or `None` if this address has to wait.
    fn begin_password(&self, source: IpAddr, username: &str, now: Instant) -> Option<u32> {
        if !self.counts(source) {
            return Some(1);
        }
        let mut state = self.state();
        state.sources.begin(&source, now)?;
        let attempts = state.accounts.begin(&(source, username.to_owned()), now);
        if attempts.is_none() {
            state.sources.refund(&source, now);
        }
        attempts
    }

    /// The counted attempt was not a wrong password.
    fn refund_password(&self, source: IpAddr, username: &str, now: Instant) {
        if self.counts(source) {
            let mut state = self.state();
            state.sources.refund(&source, now);
            state.accounts.refund(&(source, username.to_owned()), now);
        }
    }

    fn begin_passcode(&self, username: &str, now: Instant) -> Option<u32> {
        self.state().passcodes.begin(&username.to_owned(), now)
    }

    fn refund_passcode(&self, username: &str, now: Instant) {
        self.state().passcodes.refund(&username.to_owned(), now);
    }

    /// The player signed in completely.
    fn signed_in(&self, source: IpAddr, username: &str) {
        let mut state = self.state();
        state.accounts.clear(&(source, username.to_owned()));
        state.passcodes.clear(&username.to_owned());
    }

    fn invalid(&self, current_attempts: u32) -> LoginResult {
        LoginResult::InvalidCredentials {
            max_attempts: self.max_attempts,
            current_attempts,
        }
    }
}

struct PasscodeCheck {
    valid: bool,
    /// Hash that should replace a passcode stored as plain text.
    upgrade: Option<String>,
}

/// Slow by design. Never call this on an async worker.
fn check_passcode(stored: &str, given: &str) -> PasscodeCheck {
    // Passcodes are at most eight bytes long, so this cannot be a plain one.
    if stored.len() == 60 && stored.starts_with("$2") {
        return PasscodeCheck {
            valid: verify(given, stored).unwrap_or(false),
            upgrade: None,
        };
    }
    let valid = same_text(stored, given);
    PasscodeCheck {
        valid,
        upgrade: valid.then(|| hash(given, DEFAULT_COST).ok()).flatten(),
    }
}

/// Compares without stopping at the first difference.
fn same_text(stored: &str, given: &str) -> bool {
    let (stored, given) = (stored.as_bytes(), given.as_bytes());
    let mut difference = stored.len() ^ given.len();
    for (index, byte) in given.iter().enumerate() {
        difference |= usize::from(byte ^ stored.get(index).copied().unwrap_or(0));
    }
    difference == 0
}

async fn check_password(password: &str, hash: &str) -> bool {
    let (password, hash) = (password.to_owned(), hash.to_owned());
    tokio::task::spawn_blocking(move || verify(&password, &hash).unwrap_or(false))
        .await
        .unwrap_or(false)
}

pub(crate) struct LoginProvider {
    pool: PgPool,
    limits: LoginLimits,
}

impl LoginProvider {
    pub(crate) fn new(pool: PgPool, limits: LoginLimits) -> Self {
        LoginProvider { pool, limits }
    }

    async fn find_user(&self, username: &str) -> Result<Option<LoginDbResult>, sqlx::Error> {
        sqlx::query_as!(
            LoginDbResult,
            "SELECT id, password, passcode FROM users WHERE username = $1",
            username
        )
        .fetch_optional(&self.pool)
        .await
    }

    pub(crate) async fn still_valid(&self, username: &str, authenticated: &LoginDbResult) -> bool {
        matches!(self.find_user(username).await, Ok(Some(current)) if current == *authenticated)
    }

    pub async fn try_login(&self, source: IpAddr, username: &str, password: &str) -> LoginResult {
        if username.len() > MAX_USERNAME_BYTES {
            return self.limits.invalid(1);
        }
        let Some(attempts) = self.limits.begin_password(source, username, Instant::now()) else {
            warn!(%source, "Refused a login after too many wrong attempts");
            return self.limits.invalid(self.limits.max_attempts);
        };

        let user = match self.find_user(username).await {
            Ok(Some(user)) => user,
            Ok(None) => return self.limits.invalid(attempts),
            Err(error) => {
                error!(%error, "Could not load an account for login");
                self.limits.refund_password(source, username, Instant::now());
                return LoginResult::Unavailable;
            },
        };
        if !check_password(password, &user.password).await {
            return self.limits.invalid(attempts);
        }

        self.limits.refund_password(source, username, Instant::now());
        if user.passcode.is_some() {
            LoginResult::MissingPasscode
        } else {
            self.limits.signed_in(source, username);
            LoginResult::Success(user)
        }
    }

    pub async fn try_login_passcode(
        &self,
        source: IpAddr,
        username: &str,
        password: &str,
        passcode: &str,
    ) -> LoginResult {
        let Some(attempts) = self.limits.begin_passcode(username, Instant::now()) else {
            warn!(%source, "Refused a passcode after too many wrong attempts");
            return LoginResult::Blocked;
        };

        let user = match self.find_user(username).await {
            Ok(user) => user,
            Err(error) => {
                error!(%error, "Could not load an account for its passcode");
                self.limits.refund_passcode(username, Instant::now());
                return LoginResult::Unavailable;
            },
        };
        let Some((mut user, stored)) = user.and_then(|user| user.passcode.clone().map(|stored| (user, stored))) else {
            return self.limits.invalid(1);
        };
        if !check_password(password, &user.password).await {
            return self.limits.invalid(1);
        }
        let (old, given) = (stored.clone(), passcode.to_owned());
        let Ok(check) = tokio::task::spawn_blocking(move || check_passcode(&stored, &given)).await else {
            return self.limits.invalid(1);
        };
        if !check.valid {
            return self.limits.invalid(attempts);
        }

        if let Some(hashed) = check.upgrade {
            // Keep only the upgraded hash while waiting and reject concurrent edits.
            let update = sqlx::query("UPDATE users SET passcode = $1 WHERE id = $2 AND passcode = $3")
                .bind(&hashed)
                .bind(user.id)
                .bind(old)
                .execute(&self.pool)
                .await;
            if !matches!(update, Ok(ref result) if result.rows_affected() == 1) {
                self.limits.refund_passcode(username, Instant::now());
                return LoginResult::Unavailable;
            }
            user.passcode = Some(hashed);
        }
        self.limits.signed_in(source, username);
        LoginResult::Success(user)
    }

    pub async fn register(&self, username: &str, password: &str, passcode: Option<&str>) -> RegistrationResult {
        let exists = match sqlx::query!("SELECT ID FROM users WHERE username = $1", username)
            .fetch_optional(&self.pool)
            .await
        {
            Ok(exists) => exists,
            Err(error) => {
                error!(%error, "Could not query existing usernames");
                return RegistrationResult::DatabaseError;
            },
        };

        if exists.is_some() {
            return RegistrationResult::UsernameTaken;
        }

        let password_hash = hash(password, DEFAULT_COST).expect("Should be able to hash password");
        let res = match passcode {
            Some(code) => sqlx::query!(
                "INSERT INTO users(username, password, passcode) values($1, $2, $3)",
                username,
                password_hash,
                hash(code, DEFAULT_COST).expect("Should be able to hash passcode")
            )
            .execute(&self.pool)
            .await
            .is_ok(),
            None => sqlx::query!(
                "INSERT INTO users(username, password) values($1, $2)",
                username,
                password_hash
            )
            .execute(&self.pool)
            .await
            .is_ok(),
        };

        if res {
            RegistrationResult::Success
        } else {
            RegistrationResult::DatabaseError
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::postgres::PgPoolOptions;

    const ATTACKER: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(203, 0, 113, 5));
    const OWNER: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(198, 51, 100, 7));
    const LOOPBACK: IpAddr = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);

    #[test]
    fn guessing_blocks_the_guesser_but_not_the_owner() {
        let limits = LoginLimits::default();
        let now = Instant::now();
        for attempt in 1..=6 {
            assert_eq!(limits.begin_password(ATTACKER, "victim", now), Some(attempt));
        }
        assert_eq!(limits.begin_password(ATTACKER, "victim", now), None);
        assert_eq!(limits.begin_password(OWNER, "victim", now), Some(1));
    }

    #[test]
    fn one_address_cannot_try_many_accounts() {
        let limits = LoginLimits::default();
        let now = Instant::now();
        for account in 0..12 {
            assert_eq!(limits.begin_password(ATTACKER, &format!("user{account}"), now), Some(1));
        }
        assert_eq!(limits.begin_password(ATTACKER, "another", now), None);
        assert_eq!(limits.begin_password(OWNER, "another", now), Some(1));
        let later = now + Duration::from_secs(600);
        assert_eq!(limits.begin_password(ATTACKER, "another", later), Some(1));
    }

    #[test]
    fn correct_logins_and_the_local_relay_are_not_limited() {
        let limits = LoginLimits::default();
        let now = Instant::now();
        for _ in 0..100 {
            assert_eq!(limits.begin_password(OWNER, "player", now), Some(1));
            limits.refund_password(OWNER, "player", now);
            assert_eq!(limits.begin_password(LOOPBACK, "player", now), Some(1));
        }
    }

    #[test]
    fn knowing_the_password_does_not_reset_passcode_guesses() {
        let limits = LoginLimits::default();
        let now = Instant::now();
        for _ in 0..6 {
            limits.begin_password(ATTACKER, "victim", now);
            limits.refund_password(ATTACKER, "victim", now);
            assert!(limits.begin_passcode("victim", now).is_some());
        }
        assert!(limits.begin_passcode("victim", now).is_none());
        limits.signed_in(OWNER, "victim");
        assert!(limits.begin_passcode("victim", now).is_some());
    }

    #[test]
    fn plain_passcodes_work_once_and_are_then_hashed() {
        assert!(!check_passcode("123456", "123457").valid);
        assert!(!check_passcode("123456", "12345").valid);
        assert!(!check_passcode("123456", "1234567").valid);
        let first = check_passcode("123456", "123456");
        assert!(first.valid);
        let stored = first.upgrade.expect("a plain passcode should be upgraded");
        assert!(!stored.contains("123456"));
        let second = check_passcode(&stored, "123456");
        assert!(second.valid && second.upgrade.is_none());
        assert!(!check_passcode(&stored, "654321").valid);
        // The stored hash itself is not a passcode.
        assert!(!check_passcode(&stored, &stored).valid);
    }

    #[tokio::test]
    async fn a_database_error_is_an_answer_and_not_a_wrong_password() {
        let pool = PgPoolOptions::new()
            .acquire_timeout(Duration::from_millis(200))
            .connect_lazy("postgres://nobody@127.0.0.1:1/none")
            .unwrap();
        let provider = LoginProvider::new(pool, LoginLimits::default());
        for _ in 0..8 {
            assert_eq!(provider.try_login(OWNER, "player", "x").await, LoginResult::Unavailable);
            assert_eq!(
                provider.try_login_passcode(OWNER, "player", "x", "1234").await,
                LoginResult::Unavailable
            );
        }
        let long = "a".repeat(MAX_USERNAME_BYTES + 1);
        assert!(matches!(
            provider.try_login(OWNER, &long, "x").await,
            LoginResult::InvalidCredentials { .. }
        ));
    }

    #[tokio::test]
    #[ignore = "isolated temporary users table on local PostgreSQL"]
    async fn plain_passcode_is_replaced_after_a_successful_login() -> Result<(), sqlx::Error> {
        let pool = PgPoolOptions::new()
            .max_connections(1)
            .after_connect(|conn, _| {
                Box::pin(async move {
                    sqlx::query("SET search_path TO pg_temp").execute(conn).await?;
                    Ok(())
                })
            })
            .connect(&std::env::var("DATABASE_URL").unwrap())
            .await?;
        sqlx::raw_sql("CREATE TEMP TABLE users(id serial, username varchar, password varchar, passcode varchar)")
            .execute(&pool)
            .await?;
        sqlx::query("INSERT INTO users(username, password, passcode) VALUES ('player', $1, '123456')")
            .bind(hash("test-only", 4).unwrap())
            .execute(&pool)
            .await?;
        let provider = LoginProvider::new(pool.clone(), LoginLimits::default());
        assert_eq!(
            provider.try_login(OWNER, "player", "test-only").await,
            LoginResult::MissingPasscode
        );
        assert!(matches!(
            provider
                .try_login_passcode(OWNER, "player", "test-only", "000000")
                .await,
            LoginResult::InvalidCredentials { .. }
        ));
        for _ in 0..2 {
            let LoginResult::Success(account) = provider
                .try_login_passcode(OWNER, "player", "test-only", "123456")
                .await
            else {
                panic!("correct secondary code should be accepted");
            };
            assert_eq!(account.id, 1);
            assert!(provider.still_valid("player", &account).await);
            let stored: String = sqlx::query_scalar("SELECT passcode FROM users")
                .fetch_one(&pool)
                .await?;
            assert!(stored.starts_with("$2"));
        }
        Ok(())
    }
}
