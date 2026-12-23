//! HTTPS terminates at the host's reverse proxy. Only the local gateway verifies
//! credentials and issues the existing single-use game reservation.
use super::{header, Code, Duration, Instant, Json, Mutex, Semaphore, Shared, State};
use anyhow::{ensure, Result};
use axum::extract::rejection::JsonRejection;
use silkroad_gateway_protocol::{
    IdentityInformation, LoginRequest, LoginResponse, LoginResult, PasscodeRequiredResponse, SecurityError,
};
use silkroad_launcher::{Reservation, SignIn};
use skrillax_stream::{
    handshake::{HandshakePacketRegistryExt, PassiveSecuritySetup},
    registry::PacketRegistry,
    stream::SilkroadTcpExt,
};
use tokio::{net::TcpStream, time::timeout};

pub(super) struct Relay {
    port: u16,
    slots: Semaphore,
    attempts: Mutex<(Instant, u32)>,
}

impl Relay {
    pub(super) fn new(port: u16) -> Self {
        Self {
            port,
            slots: Semaphore::new(4),
            attempts: Mutex::new((Instant::now(), 0)),
        }
    }

    async fn reserve(&self, request: SignIn) -> Result<Reservation, Code> {
        // Accept existing accounts with shorter passwords than new registrations.
        if request.username.is_empty()
            || request.username.len() > 64
            || request.username.chars().any(char::is_control)
            || request.password.is_empty()
            || request.password.len() > 72
            || request.shard_id == 0
        {
            return Err(Code::BAD_REQUEST);
        }
        let _slot = self.slots.try_acquire().map_err(|_| Code::TOO_MANY_REQUESTS)?;
        {
            let mut attempts = self.attempts.lock().map_err(|_| Code::SERVICE_UNAVAILABLE)?;
            if attempts.0.elapsed() >= Duration::from_secs(60) {
                *attempts = (Instant::now(), 0);
            }
            if attempts.1 >= 60 {
                return Err(Code::TOO_MANY_REQUESTS);
            }
            attempts.1 += 1;
        }
        let reply = timeout(Duration::from_secs(10), gateway(self.port, request))
            .await
            .map_err(|_| Code::GATEWAY_TIMEOUT)?
            .map_err(|_| Code::BAD_GATEWAY)?;
        match reply {
            LoginResult::Success { session_id, .. } => Ok(Reservation { session_id }),
            LoginResult::LoginError {
                error: SecurityError::AlreadyConnected,
            } => Err(Code::CONFLICT),
            LoginResult::LoginError {
                error: SecurityError::ServerFull | SecurityError::Inspection,
            } => Err(Code::SERVICE_UNAVAILABLE),
            _ => Err(Code::UNAUTHORIZED),
        }
    }
}

pub(super) async fn sign_in(
    State(s): State<Shared>,
    body: Result<Json<SignIn>, JsonRejection>,
) -> Result<([(header::HeaderName, &'static str); 1], Json<Reservation>), Code> {
    // Do not echo JSON extraction errors. They can contain fields from the body.
    let Json(request) = body.map_err(|err| err.status())?;
    let session = s.login.reserve(request).await?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(session)))
}

async fn gateway(port: u16, request: SignIn) -> Result<LoginResult> {
    let registry = PacketRegistry::builder()
        .register_passive_handshake()
        .register::<IdentityInformation>()
        .register_outgoing::<LoginRequest>()
        .register_incoming::<LoginResponse>()
        .register_incoming::<PasscodeRequiredResponse>()
        .build()?;
    // Never accept a gateway host, port or redirect from the caller.
    let socket = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port)).await?;
    let (mut reader, mut writer) = socket.into_silkroad_stream(registry);
    PassiveSecuritySetup::handle(&mut reader, &mut writer).await?;
    ensure!(writer.encryption().is_some(), "Gateway encryption required");
    writer
        .write_packet(IdentityInformation::new("SR_Client".into(), 0))
        .await?;
    let identity = reader.next_packet().await?;
    ensure!(
        identity
            .as_packet::<IdentityInformation>()
            .is_some_and(|i| i.module_name == "GatewayServer"),
        "Unexpected local service"
    );
    writer
        .write_packet(LoginRequest::new(request.username, request.password, request.shard_id))
        .await?;
    let reply = reader.next_packet().await?;
    if reply.as_packet::<PasscodeRequiredResponse>().is_some() {
        // A second factor is never a successful login.
        return Ok(LoginResult::Unknown);
    }
    Ok(reply
        .into_packet::<LoginResponse>()
        .map_err(|_| anyhow::anyhow!("Unexpected gateway response"))?
        .result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use skrillax_security::SecurityFeature;
    use skrillax_stream::handshake::ActiveSecuritySetup;
    use tokio::net::TcpListener;

    fn sample() -> SignIn {
        SignIn {
            username: "test_user".into(),
            password: "transport-canary".into(),
            shard_id: 7,
        }
    }

    #[tokio::test]
    async fn https_backend_uses_local_gateway_and_returns_only_reservation() -> Result<()> {
        let gateway = TcpListener::bind("127.0.0.1:0").await?;
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let url = format!("http://{}/v1/login", listener.local_addr()?);
        let app = crate::app(Default::default(), None, gateway.local_addr()?.port());
        let http = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let peer = tokio::spawn(async move {
            for attempt in 0..4 {
                let registry = PacketRegistry::builder()
                    .register_active_handshake()
                    .register::<IdentityInformation>()
                    .register_incoming::<LoginRequest>()
                    .register_outgoing::<LoginResponse>()
                    .register_outgoing::<PasscodeRequiredResponse>()
                    .build()?;
                let (socket, _) = gateway.accept().await?;
                let (mut r, mut w) = socket.into_silkroad_stream(registry);
                if attempt == 3 {
                    ActiveSecuritySetup::handle_with_features(&mut r, &mut w, SecurityFeature::CHECKS).await?;
                    assert!(r.next_packet().await.is_err(), "unencrypted gateway received a packet");
                    break;
                }
                ActiveSecuritySetup::handle(&mut r, &mut w).await?;
                assert!(r.next_packet().await?.as_packet::<IdentityInformation>().is_some());
                w.write_packet(IdentityInformation::new("GatewayServer".into(), 0))
                    .await?;
                let packet = r.next_packet().await?;
                let request = packet.as_packet::<LoginRequest>().unwrap();
                assert_eq!(request.shard_id, sample().shard_id);
                assert_eq!(request.username, sample().username);
                assert!(request.password == sample().password);
                match attempt {
                    0 => {
                        w.write_packet(LoginResponse::new(LoginResult::success(345, "ignored".into(), 99)))
                            .await?
                    },
                    1 => {
                        w.write_packet(LoginResponse::error(SecurityError::invalidcredentials(5, 1)))
                            .await?
                    },
                    _ => w.write_packet(PasscodeRequiredResponse::passcode_required()).await?,
                }
            }
            Ok::<_, anyhow::Error>(())
        });
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()?;
        let bad = client
            .post(&url)
            .header(header::CONTENT_TYPE, "application/json")
            .body(r#"{"username":"x","password":"transport-canary","shard_id":"transport-canary"}"#)
            .send()
            .await?;
        assert!(bad.status().is_client_error());
        assert!(!bad.text().await?.contains("transport-canary"));
        let ok = client.post(&url).json(&sample()).send().await?;
        assert_eq!(ok.status(), Code::OK);
        assert_eq!(ok.headers()[header::CACHE_CONTROL], "no-store");
        assert_eq!(ok.text().await?, r#"{"session_id":345}"#);
        for code in [Code::UNAUTHORIZED, Code::UNAUTHORIZED, Code::BAD_GATEWAY] {
            let res = client.post(&url).json(&sample()).send().await?;
            assert_eq!(res.status(), code);
            assert!(res.bytes().await?.is_empty());
        }
        timeout(Duration::from_secs(5), peer).await???;
        http.abort();
        Ok(())
    }

    #[tokio::test]
    async fn invalid_or_excessive_requests_never_reach_gateway() {
        let relay = Relay::new(0);
        let mut invalid = sample();
        invalid.password.clear();
        assert_eq!(relay.reserve(invalid).await.err(), Some(Code::BAD_REQUEST));
        let held = relay.slots.acquire_many(4).await.unwrap();
        assert_eq!(relay.reserve(sample()).await.err(), Some(Code::TOO_MANY_REQUESTS));
        drop(held);
        relay.attempts.lock().unwrap().1 = 60;
        assert_eq!(relay.reserve(sample()).await.err(), Some(Code::TOO_MANY_REQUESTS));
    }
}
