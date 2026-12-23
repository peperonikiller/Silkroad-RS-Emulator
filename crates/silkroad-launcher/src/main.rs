//! Private launcher service. Bind on loopback and terminate remote TLS at the host's proxy.
mod login;

use anyhow::{Context, Result};
use axum::{
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{header, StatusCode as Code},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use silkroad_launcher::*;
use sqlx::{postgres::PgPoolOptions, PgPool};
use std::{
    env,
    io::SeekFrom,
    path::{Path as FsPath, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime},
};
use tokio::{
    fs::File,
    io::{AsyncReadExt, AsyncSeekExt},
    sync::Semaphore,
};
use tokio_util::io::ReaderStream;

struct Source {
    file: PathBuf,
    modified: SystemTime,
    pack: Pack,
    parts: Vec<Part>,
    wire: Bytes,
}
impl Source {
    fn load(dir: &FsPath, name: &str) -> Result<Self> {
        let file = dir.join(format!("{name}.pk2"));
        anyhow::ensure!(file.symlink_metadata()?.is_file(), "Expected a regular PK2 file");
        let modified = file.metadata()?.modified()?;
        let (pack, parts) = index(&file, name)?;
        anyhow::ensure!(modified == file.metadata()?.modified()?, "Pack changed while indexing");
        let wire = Bytes::from(encode(&parts));
        println!("{} ready, {} bytes in {} sections", name, pack.size, parts.len());
        Ok(Self {
            file,
            modified,
            pack,
            parts,
            wire,
        })
    }
    fn current(&self) -> bool {
        self.file
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() == self.pack.size && m.modified().ok() == Some(self.modified))
    }
}
struct Service {
    root: PathBuf,
    files: tokio::sync::Mutex<Vec<Arc<Source>>>,
    db: Option<PgPool>,
    registrations: Mutex<(Instant, u32)>,
    login: login::Relay,
    hashing: Arc<Semaphore>,
    reads: Semaphore,
}
type Shared = Arc<Service>;
impl Service {
    async fn find(&self, name: &str, sha: &str) -> Result<Arc<Source>, Code> {
        let files = self.files.lock().await;
        let f = files
            .iter()
            .find(|f| f.pack.name == name && f.pack.sha256 == sha)
            .ok_or(Code::NOT_FOUND)?;
        if !f.current() {
            return Err(Code::CONFLICT);
        }
        Ok(f.clone())
    }
}

async fn manifest(State(s): State<Shared>) -> Result<Json<Vec<Pack>>, Code> {
    // Publishing by atomic replacement makes the new generation visible on
    // the next check. Previously issued URLs fail if their generation changed.
    let mut files = s.files.lock().await;
    for (i, name) in NAMES.into_iter().enumerate() {
        if files.get(i).is_some_and(|f| f.current()) {
            continue;
        }
        let dir = s.root.clone();
        let next = tokio::task::spawn_blocking(move || Source::load(&dir, name))
            .await
            .map_err(|_| Code::SERVICE_UNAVAILABLE)?
            .map_err(|e| {
                eprintln!("Cannot publish {name}: {e}");
                Code::SERVICE_UNAVAILABLE
            })?;
        if files.len() == i {
            files.push(Arc::new(next))
        } else {
            files[i] = Arc::new(next)
        }
    }
    Ok(Json(files.iter().map(|f| f.pack.clone()).collect()))
}
// A held request lets the server signal publication while the launcher
// is idle. Never stream a new archive into an active game session.
async fn watch(State(s): State<Shared>, Path(current): Path<String>) -> Result<Code, Code> {
    if current.len() != 64 || !current.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Code::BAD_REQUEST);
    }
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let Json(packs) = manifest(State(s.clone())).await?;
        if generation(&packs) != current {
            return Ok(Code::OK);
        }
        if Instant::now() >= deadline {
            return Ok(Code::NO_CONTENT);
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

async fn parts(State(s): State<Shared>, Path((name, sha)): Path<(String, String)>) -> Result<Bytes, Code> {
    Ok(s.find(&name, &sha).await?.wire.clone())
}
#[derive(serde::Deserialize)]
struct Start {
    start: u64,
}
async fn download(
    State(s): State<Shared>,
    Path((name, sha)): Path<(String, String)>,
    Query(q): Query<Start>,
) -> Result<Response, Code> {
    let f = s.find(&name, &sha).await?;
    if q.start >= f.pack.size {
        return Err(Code::RANGE_NOT_SATISFIABLE);
    }
    let mut file = File::open(&f.file).await.map_err(|_| Code::SERVICE_UNAVAILABLE)?;
    file.seek(SeekFrom::Start(q.start))
        .await
        .map_err(|_| Code::SERVICE_UNAVAILABLE)?;
    let len = f.pack.size - q.start;
    Ok((
        [(header::CONTENT_LENGTH, len.to_string())],
        Body::from_stream(ReaderStream::with_capacity(file.take(len), 256 * 1024)),
    )
        .into_response())
}
async fn batch(
    State(s): State<Shared>,
    Path((name, sha)): Path<(String, String)>,
    Json(ids): Json<Vec<usize>>,
) -> Result<Vec<u8>, Code> {
    let _read = s.reads.try_acquire().map_err(|_| Code::TOO_MANY_REQUESTS)?;
    let f = s.find(&name, &sha).await?;
    if ids.is_empty() || ids.len() > MAX_PARTS || ids.windows(2).any(|v| v[0] >= v[1]) {
        return Err(Code::BAD_REQUEST);
    }
    let mut size = 0;
    for id in &ids {
        size += f.parts.get(*id).ok_or(Code::BAD_REQUEST)?.len as u64;
        if size > MAX_BATCH {
            return Err(Code::PAYLOAD_TOO_LARGE);
        }
    }
    tokio::task::spawn_blocking(move || {
        use std::io::{Read, Seek};
        let mut file = std::fs::File::open(&f.file)?;
        let mut bytes = vec![0; size as usize];
        let mut used = 0;
        for id in ids {
            let p = f.parts[id];
            file.seek(SeekFrom::Start(p.start))?;
            let end = used + p.len as usize;
            file.read_exact(&mut bytes[used..end])?;
            used = end;
        }
        Ok::<_, std::io::Error>(bytes)
    })
    .await
    .map_err(|_| Code::SERVICE_UNAVAILABLE)?
    .map_err(|_| Code::SERVICE_UNAVAILABLE)
}

async fn register(State(s): State<Shared>, Json(r): Json<Registration>) -> Code {
    let Some(db) = &s.db else {
        return Code::SERVICE_UNAVAILABLE;
    };
    if r.validate().is_err() {
        return Code::UNPROCESSABLE_ENTITY;
    }
    let Ok(slot) = s.hashing.clone().try_acquire_owned() else {
        return Code::TOO_MANY_REQUESTS;
    };
    {
        let Ok(mut rate) = s.registrations.lock() else {
            return Code::SERVICE_UNAVAILABLE;
        };
        if rate.0.elapsed() >= Duration::from_secs(60) {
            *rate = (Instant::now(), 0)
        }
        if rate.1 >= 30 {
            return Code::TOO_MANY_REQUESTS;
        }
        rate.1 += 1;
    }
    let Registration {
        username,
        password,
        email,
    } = r;
    let Ok(Ok(hash)) = tokio::task::spawn_blocking(move || {
        let _permit = slot;
        bcrypt::hash(password, bcrypt::DEFAULT_COST)
    })
    .await
    else {
        return Code::INTERNAL_SERVER_ERROR;
    };
    match sqlx::query("INSERT INTO users (username,password,email) VALUES ($1,$2,$3) ON CONFLICT (username) DO NOTHING")
        .bind(username)
        .bind(hash)
        .bind(email)
        .execute(db)
        .await
    {
        Ok(q) if q.rows_affected() == 1 => Code::CREATED,
        Ok(_) => Code::CONFLICT,
        Err(_) => Code::SERVICE_UNAVAILABLE,
    }
}

fn app(root: PathBuf, db: Option<PgPool>, gateway_port: u16) -> Router {
    Router::new()
        .route("/v1/manifest", get(manifest))
        .route("/v1/watch/{generation}", get(watch))
        .route("/v1/index/{name}/{sha}", get(parts))
        .route("/v1/pack/{name}/{sha}", get(download))
        .route("/v1/parts/{name}/{sha}", post(batch))
        .route("/v1/register", post(register).layer(DefaultBodyLimit::max(1024)))
        .route("/v1/login", post(login::sign_in).layer(DefaultBodyLimit::max(1024)))
        .layer(DefaultBodyLimit::max(16384))
        .with_state(Arc::new(Service {
            root,
            files: Default::default(),
            db,
            registrations: Mutex::new((Instant::now(), 0)),
            login: login::Relay::new(gateway_port),
            hashing: Arc::new(Semaphore::new(2)),
            reads: Semaphore::new(6),
        }))
}

#[tokio::main]
async fn main() -> Result<()> {
    let _ = dotenvy::from_filename(".env");
    let root = PathBuf::from(env::var_os("SILKROAD_LAUNCHER_PACKS").unwrap_or_else(|| "launcher-packs".into()))
        .canonicalize()
        .context("Set SILKROAD_LAUNCHER_PACKS to your published PK2 directory")?;
    let port = env::var("SILKROAD_LAUNCHER_PORT")
        .unwrap_or_else(|_| "15781".into())
        .parse::<u16>()?;
    let db = PgPoolOptions::new()
        .max_connections(4)
        .connect(&env::var("DATABASE_URL")?)
        .await
        .context("Cannot connect to the launcher database")?;
    sqlx::query("SELECT email FROM users LIMIT 0")
        .execute(&db)
        .await
        .context("Apply the launcher email migration first")?;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    println!("Launcher service on {}", listener.local_addr()?);
    let gateway_port = env::var("SILKROAD_LAUNCHER_GATEWAY_PORT")
        .unwrap_or_else(|_| "15779".into())
        .parse::<u16>()?;
    axum::serve(listener, app(root, Some(db), gateway_port)).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    #[ignore = "Requires a local development PostgreSQL database"]
    async fn registration_http() -> Result<()> {
        let _ = dotenvy::dotenv();
        // No connection in this pool can resolve public.users, including
        // after a reconnect. The temporary table dies with the connection.
        let pool=PgPoolOptions::new().max_connections(1).after_connect(|c,_|Box::pin(async move{
            sqlx::query("SET search_path TO pg_temp").execute(&mut *c).await?;
            sqlx::query("CREATE TEMP TABLE users (username text UNIQUE NOT NULL,password text NOT NULL,email varchar(254))").execute(&mut *c).await?;
            Ok(())
        })).connect(&env::var("DATABASE_URL")?).await?;
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
        let url = format!("http://{}/v1/register", listener.local_addr()?);
        let service = app(PathBuf::new(), Some(pool.clone()), 0);
        let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
        let http = reqwest::Client::builder().no_proxy().build()?;
        let mut r = Registration {
            username: "TemporaryUser".into(),
            email: "invalid".into(),
            password: "temporary-only".into(),
        };
        assert_eq!(
            http.post(&url).json(&r).send().await?.status(),
            Code::UNPROCESSABLE_ENTITY
        );
        r.email = "player+one@example.org".into();
        assert_eq!(http.post(&url).json(&r).send().await?.status(), Code::CREATED);
        r.email = "duplicate@example.org".into();
        assert_eq!(http.post(&url).json(&r).send().await?.status(), Code::CONFLICT);
        let rows: Vec<(String, String, String)> = sqlx::query_as("SELECT username,password,email FROM users")
            .fetch_all(&pool)
            .await?;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0, r.username);
        assert!(bcrypt::verify(r.password, &rows[0].1)?);
        assert_eq!(rows[0].2, "player+one@example.org");
        server.abort();
        Ok(())
    }
}

#[cfg(test)]
mod publication {
    use super::*;
    use std::io::Write;

    fn publish(path: &FsPath, expanded: bool) -> Result<()> {
        let temp = path.with_extension("new");
        {
            let mut pk = pk2_sync::sync::Pk2::create_new(&temp, "159092")?;
            pk.create_file_truncate("/same.txt")?.write_all(b"unchanged")?;
            pk.create_file_truncate("/changed.txt")?
                .write_all(if expanded { b"after" } else { b"before" })?;
            if expanded {
                pk.create_file_truncate("/added.txt")?.write_all(b"added")?;
            }
        }
        std::fs::rename(temp, path)?;
        Ok(())
    }

    #[tokio::test]
    async fn published_generation_signals_new_and_changed_files() -> Result<()> {
        let dir = tempfile::tempdir()?;
        for n in NAMES {
            publish(&dir.path().join(format!("{n}.pk2")), false)?;
        }
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
        let base = format!("http://{}/v1", listener.local_addr()?);
        let service = app(dir.path().into(), None, 0);
        let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
        let http = reqwest::Client::builder().no_proxy().build()?;
        let initial: Vec<Pack> = http.get(format!("{base}/manifest")).send().await?.json().await?;
        let old = &initial[0].sha256;
        let watch = http
            .get(format!("{base}/watch/{}", generation(&initial)))
            .timeout(Duration::from_secs(12));
        let signal = tokio::spawn(async move { watch.send().await });
        tokio::time::sleep(Duration::from_millis(200)).await;
        publish(&dir.path().join("Media.pk2"), true)?;
        assert_eq!(signal.await??.status(), Code::OK);
        assert!(!http
            .get(format!("{base}/pack/Media/{old}?start=0"))
            .send()
            .await?
            .status()
            .is_success());
        let next: Vec<Pack> = http.get(format!("{base}/manifest")).send().await?.json().await?;
        assert_ne!(initial[0], next[0]);
        assert_eq!(&initial[1..], &next[1..]);
        let hash = &next[0].sha256;
        let data = http
            .get(format!("{base}/index/Media/{hash}"))
            .send()
            .await?
            .bytes()
            .await?;
        let parts = decode(&data, next[0].size)?;
        let ids: Vec<_> = parts
            .iter()
            .enumerate()
            .filter_map(|(id, p)| (p.len == 5).then_some(id))
            .collect();
        let url = format!("{base}/parts/Media/{hash}");
        let body = http.post(&url).json(&ids).send().await?.bytes().await?;
        assert_eq!(&body[..], b"afteradded");
        assert_eq!(http.post(&url).json(&[1, 1]).send().await?.status(), Code::BAD_REQUEST);
        assert_eq!(http.post(&url).json(&[99999]).send().await?.status(), Code::BAD_REQUEST);
        server.abort();
        Ok(())
    }
}
