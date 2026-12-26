//! Read-only localhost launcher check. Never opens a client archive or signs in.
use silkroad_gateway_protocol::{IdentityInformation, PatchError, PatchRequest, PatchResponse, PatchResult};
use skrillax_stream::{
    handshake::{HandshakePacketRegistryExt, PassiveSecuritySetup},
    registry::PacketRegistry,
    stream::SilkroadTcpExt,
};
use tokio::{
    net::TcpStream,
    time::{timeout, Duration},
};

type Error = Box<dyn std::error::Error + Send + Sync>;

async fn check(from: u32) -> Result<(), Error> {
    let registry = PacketRegistry::builder()
        .register_passive_handshake()
        .register::<IdentityInformation>()
        .register_outgoing::<PatchRequest>()
        .register_incoming::<PatchResponse>()
        .build()?;
    let tcp = TcpStream::connect(("127.0.0.1", 15779)).await?;
    let (mut r, mut w) = tcp.into_silkroad_stream(registry);
    PassiveSecuritySetup::handle(&mut r, &mut w).await?;
    w.write_packet(IdentityInformation::new("SR_Client".into(), 0)).await?;
    let greeting = r.next_packet().await?;
    if greeting.as_packet::<IdentityInformation>().is_none() {
        return Err("No gateway greeting".into());
    }
    w.write_packet(PatchRequest {
        content: 18,
        module: "SR_Client".into(),
        version: from,
    })
    .await?;
    let packet = r.next_packet().await?;
    let patch = packet.as_packet::<PatchResponse>().ok_or("Missing patch reply")?;
    match &patch.result {
        PatchResult::UpToDate { .. } => println!("{from} current"),
        PatchResult::Problem {
            error:
                PatchError::Update {
                    current_version,
                    patch_files,
                    http_server,
                    ..
                },
        } => {
            println!("{from} -> {current_version} via {http_server}");
            for file in patch_files {
                println!(
                    "{}/{} {} bytes archive={}",
                    file.file_path, file.filename, file.size, file.in_pk2
                );
            }
        },
        _ => return Err("Version rejected".into()),
    }
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Error> {
    for arg in std::env::args().skip(1) {
        timeout(Duration::from_secs(10), check(arg.parse()?)).await??;
    }
    Ok(())
}
