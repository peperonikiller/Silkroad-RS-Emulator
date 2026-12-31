use super::*;
use crate::agentserver::{AgentServer, ServerRegion};
use crate::client::Client;
use silkroad_gateway_protocol::*;
use skrillax_server::{Connection, DetachedPeer};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::Mutex;
use tokio::time::{sleep, timeout};

async fn receive<T: 'static>(peer: &DetachedPeer, check: impl Fn(&T) -> bool) {
    timeout(Duration::from_secs(6), async {
        loop {
            if let Some(packet) = peer.sent() {
                assert!(
                    packet.as_packet::<T>().is_some_and(&check),
                    "expected {}",
                    std::any::type_name::<T>()
                );
                break;
            }
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
#[ignore = "requires a local test DATABASE_URL, uses only temporary tables"]
async fn a_full_agent_queues_then_admits_the_next_connected_player() -> Result<()> {
    let db = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("DATABASE_URL")?)
        .await?;
    sqlx::raw_sql(
        "SET search_path TO pg_temp;
        CREATE TEMP TABLE users(id serial, username varchar, password varchar, passcode varchar);
        CREATE TEMP TABLE news(id int, title text, body text, date timestamp, visible bool);",
    )
    .execute(&db)
    .await?;
    let pw = bcrypt::hash("fixture", 4)?;
    sqlx::query("INSERT INTO users(username,password) VALUES ('first',$1),('second',$1),('third',$1),('changed',$1),('secured',$1)")
        .bind(pw)
        .execute(&db)
        .await?;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let manager = AgentServerManager::isolated(AgentServer::new(
        1,
        "test".into(),
        "127.0.0.1:15780".parse()?,
        listener.local_addr()?.to_string(),
        ServerRegion::US,
        "fixture".into(),
    ));
    let news = Arc::new(Mutex::new(
        NewsCacheAsync::new(db.clone(), Duration::from_secs(60)).await,
    ));
    let provider = Arc::new(LoginProvider::new(db.clone(), LoginLimits::default()));
    let stop = CancellationToken::new();
    let connect = |name: &str| {
        let (connection, peer) = Connection::detached();
        tokio::spawn(Client::handle_client(
            connection,
            stop.clone(),
            news.clone(),
            Arc::new(Patcher::allow_all()),
            provider.clone(),
            manager.clone(),
        ));
        assert!(peer.push(LoginRequest::new(name.into(), "fixture".into(), 1)));
        peer
    };
    // Probe admission at the RPC boundary without occupying real player slots.
    let mock = tokio::spawn(async move {
        for (expected, body) in [
            ("first", r#""Full""#),
            ("first", r#""Full""#),
            ("third", r#"{"Success":{"token":42,"alive":30}}"#),
        ] {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut bytes = [0; 2048];
            let mut size = 0;
            while !bytes[..size].ends_with(b"}") {
                let n = stream.read(&mut bytes[size..]).await.unwrap();
                assert!(n > 0);
                size += n;
            }
            assert!(std::str::from_utf8(&bytes[..size]).unwrap().contains(expected));
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(response.as_bytes()).await.unwrap();
        }
    });
    let queued = |n| {
        move |reply: &LoginResponse| {
            matches!(reply.result,
                LoginResult::LoginError { error: SecurityError::LoginQueue { total_in_queue, .. } }
                if total_in_queue == n
            )
        }
    };
    sqlx::query("UPDATE users SET passcode=$1 WHERE username='secured'")
        .bind(bcrypt::hash("012345", 4)?)
        .execute(&db)
        .await?;
    let secured = connect("secured");
    receive(&secured, |reply: &PasscodeRequiredResponse| {
        reply.result == PasscodeRequiredCode::PasscodeRequired
    })
    .await;
    // The existing decoder fixture represents a different code.
    assert!(secured.push(SecurityCodeInput {
        action: SecurityCodeAction::Enter,
        inner_size: 4,
        data: [113, 42, 1, 64, 127, 104, 60, 94],
    }));
    receive(&secured, |reply: &SecurityCodeResponse| {
        reply.result == 2 && reply.invalid_attempts == 1
    })
    .await;
    drop(secured);
    let first = connect("first");
    receive(&first, queued(1)).await;
    let second = connect("second");
    receive(&second, queued(2)).await;
    let changed = connect("changed");
    receive(&changed, queued(3)).await;
    sqlx::query("UPDATE users SET passcode=$1 WHERE username='changed'")
        .bind(bcrypt::hash("012345", 4)?)
        .execute(&db)
        .await?;
    let third = connect("third");
    receive(&third, queued(4)).await;
    receive(&first, |update: &QueueUpdate| {
        update
            .status
            .as_ref()
            .is_some_and(|s| s.current_position == 1 && s.total_in_queue == 4)
    })
    .await;
    drop(second);
    assert!(first.push(QueueRequest { action: 1 }));
    receive(&first, |ack: &QueueResponse| ack.action == 1 && ack.result == 1).await;
    receive(&changed, |reply: &LoginResponse| {
        matches!(
            reply.result,
            LoginResult::LoginError {
                error: SecurityError::Inspection
            }
        )
    })
    .await;
    receive(&third, |reply: &LoginResponse| {
        matches!(reply.result, LoginResult::Success { session_id: 42, .. })
    })
    .await;
    stop.cancel();
    mock.await?;
    Ok(())
}
