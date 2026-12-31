pub use silkroad_base_protocol::*;
use skrillax_packet::Packet;
use skrillax_serde::*;

#[derive(Clone, Eq, PartialEq, Copy, Serialize, ByteSize, Deserialize, Debug)]
pub enum SecurityCodeAction {
    #[silkroad(value = 1)]
    Define,
    #[silkroad(value = 4)]
    Enter,
    #[silkroad(value = 0xFF)]
    Unknown,
}

#[derive(Clone, Eq, PartialEq, Copy, Deserialize, Serialize, ByteSize, Debug)]
pub enum PasscodeRequiredCode {
    #[silkroad(value = 0)]
    DefinePasscode,
    #[silkroad(value = 1)]
    PasscodeRequired,
    #[silkroad(value = 2)]
    PasscodeBlocked,
    #[silkroad(value = 3)]
    PasscodeInvalid,
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Debug)]
pub enum PatchError {
    #[silkroad(value = 1)]
    InvalidVersion,
    #[silkroad(value = 2)]
    Update {
        server_ip: String,
        server_port: u16,
        current_version: u32,
        #[silkroad(list_type = "has-more")]
        patch_files: Vec<PatchFile>,
        http_server: String,
    },
    #[silkroad(value = 3)]
    Offline,
    #[silkroad(value = 4)]
    InvalidClient,
    #[silkroad(value = 5)]
    PatchDisabled,
}

impl PatchError {
    pub fn update(
        server_ip: String,
        server_port: u16,
        current_version: u32,
        patch_files: Vec<PatchFile>,
        http_server: String,
    ) -> Self {
        PatchError::Update {
            server_ip,
            server_port,
            current_version,
            patch_files,
            http_server,
        }
    }
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Debug)]
pub enum PatchResult {
    #[silkroad(value = 1)]
    UpToDate { unknown: u8 },
    #[silkroad(value = 2)]
    Problem { error: PatchError },
}

impl PatchResult {
    pub fn uptodate() -> Self {
        PatchResult::UpToDate { unknown: 0 }
    }

    pub fn problem(error: PatchError) -> Self {
        PatchResult::Problem { error }
    }
}

#[derive(Clone, Eq, PartialEq, Copy, Deserialize, Serialize, ByteSize, Debug)]
pub enum PasscodeAccountStatus {
    #[silkroad(value = 4)]
    Ok,
    #[silkroad(value = 2)]
    EmailUnverified,
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Debug)]
pub enum BlockReason {
    #[silkroad(value = 2)]
    AccountInspection,
    #[silkroad(value = 1)]
    Punishment {
        /// Reader 00585E00 takes UTF-16 here (00586212, 005B1870).
        #[cfg_attr(feature = "v657", silkroad(size = 2))]
        reason: String,
        end: ExpandedSilkroadTime,
    },
}

impl BlockReason {
    pub fn punishment(reason: String, end: ExpandedSilkroadTime) -> Self {
        BlockReason::Punishment { reason, end }
    }
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Debug)]
pub enum SecurityError {
    #[silkroad(value = 1)]
    InvalidCredentials { max_attempts: u32, current_attempts: u32 },
    #[silkroad(value = 2)]
    Blocked { reason: BlockReason },
    #[silkroad(value = 3)]
    AlreadyConnected,
    #[silkroad(value = 4)]
    Inspection,
    #[silkroad(value = 6)]
    ServerFull,
    #[silkroad(value = 0x1A)]
    LoginQueue {
        total_in_queue: u16,
        expected_wait_time: u32,
    },
    #[silkroad(value = 0x2A)]
    PasswordExpired,
    #[silkroad(value = 8)]
    IpLimit,
    #[silkroad(value = 0x1C)]
    QueueLimitReached,
}

impl SecurityError {
    pub fn invalidcredentials(max_attempts: u32, current_attempts: u32) -> Self {
        SecurityError::InvalidCredentials {
            max_attempts,
            current_attempts,
        }
    }

    pub fn blocked(reason: BlockReason) -> Self {
        SecurityError::Blocked { reason }
    }

    pub fn loginqueue(total_in_queue: u16, expected_wait_time: u32) -> Self {
        SecurityError::LoginQueue {
            total_in_queue,
            expected_wait_time,
        }
    }
}

#[derive(Clone, Deserialize, Serialize, ByteSize)]
pub enum LoginResult {
    #[silkroad(value = 1)]
    Success {
        session_id: u32,
        agent_ip: String,
        agent_port: u16,
        unknown: u8,
    },
    #[silkroad(value = 2)]
    LoginError { error: SecurityError },
    #[silkroad(value = 3)]
    Unknown,
}

impl std::fmt::Debug for LoginResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Success { .. } => f.write_str("Success([REDACTED])"),
            Self::LoginError { error } => f.debug_tuple("LoginError").field(error).finish(),
            Self::Unknown => f.write_str("Unknown"),
        }
    }
}

impl LoginResult {
    pub fn success(session_id: u32, agent_ip: String, agent_port: u16) -> Self {
        LoginResult::Success {
            session_id,
            agent_ip,
            agent_port,
            unknown: 1,
        }
    }

    pub fn error(error: SecurityError) -> Self {
        LoginResult::LoginError { error }
    }
}

#[derive(Clone, Serialize, ByteSize, Debug)]
pub struct QueueUpdateStatus {
    pub total_in_queue: u16,
    pub expected_wait_time: u32,
    pub current_position: u16,
}

impl QueueUpdateStatus {
    pub fn new(total_in_queue: u16, expected_wait_time: u32, current_position: u16) -> Self {
        QueueUpdateStatus {
            total_in_queue,
            expected_wait_time,
            current_position,
        }
    }
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Debug)]
pub struct PatchFile {
    pub file_id: u32,
    pub filename: String,
    pub file_path: String,
    pub size: u32,
    pub in_pk2: bool,
}

impl PatchFile {
    pub fn new(file_id: u32, filename: String, file_path: String, size: u32, in_pk2: bool) -> Self {
        PatchFile {
            file_id,
            filename,
            file_path,
            size,
            in_pk2,
        }
    }
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Debug)]
pub struct GatewayNotice {
    #[cfg_attr(feature = "v657", silkroad(size = 2))]
    pub subject: String,
    #[cfg_attr(feature = "v657", silkroad(size = 2))]
    pub article: String,
    pub published: ExpandedSilkroadTime,
}

impl GatewayNotice {
    pub fn new(subject: String, article: String, published: ExpandedSilkroadTime) -> Self {
        GatewayNotice {
            subject,
            article,
            published,
        }
    }
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Debug)]
pub struct PingServer {
    // Verified in sro_client.exe v1.696 (0x01009030..0x01009066):
    // 0xA107 always reads (u8 index, String domain, u16 port) in this exact order.
    pub index: u8,
    pub domain: String,
    pub unknown: u16,
}

impl PingServer {
    pub fn new(index: u8, domain: String) -> Self {
        PingServer {
            index,
            domain,
            unknown: 0x32bd,
        }
    }
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Debug)]
pub struct Shard {
    pub id: u16,
    #[cfg_attr(feature = "v657", silkroad(size = 2))]
    pub name: String,
    pub status: u8,
    pub is_online: bool,
}

impl Shard {
    pub fn new(id: u16, name: String, status: u8, is_online: bool) -> Self {
        Shard {
            id,
            name,
            status,
            is_online,
        }
    }
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Debug)]
pub struct Farm {
    pub id: u8,
    pub name: String,
}

impl Farm {
    pub fn new(id: u8, name: String) -> Self {
        Farm { id, name }
    }
}

#[derive(Clone, Serialize, Deserialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0x6100)]
pub struct PatchRequest {
    pub content: u8,
    pub module: String,
    pub version: u32,
}

#[derive(Clone, Serialize, Deserialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0xA100, massive = true)]
pub struct PatchResponse {
    pub result: PatchResult,
}

impl PatchResponse {
    pub fn new(result: PatchResult) -> Self {
        PatchResponse { result }
    }

    pub fn up_to_date() -> Self {
        PatchResponse {
            result: PatchResult::UpToDate { unknown: 0 },
        }
    }

    pub fn error(error: PatchError) -> Self {
        PatchResponse {
            result: PatchResult::Problem { error },
        }
    }
}

#[derive(Clone, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x610A, encrypted = true)]
pub struct LoginRequest {
    pub unknown_1: u8,
    pub username: String,
    pub password: String,
    pub shard_id: u16,
    pub unknown_2: u8,
}

impl LoginRequest {
    pub fn new(username: String, password: String, shard_id: u16) -> Self {
        Self { unknown_1: 18, username, password, shard_id, unknown_2: 0 }
    }
}

impl std::fmt::Debug for LoginRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoginRequest")
            .field("unknown_1", &self.unknown_1)
            .field("username", &self.username)
            .field("password", &"[REDACTED]")
            .field("shard_id", &self.shard_id)
            .field("unknown_2", &self.unknown_2)
            .finish()
    }
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0xA10A, encrypted = true)]
pub struct LoginResponse {
    pub result: LoginResult,
}

impl LoginResponse {
    pub fn new(result: LoginResult) -> Self {
        LoginResponse { result }
    }

    pub fn error(error: SecurityError) -> Self {
        LoginResponse {
            result: LoginResult::error(error),
        }
    }
}

#[derive(Clone, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x6117)]
pub struct SecurityCodeInput {
    pub action: SecurityCodeAction,
    pub inner_size: u16,
    pub data: [u8; 8],
}

impl std::fmt::Debug for SecurityCodeInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SecurityCodeInput([REDACTED])")
    }
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0xA117)]
pub struct SecurityCodeResponse {
    pub account_status: PasscodeAccountStatus,
    pub result: u8,
    pub invalid_attempts: u8,
}

impl SecurityCodeResponse {
    pub fn new(account_status: PasscodeAccountStatus, result: u8, invalid_attempts: u8) -> Self {
        SecurityCodeResponse {
            account_status,
            result,
            invalid_attempts,
        }
    }

    pub fn success() -> Self {
        SecurityCodeResponse {
            account_status: PasscodeAccountStatus::Ok,
            result: 1,
            invalid_attempts: 3,
        }
    }
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0x6104)]
pub struct GatewayNoticeRequest {
    pub unknown: u8,
}

#[derive(Clone, Serialize, Deserialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0xA104, massive = true)]
pub struct GatewayNoticeResponse {
    #[silkroad(list_type = "length")]
    pub notices: Vec<GatewayNotice>,
}

impl GatewayNoticeResponse {
    pub fn new(notices: Vec<GatewayNotice>) -> Self {
        GatewayNoticeResponse { notices }
    }
}

#[derive(Clone, Serialize, Deserialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0x6106)]
pub struct UdpPingServerRequest;

#[derive(Clone, Copy, Deserialize, Serialize, ByteSize, Debug)]
pub struct UdpPingServer {
    pub index: u8,
    pub ip: [u8; 4],
}

impl UdpPingServer {
    pub fn new(index: u8, ip: [u8; 4]) -> Self {
        UdpPingServer { index, ip }
    }
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0xA106)]
pub struct UdpPingServerResponse {
    #[silkroad(list_type = "length")]
    pub servers: Vec<UdpPingServer>,
}

impl UdpPingServerResponse {
    pub fn new(servers: Vec<UdpPingServer>) -> Self {
        UdpPingServerResponse { servers }
    }
}

#[derive(Clone, Serialize, Deserialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0x6107)]
pub struct PingServerRequest;

#[derive(Clone, Deserialize, Serialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0xA107)]
pub struct PingServerResponse {
    #[silkroad(list_type = "length")]
    pub servers: Vec<PingServer>,
}

impl PingServerResponse {
    pub fn new(servers: Vec<PingServer>) -> Self {
        PingServerResponse { servers }
    }
}

#[derive(Clone, Serialize, Deserialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0x6101)]
pub struct ShardListRequest;

#[derive(Clone, Deserialize, Serialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0xA101)]
pub struct ShardListResponse {
    #[silkroad(list_type = "has-more")]
    pub farms: Vec<Farm>,
    #[silkroad(list_type = "has-more")]
    pub shards: Vec<Shard>,
}

impl ShardListResponse {
    pub fn new(farms: Vec<Farm>, shards: Vec<Shard>) -> Self {
        ShardListResponse { farms, shards }
    }
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0x2116)]
pub struct PasscodeRequiredResponse {
    pub result: PasscodeRequiredCode,
}

impl PasscodeRequiredResponse {
    pub fn new(result: PasscodeRequiredCode) -> Self {
        PasscodeRequiredResponse { result }
    }

    pub fn define_passcode() -> Self {
        PasscodeRequiredResponse {
            result: PasscodeRequiredCode::DefinePasscode,
        }
    }

    pub fn passcode_required() -> Self {
        PasscodeRequiredResponse {
            result: PasscodeRequiredCode::PasscodeRequired,
        }
    }

    pub fn passcode_invalid() -> Self {
        PasscodeRequiredResponse {
            result: PasscodeRequiredCode::PasscodeInvalid,
        }
    }

    pub fn passcode_blocked() -> Self {
        PasscodeRequiredResponse {
            result: PasscodeRequiredCode::PasscodeBlocked,
        }
    }
}

// 1.696, 005866B0. Status 1 carries a total, milliseconds per place
// and position. Status 2 is an error with no trailing fields.
#[derive(Clone, Serialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0x210E)]
pub struct QueueUpdate {
    pub result: u8,
    #[silkroad(when = "result == 1")]
    pub status: Option<QueueUpdateStatus>,
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0x610F)]
pub struct QueueRequest {
    pub action: u8,
}

// 00586780. Action 1 cancels. Action 2 opens an optional web service
// which Rusty does not provide. Reject it without removing the ticket.
#[derive(Clone, Serialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0xA10F)]
pub struct QueueResponse {
    pub action: u8,
    pub result: u8,
    #[silkroad(when = "result == 2")]
    pub error: Option<u8>,
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0x2005)]
pub struct FrameworkStateUpdate {
    pub flag: u8,
    #[silkroad(when = "flag & 0x01 != 0")]
    pub server_body: Option<FrameworkStateServerBodyCont>,
    #[silkroad(when = "flag & 0x02 != 0")]
    pub server_cord: Option<FrameworkStateServerCordCont>,
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Debug)]
pub struct FrameworkStateServerBodyCont {
    pub _empty: u8,
    #[silkroad(list_type = "break")]
    pub inner: Vec<FrameworkStateServerBody>,
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Debug)]
pub struct FrameworkStateServerBody {
    pub id: u16,
    pub state: u32,
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Debug)]
pub struct FrameworkStateServerCordCont {
    pub _empty: u8,
    #[silkroad(list_type = "break")]
    pub inner: Vec<FrameworkStateServerCord>,
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Debug)]
pub struct FrameworkStateServerCord {
    pub cord: u32,
    pub state: u32,
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0x6005)]
pub struct FrameworkStateRequest {
    pub flag: u8,
    #[silkroad(when = "flag & 0x01 != 0")]
    pub server_body: Option<FrameworkRequestServerBodyCont>,
    #[silkroad(when = "flag & 0x02 != 0")]
    pub server_cord: Option<FrameworkRequestServerCordCont>,
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Debug)]
pub struct FrameworkRequestServerBodyCont {
    pub _empty: u8,
    #[silkroad(list_type = "break")]
    pub inner: Vec<u32>,
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Debug)]
pub struct FrameworkRequestServerCordCont {
    pub _empty: u8,
    #[silkroad(list_type = "break")]
    pub inner: Vec<u32>,
}

pub struct UnknownLargePacketD {
    pub unknown_1: u8, // 0
    pub inner: Vec<UnknownLargePacketDInner>,
}

pub struct UnknownLargePacketDInner {
    pub index: u32,
    pub unknown_1: u8, // 0x01
    pub inner: Vec<UnknownLargePacketDInnerInner>,
}

pub struct UnknownLargePacketDInnerInner {
    pub index: u64,
    pub data: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn official_queue_and_code_packets() {
        fn wire(packet: impl Serialize + ByteSize, expected: &[u8]) {
            let mut bytes = skrillax_serde::__internal::bytes::BytesMut::new();
            packet.write_to(&mut bytes, &SerdeContext::default()).unwrap();
            assert_eq!(packet.byte_size(), expected.len());
            assert_eq!(&bytes[..], expected);
        }
        wire(LoginResponse::error(SecurityError::loginqueue(3, 30000)), &[2, 26, 3, 0, 48, 117, 0, 0]);
        wire(QueueUpdate { result: 1, status: Some(QueueUpdateStatus::new(4, 1000, 2)) },
            &[1, 4, 0, 232, 3, 0, 0, 2, 0]);
        wire(QueueRequest { action: 1 }, &[1]);
        wire(QueueResponse { action: 1, result: 1, error: None }, &[1, 1]);
        wire(QueueResponse { action: 2, result: 2, error: Some(1) }, &[2, 2, 1]);
        wire(PasscodeRequiredResponse::passcode_required(), &[1]);
        wire(SecurityCodeResponse::new(PasscodeAccountStatus::Ok, 2, 2), &[4, 2, 2]);
    }

    #[test]
    fn ping_server_v1696_wire_order_matches_client() {
        let mut bytes = skrillax_serde::__internal::bytes::BytesMut::new();
        let ctx = SerdeContext::default();
        PingServer::new(2, "127.0.0.1".to_string())
            .write_to(&mut bytes, &ctx)
            .unwrap();
        // sro_client.exe 0x01009030..0x01009066 reads: u8 index, u16 len + ASCII domain, u16 port (0x32BD)
        assert_eq!(
            bytes.as_ref(),
            &[2, 9, 0, b'1', b'2', b'7', b'.', b'0', b'.', b'0', b'.', b'1', 0xbd, 0x32]
        );
    }

    #[cfg(feature = "v657")]
    #[test]
    fn the_reason_for_a_blocked_account_is_wide_text() {
        use chrono::TimeZone;
        let end = chrono::Utc.with_ymd_and_hms(2099, 12, 31, 23, 59, 59).unwrap().try_into().unwrap();
        let reason = BlockReason::punishment("No".into(), end);
        let response = LoginResponse::error(SecurityError::Blocked { reason });
        let mut bytes = skrillax_serde::__internal::bytes::BytesMut::new();
        response.write_to(&mut bytes, &SerdeContext::default()).unwrap();
        assert_eq!(&bytes[..9], &[2, 2, 1, 2, 0, b'N', 0, b'o', 0]);
        assert_eq!(bytes.len(), 9 + 16, "six u16 and one u32 follow");
    }

    #[test]
    fn login_packets_require_encryption_and_hide_session() {
        assert!(LoginRequest::ENCRYPTED && LoginResponse::ENCRYPTED);
        let response = LoginResponse::new(LoginResult::success(123456789, "127.0.0.1".into(), 15780));
        assert!(!format!("{response:?}").contains("123456789"));
    }

    #[test]
    fn login_request_debug_redacts_password() {
        let request = LoginRequest {
            unknown_1: 1,
            username: "test-user".to_owned(),
            password: "login-password-canary".to_owned(),
            shard_id: 7,
            unknown_2: 2,
        };

        for output in [format!("{request:?}"), format!("{request:#?}")] {
            assert!(!output.contains("login-password-canary"));
            assert!(output.contains("[REDACTED]"));
            assert!(output.contains("test-user"));
        }
    }
}
