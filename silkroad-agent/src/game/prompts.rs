//! A 3080 reply has no invitation identifier. Route it once, from the state
//! at the start of the frame, before an Update system can open a new prompt.
use super::{exchange::Exchanges, party::Parties, revival::Offers};
use crate::{chat::guild::Directory, input::PlayerInputEvent};
use bevy::prelude::*;
use silkroad_protocol::party::InvitationAnswer;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Owner {
    Party,
    Guild,
    Revival,
    Exchange,
}

#[derive(Message)]
pub(crate) struct Reply {
    pub player: Entity,
    pub owner: Owner,
    pub input: InvitationAnswer,
}

fn unique(active: [bool; 4]) -> Option<Owner> {
    let mut owners = [Owner::Party, Owner::Guild, Owner::Revival, Owner::Exchange]
        .into_iter()
        .zip(active)
        .filter_map(|(owner, enabled)| enabled.then_some(owner));
    let one = owners.next()?;
    owners.next().is_none().then_some(one)
}

pub(super) fn route(
    mut answers: MessageReader<PlayerInputEvent<InvitationAnswer>>,
    mut replies: MessageWriter<Reply>,
    parties: Res<Parties>,
    guilds: Res<Directory>,
    offers: Res<Offers>,
    exchanges: Res<Exchanges>,
    time: Res<Time>,
) {
    let mut handled = HashSet::new();
    for answer in answers.read() {
        let player = answer.player;
        if !handled.insert(player) {
            continue;
        }
        let Some(owner) = unique([
            parties.has_prompt(player),
            guilds.has_prompt(player),
            offers.has_prompt(player, time.elapsed()),
            exchanges.has_prompt(player),
        ]) else {
            continue;
        };
        replies.write(Reply {
            player,
            owner,
            input: answer.input,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn ambiguity_and_unsolicited_answers_have_no_owner() {
        for mask in 0..16usize {
            let active = std::array::from_fn(|i| mask & (1 << i) != 0);
            let expected = match mask {
                1 => Some(Owner::Party),
                2 => Some(Owner::Guild),
                4 => Some(Owner::Revival),
                8 => Some(Owner::Exchange),
                _ => None,
            };
            assert_eq!(unique(active), expected);
        }
    }

    #[test]
    fn one_incoming_answer_per_recipient_and_never_for_the_sender() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<Parties>()
            .init_resource::<Directory>()
            .init_resource::<Offers>()
            .init_resource::<Exchanges>()
            .add_message::<PlayerInputEvent<InvitationAnswer>>()
            .add_message::<Reply>()
            .add_systems(PreUpdate, route);
        let world = app.world_mut();
        let [a, b, c, d] = std::array::from_fn(|_| world.spawn_empty().id());
        let mut trades = world.resource_mut::<Exchanges>();
        for (sender, recipient) in [(a, b), (c, d)] {
            trades.invite(sender, recipient, Duration::from_secs(30)).unwrap();
        }
        for (player, answer) in [(a, 1), (b, 0), (b, 1), (d, 1)] {
            world.write_message(PlayerInputEvent::new(player, InvitationAnswer::Accept { answer }));
        }
        app.update();
        let replies: Vec<_> = app.world_mut().resource_mut::<Messages<Reply>>().drain().collect();
        assert_eq!(replies.len(), 2);
        assert!(replies.iter().all(|r| r.owner == Owner::Exchange));
        assert_eq!(replies[0].player, b);
        assert!(matches!(replies[0].input, InvitationAnswer::Accept { answer: 0 }));
        assert_eq!(replies[1].player, d);
        app.world_mut()
            .resource_mut::<Exchanges>()
            .answer(d, true, Duration::ZERO)
            .unwrap();
        app.world_mut()
            .write_message(PlayerInputEvent::new(d, InvitationAnswer::Accept { answer: 1 }));
        app.update();
        assert!(app.world().resource::<Messages<Reply>>().is_empty());
    }
}
