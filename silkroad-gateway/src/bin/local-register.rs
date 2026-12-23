#![allow(dead_code)]
#[path = "../config.rs"]
mod config;
#[path = "../login.rs"]
mod login;
use login::{LoginLimits, LoginProvider, RegistrationResult};
use std::io::{self, BufRead};

#[tokio::main]
async fn main() -> color_eyre::Result<()> {
    let mut lines = io::stdin().lock().lines();
    let name = lines.next().transpose()?.unwrap_or_default();
    let secret = lines.next().transpose()?.unwrap_or_default();
    if !(3..=16).contains(&name.len())
        || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        || !(8..=32).contains(&secret.len())
        || !secret.bytes().all(|b| b.is_ascii_graphic())
    {
        std::process::exit(2);
    }
    let pool = config::get_config()?.database.create_pool().await?;
    match LoginProvider::new(pool, LoginLimits::default()).register(&name, &secret, None).await {
        RegistrationResult::Success => Ok(()),
        RegistrationResult::UsernameTaken => std::process::exit(3),
        RegistrationResult::DatabaseError => std::process::exit(4),
    }
}
