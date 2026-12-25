//! Ordered native trade operations. The caller captures a current world view
//! and hands the final ticket to the paired writer. No optimistic completion.
use super::{actions::PeerChange, Exchanges, Phase, Settlement};
use bevy::prelude::Entity;
use silkroad_game_base::Inventory;
use silkroad_protocol::{
    exchange::*,
    inventory::{InventoryOperationError, InventoryOperationRequest, InventoryOperationResult},
    party::PartyInvitation,
};
use std::time::Duration;

// 00D3EC60 checks no distance: the client asks whomever it has selected. A
// shorter range than the selection refuses a trade the player can start.
const RANGE_SQUARED: f32 = crate::game::target::MAX_TARGET_DISTANCE;
// Local limit, not a constant recovered from the retail client.
const TIMEOUT: Duration = Duration::from_secs(30);
const BUSY: u16 = 0x181E;
const EXPIRED: u16 = 0x1826;
const MISSING: u16 = 0x1827;
const DECLINED: u16 = 0x1828;
const OTHER_JOB: u16 = 0x189E;
const ABORTED: u16 = 0x182B;
const CANCELLED: u16 = 0x182C;

pub(super) struct Trader<'a> {
    pub uid: u32,
    pub account: i32,
    pub accepts: bool,
    pub blocked: bool,
    pub side: Option<silkroad_protocol::world::JobType>,
    pub inventory: &'a Inventory,
    pub gold: u64,
}

pub(super) trait View {
    fn trader(&self, entity: Entity) -> Option<Trader<'_>>;
    fn visible(&self, viewer: Entity, uid: u32) -> Option<Entity>;
    fn distance_squared(&self, pair: [Entity; 2]) -> Option<f32>;
}

pub(crate) enum Command {
    Invite(u32),
    Answer(bool),
    Offer(InventoryOperationRequest),
    Confirm,
    Approve,
    Cancel,
}

pub(super) enum Response {
    Prompt(PartyInvitation),
    Invitation(ExchangeInviteResponse),
    Start(ExchangeStarted),
    Inventory(InventoryOperationResult),
    OwnerItems(ExchangeLocalItems),
    Peer(PeerChange),
    Confirm(ExchangeConfirmResponse),
    Confirmed(ExchangePeerConfirmed),
    Approve(ExchangeApproveResponse),
    Cancel(ExchangeCancelResponse),
    Cancelled(ExchangeCancelled),
}

type SendTo<'a> = dyn FnMut(Entity, Response) + 'a;

fn validate(view: &impl View, [a, b]: [Entity; 2]) -> Result<[Trader<'_>; 2], u16> {
    let left = view.trader(a).ok_or(MISSING)?;
    let right = view.trader(b).ok_or(MISSING)?;
    if a == b
        || left.account == right.account
        || left.uid == right.uid
        || view.visible(a, right.uid) != Some(b)
        || view.visible(b, left.uid) != Some(a)
        || !view
            .distance_squared([a, b])
            .is_some_and(|d| (0.0..=RANGE_SQUARED).contains(&d))
    {
        return Err(MISSING);
    }
    if left.blocked || right.blocked {
        return Err(BUSY);
    }
    // Players in different outfits, or with only one of them in an outfit.
    if left.side != right.side {
        return Err(OTHER_JOB);
    }
    if !right.accepts {
        return Err(DECLINED);
    }
    Ok([left, right])
}

fn denied(reason: u16) -> Response {
    Response::Invitation(ExchangeInviteResponse::Failure { reason })
}

fn cancelled(reason: u16) -> Response {
    Response::Cancelled(ExchangeCancelled { reason })
}

impl Exchanges {
    fn begin(&mut self, from: Entity, uid: u32, now: Duration, view: &impl View) -> Result<(Entity, u32), u16> {
        let to = view.visible(from, uid).ok_or(MISSING)?;
        let [sender, target] = validate(view, [from, to])?;
        if target.uid != uid {
            return Err(MISSING);
        }
        self.invite(from, to, now + TIMEOUT).map_err(|_| BUSY)?;
        Ok((to, sender.uid))
    }

    /// Call once before reading a frame's commands, even in an idle frame.
    /// After handoff only the persistence result may release the participants.
    pub(super) fn prune(&mut self, now: Duration, view: &impl View, send: &mut SendTo<'_>) {
        for [from, _] in self.expire(now) {
            send(from, denied(EXPIRED));
        }
        let closed: Vec<_> = self
            .sessions
            .iter()
            .filter_map(|(&from, session)| {
                if matches!(session.phase, Phase::Settling) {
                    return None;
                }
                let pair = [from, session.peer];
                validate(view, pair)
                    .err()
                    .map(|reason| (pair, matches!(session.phase, Phase::Pending(_)), reason))
            })
            .collect();
        for (pair, pending, reason) in closed {
            self.release(pair);
            if pending {
                send(pair[0], denied(reason));
            } else {
                for player in pair {
                    send(player, cancelled(ABORTED));
                }
            }
        }
    }

    /// All commands in one batch use the same view. A caller that mutates
    /// world state must prune again before dispatching further requests.
    pub(super) fn dispatch(
        &mut self,
        player: Entity,
        command: &Command,
        now: Duration,
        view: &impl View,
        send: &mut SendTo<'_>,
    ) -> Option<Settlement> {
        match command {
            Command::Invite(uid) => match self.begin(player, *uid, now, view) {
                Ok((to, inviter)) => {
                    tracing::info!(inviter, target = uid, "Trade invitation sent");
                    send(to, Response::Prompt(PartyInvitation::Exchange { inviter }));
                },
                Err(reason) => {
                    let inviter = view.trader(player).map(|trader| trader.uid);
                    tracing::info!(?inviter, target = uid, reason = %format_args!("{reason:#06x}"), "Trade invitation refused");
                    send(player, denied(reason));
                },
            },
            Command::Answer(accepted) => {
                if !self.has_prompt(player) {
                    return None;
                }
                let from = self.owner[&player];
                let pair = [from, player];
                let [sender, target] = match validate(view, pair) {
                    Ok(peers) => peers,
                    Err(reason) => {
                        self.release(pair);
                        send(from, denied(reason));
                        return None;
                    },
                };
                match self.answer(player, *accepted, now) {
                    Ok(true) => {
                        send(
                            from,
                            Response::Invitation(ExchangeInviteResponse::Success { peer: target.uid }),
                        );
                        send(player, Response::Start(ExchangeStarted { peer: sender.uid }));
                    },
                    Ok(false) => send(from, denied(DECLINED)),
                    Err(_) => {},
                }
            },
            Command::Cancel => {
                let waiting = self.has_prompt(player);
                match self.cancel(player) {
                    Ok([a, b]) => {
                        send(player, Response::Cancel(ExchangeCancelResponse::Success));
                        if waiting {
                            send(a, denied(DECLINED));
                        } else {
                            send(if player == a { b } else { a }, cancelled(CANCELLED));
                        }
                    },
                    Err(_) => send(
                        player,
                        Response::Cancel(ExchangeCancelResponse::Failure { reason: BUSY }),
                    ),
                }
            },
            Command::Offer(request) => {
                let result = view
                    .trader(player)
                    .ok_or(InventoryOperationError::Busy)
                    .and_then(|sender| self.offer_request(player, sender.uid, sender.inventory, sender.gold, request));
                match result {
                    Ok(accepted) => {
                        send(player, Response::Inventory(accepted.reply));
                        if let Some(items) = accepted.owner_items {
                            send(player, Response::OwnerItems(items));
                        }
                        send(accepted.peer, Response::Peer(accepted.change));
                    },
                    Err(error) => send(player, Response::Inventory(InventoryOperationResult::Failure(error))),
                }
            },
            Command::Confirm => {
                if self.confirm(player).is_ok() {
                    let from = self.owner[&player];
                    let peer = if player == from {
                        self.sessions[&from].peer
                    } else {
                        from
                    };
                    send(player, Response::Confirm(ExchangeConfirmResponse::Success));
                    send(peer, Response::Confirmed(ExchangePeerConfirmed));
                } else {
                    send(
                        player,
                        Response::Confirm(ExchangeConfirmResponse::Failure { reason: BUSY }),
                    );
                }
            },
            Command::Approve => match self.approve(player) {
                // The last acknowledgement must wait for durable settlement.
                Ok(Some(ticket)) => return Some(ticket),
                Ok(None) => send(player, Response::Approve(ExchangeApproveResponse::Success)),
                Err(_) => send(
                    player,
                    Response::Approve(ExchangeApproveResponse::Failure { reason: BUSY }),
                ),
            },
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::prelude::World;
    use Command::*;
    use Response as Out;

    struct Pair {
        players: [Entity; 2],
        enabled: bool,
        account: i32,
        blocked: bool,
        online: bool,
        mutual: bool,
        distance: f32,
        bag: Inventory,
    }

    impl Pair {
        fn new() -> Self {
            let mut world = World::new();
            Self {
                players: std::array::from_fn(|_| world.spawn_empty().id()),
                enabled: true,
                account: 2,
                blocked: false,
                online: true,
                mutual: true,
                distance: RANGE_SQUARED,
                bag: Inventory::new(18),
            }
        }

        fn step(
            &self,
            trades: &mut Exchanges,
            side: usize,
            command: Command,
        ) -> (Vec<(Entity, Out)>, Option<Settlement>) {
            let mut sent = vec![];
            let mut send = |e, packet| sent.push((e, packet));
            trades.prune(Duration::ZERO, self, &mut send);
            let ticket = trades.dispatch(self.players[side], &command, Duration::ZERO, self, &mut send);
            (sent, ticket)
        }
    }

    impl View for Pair {
        fn trader(&self, entity: Entity) -> Option<Trader<'_>> {
            let [a, b] = self.players;
            (entity == a || (self.online && entity == b)).then_some(Trader {
                uid: if entity == a { 101 } else { 102 },
                account: if entity == a { 1 } else { self.account },
                accepts: self.enabled,
                blocked: self.blocked,
                side: None,
                inventory: &self.bag,
                gold: 60,
            })
        }
        fn visible(&self, viewer: Entity, uid: u32) -> Option<Entity> {
            let [a, b] = self.players;
            match uid {
                102 if viewer == a => Some(b),
                101 if viewer == b && self.mutual => Some(a),
                _ => None,
            }
        }
        fn distance_squared(&self, _: [Entity; 2]) -> Option<f32> {
            Some(self.distance)
        }
    }

    #[test]
    fn a_player_at_fourteen_metres_can_be_invited() {
        let pair = Pair { distance: 139.0 * 139.0, ..Pair::new() };
        let (sent, _) = pair.step(&mut Exchanges::default(), 0, Invite(102));
        assert!(matches!(sent.as_slice(), [(to, Out::Prompt(PartyInvitation::Exchange { inviter: 101 }))] if *to == pair.players[1]));
    }

    #[test]
    fn invalid_invitations_do_not_reserve_either_player() {
        for (pair, reason) in [
            (
                Pair {
                    enabled: false,
                    ..Pair::new()
                },
                DECLINED,
            ),
            (
                Pair {
                    account: 1,
                    ..Pair::new()
                },
                MISSING,
            ),
            (
                Pair {
                    blocked: true,
                    ..Pair::new()
                },
                BUSY,
            ),
            (
                Pair {
                    online: false,
                    ..Pair::new()
                },
                MISSING,
            ),
            (
                Pair {
                    mutual: false,
                    ..Pair::new()
                },
                MISSING,
            ),
            (
                Pair {
                    distance: RANGE_SQUARED + 1.,
                    ..Pair::new()
                },
                MISSING,
            ),
            (
                Pair {
                    distance: f32::NAN,
                    ..Pair::new()
                },
                MISSING,
            ),
        ] {
            let mut trades = Exchanges::default();
            let (sent, _) = pair.step(&mut trades, 0, Invite(102));
            assert!(
                matches!(sent.as_slice(), [(e, Out::Invitation(ExchangeInviteResponse::Failure { reason: r }))] if *e == pair.players[0] && reason == *r)
            );
            assert!(trades.owner.is_empty());
        }
    }

    #[test]
    fn decline_timeout_disconnect_and_cancel_release_both_sides() {
        let mut pair = Pair::new();
        let [a, b] = pair.players;
        let mut trades = Exchanges::default();
        pair.step(&mut trades, 0, Invite(102));
        assert!(pair.step(&mut trades, 0, Answer(true)).0.is_empty());
        let (sent, _) = pair.step(&mut trades, 1, Answer(false));
        assert!(
            matches!(sent.as_slice(), [(e, Out::Invitation(ExchangeInviteResponse::Failure { reason: DECLINED }))] if *e == a)
        );
        assert!(trades.owner.is_empty());

        pair.step(&mut trades, 0, Invite(102));
        let mut sent = vec![];
        trades.prune(TIMEOUT, &pair, &mut |e, packet| sent.push((e, packet)));
        assert!(
            matches!(sent.as_slice(), [(e, Out::Invitation(ExchangeInviteResponse::Failure { reason: EXPIRED }))] if *e == a)
        );
        assert!(pair.step(&mut trades, 1, Answer(true)).0.is_empty());

        pair.step(&mut trades, 0, Invite(102));
        pair.step(&mut trades, 1, Answer(true));
        let (sent, _) = pair.step(&mut trades, 1, Cancel);
        assert!(
            matches!(sent.as_slice(), [(s, Out::Cancel(ExchangeCancelResponse::Success)), (p, Out::Cancelled(ExchangeCancelled { reason: CANCELLED }))] if *s == b && *p == a)
        );
        assert!(trades.owner.is_empty());

        pair.step(&mut trades, 0, Invite(102));
        pair.step(&mut trades, 1, Answer(true));
        pair.step(
            &mut trades,
            0,
            Offer(InventoryOperationRequest::OfferGold { amount: 17 }),
        );
        pair.step(&mut trades, 1, Confirm);
        pair.online = false;
        let mut sent = vec![];
        trades.prune(Duration::ZERO, &pair, &mut |e, packet| sent.push((e, packet)));
        assert!(matches!(sent.first(), Some((e, Out::Cancelled(ExchangeCancelled { reason: ABORTED }))) if *e == a));
        assert!(trades.owner.is_empty());
        assert!(trades.sessions.is_empty());
    }

    #[test]
    fn withdrawal_beats_a_queued_answer_and_a_second_prompt_requires_a_fresh_reply() {
        let mut pair = Pair::new();
        let [sender, target] = pair.players;
        let mut trades = Exchanges::default();
        pair.step(&mut trades, 0, Invite(102));
        pair.enabled = false;
        let (out, _) = pair.step(&mut trades, 1, Answer(true));
        assert!(matches!(out.as_slice(),
            [(who, Out::Invitation(ExchangeInviteResponse::Failure { reason: DECLINED }))] if *who == sender));
        assert!(!trades.busy(sender) && !trades.busy(target));
        pair.enabled = true;
        // Replies routed at the start of the frame run before invitations.
        assert!(pair.step(&mut trades, 1, Answer(true)).0.is_empty());
        pair.step(&mut trades, 0, Invite(102));
        assert!(trades.has_prompt(target) && !trades.holds_inventory(target));
        pair.step(&mut trades, 1, Answer(true));
        assert!(trades.holds_inventory(target));
        pair.enabled = false;
        let (out, _) = pair.step(&mut trades, 0, Confirm);
        assert!(matches!(out.as_slice(), [
            (a, Out::Cancelled(ExchangeCancelled { reason: ABORTED })),
            (b, Out::Cancelled(ExchangeCancelled { reason: ABORTED })),
            (_, Out::Confirm(ExchangeConfirmResponse::Failure { .. })),
        ] if *a == sender && *b == target));
        assert!(trades.owner.is_empty());
    }

    #[test]
    fn ordered_messages_reconfirm_changed_terms_and_defer_final_acknowledgement() {
        let mut pair = Pair::new();
        let [a, b] = pair.players;
        let mut trades = Exchanges::default();
        let (sent, _) = pair.step(&mut trades, 0, Invite(102));
        assert!(matches!(sent.as_slice(), [(e, Out::Prompt(PartyInvitation::Exchange { inviter: 101 }))] if *e == b));
        let (sent, _) = pair.step(&mut trades, 1, Answer(true));
        assert!(
            matches!(sent.as_slice(), [(s, Out::Invitation(ExchangeInviteResponse::Success { peer: 102 })), (p, Out::Start(ExchangeStarted { peer: 101 }))] if *s == a && *p == b)
        );
        let offer = |amount| Offer(InventoryOperationRequest::OfferGold { amount });
        let (sent, _) = pair.step(&mut trades, 0, offer(17));
        assert!(
            matches!(sent.as_slice(), [(s, Out::Inventory(InventoryOperationResult::Success(_))), (p, Out::Peer(PeerChange::Update(ExchangePeerUpdate::Gold { amount: 17 })))] if *s == a && *p == b)
        );
        let (sent, _) = pair.step(&mut trades, 1, Confirm);
        assert!(
            matches!(sent.as_slice(), [(s, Out::Confirm(ExchangeConfirmResponse::Success)), (p, Out::Confirmed(_))] if *s == b && *p == a)
        );
        pair.step(&mut trades, 0, Confirm);
        pair.step(&mut trades, 1, Approve);
        pair.step(&mut trades, 0, offer(18));
        assert!(matches!(
            pair.step(&mut trades, 0, Approve).0.as_slice(),
            [(_, Out::Approve(ExchangeApproveResponse::Failure { .. }))]
        ));
        pair.step(&mut trades, 0, Confirm);
        pair.step(&mut trades, 1, Confirm);
        assert!(matches!(
            pair.step(&mut trades, 0, Approve).0.as_slice(),
            [(_, Out::Approve(ExchangeApproveResponse::Success))]
        ));
        let (sent, ticket) = pair.step(&mut trades, 1, Approve);
        assert!(sent.is_empty());
        let ticket = ticket.unwrap();
        assert_eq!(ticket.offers[0].gold, 18);
        assert!(pair.step(&mut trades, 1, Approve).1.is_none());
        pair.online = false;
        assert!(matches!(
            pair.step(&mut trades, 0, Cancel).0.as_slice(),
            [(_, Out::Cancel(ExchangeCancelResponse::Failure { .. }))]
        ));
        assert!(trades.busy(a) && trades.busy(b));
        trades.finish(ticket);
        assert!(trades.owner.is_empty());
    }
}
