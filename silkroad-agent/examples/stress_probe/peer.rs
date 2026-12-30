//! One scripted 1.696 player. It sends raw packets and keeps a small picture of
//! its surroundings from what the agent sends.
use crate::World;
use silkroad_protocol::auth::{AuthRequest, AuthResponse, AuthResult};
use silkroad_protocol::character::{CharacterJoinRequest, CharacterJoinResponse, CharacterJoinResult};
use silkroad_protocol::spawn::{
    CharacterSpawn, EntityTypeSpawnData, GroupEntitySpawnData, GroupEntitySpawnEnd, GroupEntitySpawnStart,
    GroupSpawnDataContent,
};
use silkroad_protocol::IdentityInformation;
use skrillax_packet::{OutgoingPacket, Packet};
use skrillax_stream::handshake::{HandshakePacketRegistryExt, PassiveSecuritySetup};
use skrillax_stream::registry::PacketRegistry;
use skrillax_stream::stream::{InStreamError, SilkroadStreamWrite, SilkroadTcpExt};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::OwnedWriteHalf;
use tokio::net::TcpStream;
use tokio::task::JoinHandle;
use tokio::time::{timeout, Instant};

pub type Failure = Box<dyn std::error::Error + Send + Sync>;

#[derive(Default)]
pub struct View {
    pub uid: u32,
    pub players: HashSet<u32>,
    pub monsters: HashSet<u32>,
    pub items: HashSet<u32>,
    /// World ID by reference ID.
    pub npcs: HashMap<u32, u32>,
    pub gates: HashMap<u32, u32>,
    pub seen: HashMap<u16, u32>,
    pub last: HashMap<u16, Vec<u8>>,
    /// Items that this player put on the ground, less those picked up.
    pub grounded: i64,
    pub fell: i64,
    pub closed: bool,
    /// Keep event transitions even when the next notice arrives in the same tick.
    pub arena_team: Option<u8>,
    pub event_fighting: bool,
    /// Every packet in full, for a phase that reads the answers.
    pub log: Vec<(u16, Vec<u8>)>,
    pub times: Vec<Instant>,
    pub logging: bool,
}

impl View {
    pub fn count(&self, opcode: u16) -> u32 {
        self.seen.get(&opcode).copied().unwrap_or_default()
    }

    fn learn(&mut self, group: GroupEntitySpawnData) {
        for entry in group.content {
            match entry {
                GroupSpawnDataContent::Despawn { id } => {
                    self.players.remove(&id);
                    self.monsters.remove(&id);
                    self.items.remove(&id);
                },
                GroupSpawnDataContent::Spawn { data } => match data {
                    EntityTypeSpawnData::Character { unique_id, .. } => {
                        self.players.insert(unique_id);
                    },
                    EntityTypeSpawnData::Monster { unique_id, .. } => {
                        self.monsters.insert(unique_id);
                    },
                    EntityTypeSpawnData::GoldItem { unique_id, .. }
                    | EntityTypeSpawnData::EquipmentItem { unique_id, .. }
                    | EntityTypeSpawnData::ConsumableItem { unique_id, .. } => {
                        self.items.insert(unique_id);
                    },
                    EntityTypeSpawnData::NPC { ref_id, unique_id, .. } => {
                        self.npcs.insert(ref_id, unique_id);
                    },
                    EntityTypeSpawnData::TeleportGate { ref_id, unique_id, .. } => {
                        self.gates.insert(ref_id, unique_id);
                    },
                    _ => {},
                },
            }
        }
    }
}

pub struct Peer {
    writer: SilkroadStreamWrite<OwnedWriteHalf>,
    pub view: Arc<Mutex<View>>,
    reader: JoinHandle<()>,
    /// The latest requests, to repeat what came before a crash.
    pub sent: VecDeque<(u16, Vec<u8>)>,
    pub total: u64,
}

impl Drop for Peer {
    fn drop(&mut self) {
        self.reader.abort();
    }
}

/// How far a sign-in goes before the caller takes over.
#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
pub enum Until {
    Handshake,
    Identity,
    Auth,
    /// The join request is on its way and nobody waits for the answer.
    Joining,
    /// The character arrived, the client still loads.
    Loading,
    Playing,
}

pub async fn http(port: u16, request: String) -> Result<String, Failure> {
    let work = async {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await?;
        stream.write_all(request.as_bytes()).await?;
        let mut answer = String::new();
        stream.read_to_string(&mut answer).await?;
        let (head, body) = answer.split_once("\r\n\r\n").ok_or("no HTTP body")?;
        if !head.contains(" 200 ") {
            return Err(head.lines().next().unwrap_or_default().to_owned().into());
        }
        Ok::<_, Failure>(body.to_owned())
    };
    timeout(Duration::from_secs(10), work).await?
}

pub async fn reserve(world: &World, player: usize) -> Result<u32, Failure> {
    let (id, name) = &world.users[player];
    let body = format!("{{\"user_id\":{id},\"username\":\"{name}\"}}");
    let request = format!(
        "POST /request HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nTOKEN: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        world.rpc_token, body.len());
    let answer: serde_json::Value = serde_json::from_str(&http(world.rpc, request).await?)?;
    answer["Success"]["token"]
        .as_u64()
        .map(|token| token as u32)
        .ok_or_else(|| format!("no reservation for {name}: {answer}").into())
}

fn reading() -> PacketRegistry {
    PacketRegistry::builder()
        .register_passive_handshake()
        .register::<IdentityInformation>()
        .register::<AuthRequest>()
        .register::<AuthResponse>()
        .register::<CharacterJoinRequest>()
        .register::<CharacterJoinResponse>()
        .register::<CharacterSpawn>()
        .register::<GroupEntitySpawnStart>()
        .register::<GroupEntitySpawnData>()
        .register::<GroupEntitySpawnEnd>()
        .build()
        .unwrap()
}

pub const FINISH_LOADING: u16 = 0x34C6;
pub const LOADED: u16 = 0x3077;
pub const RESET: u16 = 0x34B5;
pub const RESET_READY: u16 = 0x34B6;

impl Peer {
    /// Opens a connection. `reset` makes a later close look like a lost line (RST).
    pub async fn connect(port: u16, reset: bool) -> Result<Self, Failure> {
        let stream = timeout(Duration::from_secs(10), TcpStream::connect(("127.0.0.1", port))).await??;
        stream.set_nodelay(true)?;
        if reset {
            #[allow(deprecated)]
            stream.set_linger(Some(Duration::ZERO))?;
        }
        let (mut reader, mut writer) = stream.into_silkroad_stream(reading());
        silkroad_protocol::wire_entity::WireEntityCatalog::install(&reader.context());
        timeout(Duration::from_secs(10), PassiveSecuritySetup::handle(&mut reader, &mut writer)).await??;
        let view = Arc::new(Mutex::new(View::default()));
        let frames = view.clone();
        reader.on_after_read(move |frame, _| {
            let mut view = frames.lock().unwrap();
            *view.seen.entry(frame.opcode()).or_default() += 1;
            if view.logging {
                view.log.push((frame.opcode(), frame.data().to_vec()));
                view.times.push(Instant::now());
            }
            match (frame.opcode(), &frame.data()[..]) {
                (0x34D2, [4, _, team]) => view.arena_team = Some(*team),
                (0x34D2, [8, ..]) | (0x34B1, [4]) | (0x34B1, [255, 14, ..]) => view.event_fighting = true,
                (0x34D2, [255, 240, .., team]) => {
                    view.arena_team = Some(*team);
                    view.event_fighting = true;
                },
                (0x34D2, [5 | 9, ..]) | (0x34B1, [9]) => view.event_fighting = false,
                (0xB034, [1, 7, ..]) => {
                    view.grounded += 1;
                    view.fell += 1;
                },
                (0xB034, [1, 6, ..]) => view.grounded -= 1,
                _ => {},
            }
            // The packet itself follows a moment later. Until then there is no verdict.
            if [AuthResponse::ID, CharacterJoinResponse::ID].contains(&frame.opcode()) {
                view.last.remove(&frame.opcode());
                return;
            }
            view.last.insert(frame.opcode(), frame.data()[..frame.data().len().min(64)].to_vec());
        });
        let shared = view.clone();
        let task = tokio::spawn(async move {
            loop {
                match reader.next_packet().await {
                    Ok(packet) if packet.opcode() == GroupEntitySpawnData::ID => {
                        if let Ok(group) = packet.into_packet::<GroupEntitySpawnData>() {
                            shared.lock().unwrap().learn(group);
                        }
                    },
                    Ok(packet) if packet.opcode() == CharacterSpawn::ID => {
                        if let Some(spawn) = packet.as_packet::<CharacterSpawn>() {
                            shared.lock().unwrap().uid = spawn.unique_id;
                        }
                    },
                    Ok(packet) if packet.opcode() == AuthResponse::ID => {
                        let good = packet
                            .as_packet::<AuthResponse>()
                            .is_some_and(|answer| matches!(answer.result, AuthResult::Success { .. }));
                        shared.lock().unwrap().last.insert(AuthResponse::ID, vec![good.into()]);
                    },
                    Ok(packet) if packet.opcode() == CharacterJoinResponse::ID => {
                        let good = packet
                            .as_packet::<CharacterJoinResponse>()
                            .is_some_and(|answer| matches!(answer.result, CharacterJoinResult::Success));
                        shared.lock().unwrap().last.insert(CharacterJoinResponse::ID, vec![good.into()]);
                    },
                    Ok(_) | Err(InStreamError::UnmatchedOpcode(_) | InStreamError::PacketError(_)) => {},
                    Err(_) => break,
                }
            }
            shared.lock().unwrap().closed = true;
        });
        Ok(Self { writer, view, reader: task, sent: VecDeque::new(), total: 0 })
    }

    pub async fn sign_in(world: &World, player: usize, reset: bool, until: Until) -> Result<Self, Failure> {
        let token = reserve(world, player).await?;
        Self::redeem(world, player, token, reset, until).await
    }

    pub async fn redeem(world: &World, player: usize, token: u32, reset: bool, until: Until) -> Result<Self, Failure> {
        let mut peer = Self::connect(world.agent, reset).await?;
        peer.view.lock().unwrap().logging = world.logging;
        if until == Until::Handshake {
            return Ok(peer);
        }
        peer.writer.write_packet(IdentityInformation::new("SR_Client".into(), 0)).await?;
        peer.answer(IdentityInformation::ID, 0, 10).await?;
        if until == Until::Identity {
            return Ok(peer);
        }
        let login = AuthRequest {
            token,
            username: world.users[player].1.clone(),
            password: String::new(),
            unknown: 0,
            mac_bytes: [0; 6],
        };
        peer.writer.write_packet(login).await?;
        peer.wait(15, "AuthResponse", |view| view.last.contains_key(&AuthResponse::ID)).await?;
        if peer.last(AuthResponse::ID) != [1] {
            return Err("the agent refused the sign-in".into());
        }
        if until == Until::Auth {
            return Ok(peer);
        }
        peer.writer.write_packet(CharacterJoinRequest { character_name: World::character(player) }).await?;
        if until == Until::Joining {
            return Ok(peer);
        }
        peer.wait(30, "CharacterJoinResponse", |view| view.last.contains_key(&CharacterJoinResponse::ID)).await?;
        if peer.last(CharacterJoinResponse::ID) != [1] {
            return Err("the agent refused the character".into());
        }
        peer.wait(30, "the character", |view| view.uid != 0).await?;
        if until == Until::Loading {
            return Ok(peer);
        }
        peer.send(FINISH_LOADING, &[]).await?;
        peer.answer(LOADED, 0, 30).await?;
        peer.send(0x3537, &[1]).await?;
        Ok(peer)
    }

    pub async fn send(&mut self, opcode: u16, data: &[u8]) -> Result<(), Failure> {
        if self.sent.len() == 400 {
            self.sent.pop_front();
        }
        self.sent.push_back((opcode, data.to_vec()));
        self.total += 1;
        let packet = OutgoingPacket::Simple { opcode, data: data.to_vec().into() };
        timeout(Duration::from_secs(20), self.writer.write(packet)).await??;
        Ok(())
    }

    /// An inventory operation: its number, then the fields.
    pub async fn bag(&mut self, operation: u8, fields: &[u8]) -> Result<(), Failure> {
        self.send(0x7034, &[&[operation], fields].concat()).await
    }

    pub fn closed(&self) -> bool {
        self.view.lock().unwrap().closed
    }

    pub fn uid(&self) -> u32 {
        self.view.lock().unwrap().uid
    }

    pub fn count(&self, opcode: u16) -> u32 {
        self.view.lock().unwrap().count(opcode)
    }

    pub fn last(&self, opcode: u16) -> Vec<u8> {
        self.view.lock().unwrap().last.get(&opcode).cloned().unwrap_or_default()
    }

    /// Waits until the agent has sent this opcode more than `before` times.
    pub async fn answer(&mut self, opcode: u16, before: u32, seconds: u64) -> Result<(), Failure> {
        self.wait(seconds, &format!("{opcode:04X}"), |view| view.count(opcode) > before).await
    }

    pub async fn wait(&mut self, seconds: u64, what: &str, check: impl Fn(&View) -> bool + Send) -> Result<(), Failure> {
        let end = Instant::now() + Duration::from_secs(seconds);
        loop {
            {
                let view = self.view.lock().unwrap();
                if check(&view) {
                    return Ok(());
                }
                if view.closed {
                    return Err(format!("connection closed while waiting for {what}").into());
                }
            }
            if Instant::now() > end {
                return Err(format!("no {what} within {seconds} s").into());
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    /// Answers a world change as the client does after its loading screen.
    pub async fn finish_reset(&mut self, before: u32) -> Result<(), Failure> {
        self.answer(RESET, before, 20).await?;
        let loaded = self.count(LOADED);
        self.send(RESET_READY, &[]).await?;
        self.wait(20, "the new place", |view| view.count(CharacterSpawn::ID) > 1 || view.count(LOADED) > loaded).await?;
        self.send(FINISH_LOADING, &[]).await
    }
}
