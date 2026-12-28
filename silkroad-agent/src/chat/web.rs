//! Ephemeral mirror of delivered lines. The lifetime is a single world login.
//! The SMC checks ownership; the game checks it again before queuing anything.
use super::limits::chat_line;
use crate::comp::{inventory::PlayerInventory, net::Client, player::Player};
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use serde_json::{json, Value};
use silkroad_game_base::{MainInventorySlot, SpawningState};
use silkroad_protocol::{
    chat::{ChatMessage, ChatMessageResponse, ChatMessageResult, ChatTarget, GlobalChatText},
    inventory::ItemUseRequest,
};
use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, LazyLock, Mutex, Weak},
    time::{Duration, Instant},
};

#[derive(Default)]
pub(crate) struct Mailbox {
    key: String,
    owner: i32,
    character: i32,
    lines: VecDeque<Value>,
    pending: Option<(Instant, ChatMessage)>,
    last: u64,
    scrolls: u32,
    pub(crate) rares: VecDeque<(u32, String, u32)>,
    pub(crate) active: bool,
}
type Mail = Arc<Mutex<Mailbox>>;
static BOXES: LazyLock<Mutex<HashMap<u64, Weak<Mutex<Mailbox>>>>> = LazyLock::new(Default::default);
pub(crate) fn attach(mail: &Mail, client: &Client, key: &str, owner: i32, character: i32) {
    let mut m = mail.lock().unwrap();
    if m.key == key {
        return;
    }
    m.key = key.into();
    m.owner = owner;
    m.character = character;
    drop(m);
    let mut map = BOXES.lock().unwrap();
    map.retain(|_, w| w.strong_count() > 0);
    map.insert(client.id(), Arc::downgrade(mail));
}
pub(crate) fn picked(client: &Client, item: &silkroad_game_base::Item) {
    use silkroad_data::itemdata::RefItemRarity;
    if matches!(item.reference.rarity, RefItemRarity::General) {
        return;
    }
    if let Some(mail) = inbox(client) {
        let mut m = mail.lock().unwrap();
        if !m.active {
            return;
        }
        let id = item.reference.common.ref_id;
        let amount = u32::from(item.stack_size()).max(1);
        if let Some(row) = m.rares.iter_mut().find(|r| r.0 == id) {
            row.2 = row.2.saturating_add(amount)
        } else {
            if m.rares.len() >= 32 {
                m.rares.pop_front();
            }
            m.rares.push_back((id, item.reference.common.id.to_string(), amount));
        }
    }
}
fn inbox(client: &Client) -> Option<Mail> {
    BOXES.lock().unwrap().get(&client.id())?.upgrade()
}
impl Mailbox {
    fn push(&mut self, channel: &str, from: &str, to: &str, text: &str) {
        if self.lines.len() >= 100 {
            self.lines.pop_front();
        }
        self.lines
            .push_back(json!([channel, from, to, text, chrono::Utc::now().timestamp_millis()]));
    }
}
pub(crate) fn record(client: &Client, channel: &str, from: &str, to: &str, text: &str) {
    if let Some(mail) = inbox(client) {
        mail.lock().unwrap().push(channel, from, to, text)
    }
}
pub(super) fn channel(t: ChatTarget) -> Option<&'static str> {
    Some(match t {
        ChatTarget::All => "All",
        ChatTarget::PrivateMessage => "Whisper",
        ChatTarget::Party => "Party",
        ChatTarget::Guild => "Guild",
        ChatTarget::Union => "Union",
        ChatTarget::Global => "Global",
        _ => return None,
    })
}
pub(super) fn response(client: &Client, who: &str, message: &ChatMessage, response: ChatMessageResponse) {
    if let Some(name) = channel(message.target).filter(|_| !message.message.starts_with('.')) {
        if matches!(response.result, ChatMessageResult::Success) {
            if let Some(text) = chat_line(&message.message) {
                record(client, name, who, message.recipient.as_deref().unwrap_or(""), &text)
            }
        } else {
            record(
                client,
                "Log",
                "",
                "",
                "Message refused. Check the channel, recipient and chat cooldown.",
            )
        }
    }
    client.send(response)
}
#[derive(serde::Deserialize)]
pub(crate) struct Request {
    owner: i32,
    character: i32,
    session: String,
    #[serde(default)]
    send: Option<SendLine>,
}
#[derive(serde::Deserialize)]
struct SendLine {
    channel: String,
    text: String,
    recipient: String,
    sequence: u64,
}
fn build(send: &SendLine) -> Option<ChatMessage> {
    let target = match send.channel.as_str() {
        "All" => ChatTarget::All,
        "Party" => ChatTarget::Party,
        "Guild" => ChatTarget::Guild,
        "Union" => ChatTarget::Union,
        "Whisper" => ChatTarget::PrivateMessage,
        "Global" => ChatTarget::Global,
        _ => return None,
    };
    let text = chat_line(&send.text)?;
    if text.trim_start().starts_with(['.', '/']) || (target == ChatTarget::Global && text.chars().count() > 100) {
        return None;
    }
    let recipient = if target == ChatTarget::PrivateMessage {
        let name = send.recipient.trim();
        if name.is_empty() || name.len() > 32 || name.chars().any(char::is_control) {
            return None;
        }
        Some(name.to_owned())
    } else {
        None
    };
    Some(ChatMessage {
        target,
        index: 0,
        contains_link: false,
        unknown: 0,
        recipient,
        message: text,
    })
}
pub(crate) async fn endpoint(
    axum::Json(req): axum::Json<Request>,
) -> Result<axum::Json<Value>, axum::http::StatusCode> {
    use axum::http::StatusCode as Code;
    let boxes: Vec<_> = BOXES.lock().unwrap().values().filter_map(Weak::upgrade).collect();
    for mail in boxes {
        let mut m = mail.lock().unwrap();
        if req.session.is_empty() || m.key != req.session || m.owner != req.owner || m.character != req.character {
            continue;
        }
        if let Some(line) = &req.send {
            let message = build(line).ok_or(Code::BAD_REQUEST)?;
            if m.pending.is_some()
                || line.sequence != m.last + 1
                || (message.target == ChatTarget::Global && m.scrolls == 0)
            {
                return Err(Code::CONFLICT);
            }
            m.last = line.sequence;
            m.pending = Some((Instant::now(), message));
        }
        return Ok(axum::Json(
            json!({"lines":m.lines,"sequence":m.last,"scrolls":m.scrolls,"pending":m.pending.is_some()}),
        ));
    }
    Err(Code::CONFLICT)
}
pub(crate) fn dispatch(
    players: Query<(
        Entity,
        &Client,
        &Player,
        &PlayerInventory,
        &crate::game::macro_settings::hunt::Run,
    )>,
    mut chat: MessageWriter<PlayerInputEvent<ChatMessage>>,
    mut uses: MessageWriter<PlayerInputEvent<ItemUseRequest>>,
    mut last: Local<Option<Instant>>,
) {
    if last.is_some_and(|t| t.elapsed() < Duration::from_millis(250)) {
        return;
    }
    *last = Some(Instant::now());
    for (e, client, p, bag, run) in &players {
        let Some(mail) = inbox(client) else { continue };
        if !Arc::ptr_eq(&mail, &run.mail) {
            continue;
        }
        let mut m = mail.lock().unwrap();
        let mut slot = None;
        m.scrolls = bag
            .items()
            .filter(|(s, i)| {
                matches!(s, MainInventorySlot::Bag(_))
                    && super::global_chat::is_scroll(i.reference.common.type_id)
                    && i.reference.common.service
            })
            .map(|(s, i)| {
                // Inventory iteration order is arbitrary. Spend ordinary scrolls first.
                let kind = i.reference.common.type_id;
                let candidate = (kind != super::global_chat::SCROLL, u8::from(s));
                if slot.is_none_or(|(key, _)| candidate < key) {
                    slot = Some((candidate, kind));
                }
                u32::from(i.stack_size())
            })
            .sum();
        let Some((queued, msg)) = m.pending.take() else {
            continue;
        };
        if queued.elapsed() > Duration::from_secs(3)
            || p.character.state != SpawningState::Finished
            || m.character != p.character.id as i32
            || m.owner != p.user.id
        {
            m.push("Log", "", "", "Chat unavailable while changing maps or sessions.");
        } else if msg.target == ChatTarget::Global {
            if let Some(((_, slot), kind)) = slot {
                uses.write(PlayerInputEvent::new(
                    e,
                    ItemUseRequest {
                        slot,
                        type_id: kind.to_packed_le_bytes(),
                        extra: GlobalChatText {
                            links: 0,
                            text: msg.message,
                        }
                        .encode(),
                    },
                ));
            } else {
                m.push("Log", "", "", "No Global scroll available.")
            }
        } else {
            chat.write(PlayerInputEvent::new(e, msg));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chat_cannot_issue_commands_or_forge_notices() {
        let mut line = SendLine {
            channel: "All".into(),
            text: " .admin".into(),
            recipient: String::new(),
            sequence: 1,
        };
        assert!(build(&line).is_none());
        line.text = "Hello".into();
        for c in ["Notice", "AllGm", "Log", "Whisper"] {
            line.channel = c.into();
            assert!(build(&line).is_none());
        }
        line.recipient = "Someone".into();
        assert_eq!(build(&line).unwrap().recipient.as_deref(), Some("Someone"));
    }
}
