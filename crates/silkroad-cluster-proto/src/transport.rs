use crate::{ClusterFrame, NodeKind, CLUSTER_PROTO_VERSION, MAX_CLUSTER_FRAME_BYTES};
use hmac::{Hmac, Mac};
use sha2::Sha256;
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Error)]
pub enum ClusterTransportError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("serialization error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("frame length {0} exceeds maximum {MAX_CLUSTER_FRAME_BYTES}")]
    FrameTooLarge(usize),
    #[error("unexpected EOF while reading cluster frame")]
    Eof,
    #[error("cluster authentication failed: {0}")]
    AuthFailed(String),
}

pub fn compute_hello_hmac(
    secret: &str,
    proto_version: u16,
    node_kind: NodeKind,
    node_id: &str,
    nonce: u64,
) -> String {
    let mut mac =
        HmacSha256::new_from_slice(secret.as_bytes()).expect("HMAC accepts keys of any length");
    mac.update(&proto_version.to_be_bytes());
    mac.update(format!("{node_kind:?}").as_bytes());
    mac.update(b":");
    mac.update(node_id.as_bytes());
    mac.update(b":");
    mac.update(&nonce.to_be_bytes());
    let bytes = mac.finalize().into_bytes();
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

pub fn verify_hello_hmac(
    secret: &str,
    proto_version: u16,
    node_kind: NodeKind,
    node_id: &str,
    nonce: u64,
    provided_hex: &str,
) -> bool {
    if proto_version != CLUSTER_PROTO_VERSION {
        return false;
    }
    let expected = compute_hello_hmac(secret, proto_version, node_kind, node_id, nonce);
    // Constant-time byte equality check
    if expected.len() != provided_hex.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in expected.bytes().zip(provided_hex.bytes()) {
        diff |= a ^ b;
    }
    diff == 0
}

pub async fn write_frame<W: AsyncWrite + Unpin>(
    writer: &mut W,
    frame: &ClusterFrame,
) -> Result<(), ClusterTransportError> {
    let bytes = serde_json::to_vec(frame)?;
    if bytes.len() > MAX_CLUSTER_FRAME_BYTES {
        return Err(ClusterTransportError::FrameTooLarge(bytes.len()));
    }
    let len = bytes.len() as u32;
    writer.write_all(&len.to_be_bytes()).await?;
    writer.write_all(&bytes).await?;
    writer.flush().await?;
    Ok(())
}

pub async fn read_frame<R: AsyncRead + Unpin>(
    reader: &mut R,
) -> Result<ClusterFrame, ClusterTransportError> {
    let mut len_buf = [0u8; 4];
    match reader.read_exact(&mut len_buf).await {
        Ok(_) => {},
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
            return Err(ClusterTransportError::Eof);
        },
        Err(e) => return Err(ClusterTransportError::Io(e)),
    }
    let len = u32::from_be_bytes(len_buf) as usize;
    if len > MAX_CLUSTER_FRAME_BYTES {
        return Err(ClusterTransportError::FrameTooLarge(len));
    }
    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload).await?;
    let frame = serde_json::from_slice(&payload)?;
    Ok(frame)
}

pub async fn client_handshake<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    secret: &str,
    node_kind: NodeKind,
    node_id: &str,
    nonce: u64,
) -> Result<(u16, String, bool), ClusterTransportError> {
    let hmac_hex = compute_hello_hmac(secret, CLUSTER_PROTO_VERSION, node_kind, node_id, nonce);
    write_frame(
        stream,
        &ClusterFrame::Hello {
            proto_version: CLUSTER_PROTO_VERSION,
            node_kind,
            node_id: node_id.to_string(),
            nonce,
            hmac_hex,
        },
    )
    .await?;

    match read_frame(stream).await? {
        ClusterFrame::Welcome {
            shard_id,
            shard_name,
            inspection_mode,
        } => Ok((shard_id, shard_name, inspection_mode)),
        ClusterFrame::AuthRejected { reason } => Err(ClusterTransportError::AuthFailed(reason)),
        other => Err(ClusterTransportError::AuthFailed(format!(
            "unexpected handshake reply: {other:?}"
        ))),
    }
}

pub async fn server_handshake<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    secret: &str,
    shard_id: u16,
    shard_name: &str,
    inspection_mode: bool,
) -> Result<(NodeKind, String), ClusterTransportError> {
    match read_frame(stream).await? {
        ClusterFrame::Hello {
            proto_version,
            node_kind,
            node_id,
            nonce,
            hmac_hex,
        } => {
            if !verify_hello_hmac(secret, proto_version, node_kind, &node_id, nonce, &hmac_hex) {
                let _ = write_frame(
                    stream,
                    &ClusterFrame::AuthRejected {
                        reason: "invalid cluster secret or protocol version".to_string(),
                    },
                )
                .await;
                return Err(ClusterTransportError::AuthFailed(format!(
                    "rejected node {node_id} ({node_kind:?})"
                )));
            }
            write_frame(
                stream,
                &ClusterFrame::Welcome {
                    shard_id,
                    shard_name: shard_name.to_string(),
                    inspection_mode,
                },
            )
            .await?;
            Ok((node_kind, node_id))
        },
        other => {
            let _ = write_frame(
                stream,
                &ClusterFrame::AuthRejected {
                    reason: "expected Hello frame".to_string(),
                },
            )
            .await;
            Err(ClusterTransportError::AuthFailed(format!(
                "expected Hello, got {other:?}"
            )))
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{resolve_route, RegionAssignment, RouteEntry};
    use tokio::io::duplex;

    #[tokio::test]
    async fn handshake_succeeds_with_matching_secret() {
        let (mut client, mut server) = duplex(4096);
        let secret = "super-secret-cluster-key";
        let srv = tokio::spawn(async move {
            server_handshake(&mut server, secret, 64, "ISRO_1696", false).await
        });
        let cli = client_handshake(&mut client, secret, NodeKind::GameServer, "gs-1", 42)
            .await
            .expect("client handshake should succeed");
        let (kind, id) = srv.await.unwrap().expect("server handshake should succeed");
        assert_eq!(cli, (64, "ISRO_1696".to_string(), false));
        assert_eq!(kind, NodeKind::GameServer);
        assert_eq!(id, "gs-1");
    }

    #[tokio::test]
    async fn handshake_rejects_wrong_secret() {
        let (mut client, mut server) = duplex(4096);
        let srv = tokio::spawn(async move {
            server_handshake(&mut server, "good-secret", 64, "ISRO_1696", false).await
        });
        let res = client_handshake(&mut client, "wrong-secret", NodeKind::Agent, "ag-1", 99).await;
        assert!(matches!(res, Err(ClusterTransportError::AuthFailed(_))));
        assert!(srv.await.unwrap().is_err());
    }

    #[test]
    fn route_resolution_prefers_explicit_over_wildcard() {
        let routes = vec![
            RouteEntry {
                gs_id: 1,
                gs_node_id: "gs-1".into(),
                gs_ingress_addr: "127.0.0.1:16001".parse().unwrap(),
                assignment: RegionAssignment::All,
            },
            RouteEntry {
                gs_id: 2,
                gs_node_id: "gs-2".into(),
                gs_ingress_addr: "127.0.0.1:16002".parse().unwrap(),
                assignment: RegionAssignment::Explicit(vec![23687, 23688]),
            },
        ];
        assert_eq!(resolve_route(&routes, 23687).unwrap().gs_id, 2);
        assert_eq!(resolve_route(&routes, 25000).unwrap().gs_id, 1);
    }
}
