//! 1.696 mailbox. Dispatch 0xdf4c61, response 0xdfe7c0, header 0x708a10, body 0x713e30.
use crate::typed_text::TypedText;
use skrillax_packet::Packet;
use skrillax_serde::*;
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x70de)]
pub struct MailRequest {
    pub command: Command,
}
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub enum Command {
    #[silkroad(value = 1)]
    Check,
    #[silkroad(value = 2)]
    Open { id: u64 },
    #[silkroad(value = 3)]
    Send {
        kind: u8,
        #[silkroad(size = 2)]
        subject: String,
        #[silkroad(size = 2)]
        body: String,
        recipients: Vec<TypedText>,
    },
    #[silkroad(value = 4)]
    Delete { ids: Vec<u64> },
    #[silkroad(value = 5)]
    List,
    #[silkroad(value = 6)]
    Sync {
        #[silkroad(size = 2)]
        ids: Vec<u64>,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xb0de)]
pub struct MailReply {
    pub result: Outcome,
}
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub enum Outcome {
    #[silkroad(value = 1)]
    Ok { data: Data },
    #[silkroad(value = 2)]
    Fail { op: u8, error: u16 },
}
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub enum Data {
    #[silkroad(value = 1)]
    Status { state: u8, total: u16 },
    #[silkroad(value = 2)]
    Message {
        id: u64,
        #[silkroad(size = 2)]
        body: String,
        attachments: Vec<crate::inventory::ItemContentData>,
    },
    #[silkroad(value = 3)]
    Sent { kind: u8, sent: u8, failed: Vec<Rejected> },
    #[silkroad(value = 4)]
    Deleted { results: Vec<Deleted>, extra: Vec<Header> },
    #[silkroad(value = 5)]
    Inbox { total: u16, more: u8, rows: Vec<Header> },
    #[silkroad(value = 6)]
    Synced {
        total: u16,
        #[silkroad(size = 2)]
        states: Vec<State>,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub struct Header {
    pub kind: u8,
    pub id: u64,
    pub flags: u8,
    pub sender: String,
    #[silkroad(size = 2)]
    pub subject: String,
    pub sent: u32,
    pub expires: u32,
    pub items: Vec<u32>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub struct State {
    pub id: u64,
    pub exists: u8,
}
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub struct Deleted {
    pub id: u64,
    pub result: u16,
}
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub struct Rejected {
    pub name: String,
    pub error: u16,
}
#[test]
fn mail_layout() {
    let ctx = SerdeContext::default();
    let mut b = bytes::BytesMut::new();
    let r = MailRequest {
        command: Command::Send {
            kind: 1,
            subject: "A".into(),
            body: "B".into(),
            recipients: vec!["Pep".into()],
        },
    };
    r.write_to(&mut b, &ctx).unwrap();
    assert_eq!(&b[..], &[3, 1, 1, 0, 65, 0, 1, 0, 66, 0, 1, 3, 0, 80, 101, 112]);
    assert!(MailRequest::read_from(&mut &b[..15], &ctx).is_err());
    b.clear();
    MailReply {
        result: Outcome::Ok {
            data: Data::Inbox {
                total: 0,
                more: 0,
                rows: vec![],
            },
        },
    }
    .write_to(&mut b, &ctx)
    .unwrap();
    assert_eq!(&b[..], &[1, 5, 0, 0, 0, 0]);
}

/// New post, 1.696 handler 0xdff510 reads the header through 0x708d80.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x38dd)]
pub struct NewPost {
    pub result: u8,
    pub header: Header,
}

/// 1.696 ed9ff0 writes a byte count followed by 64-bit message IDs.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x70df)]
pub struct ClaimMail {
    pub ids: Vec<u64>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xb0df)]
pub enum ClaimResult {
    #[silkroad(value = 1)]
    Success { messages: Vec<ClaimedMail> },
    #[silkroad(value = 2)]
    Failure { error: u16 },
}
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub struct ClaimedMail {
    pub id: u64,
    pub expires: u32,
}
