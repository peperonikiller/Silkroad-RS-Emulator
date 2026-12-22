//! Bootstrap an empty local database before building the SQLx-checked services.
use sqlx::{migrate::Migrator, postgres::PgPoolOptions};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Only the local clone's generated URL is eligible. Ignore inherited DATABASE_URL.
    let url = dotenvy::from_path_iter(".env")?
        .collect::<Result<std::collections::HashMap<_, _>, _>>()?
        .remove("DATABASE_URL")
        .ok_or("Run python tools/setup_local.py at the repository root first")?;
    let local = url
        .strip_prefix("postgresql://skrillax:")
        .and_then(|s| s.split_once("@127.0.0.1:"))
        .filter(|(password, _)| !password.is_empty() && password.bytes().all(|b| b.is_ascii_hexdigit()))
        .and_then(|(_, s)| s.strip_suffix("/skrillax"))
        .and_then(|p| p.parse::<u16>().ok());
    if local.is_none() {
        return Err("This helper expects the generated loopback development database".into());
    }
    let migrator = Migrator::new(std::path::Path::new("migrations")).await?;
    let pool = PgPoolOptions::new().max_connections(1).connect(&url).await?;
    migrator.run(&pool).await?;
    println!("Local database migrations are current.");
    Ok(())
}
