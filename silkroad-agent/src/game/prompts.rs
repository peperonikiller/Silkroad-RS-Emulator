//! A 3080 reply has no invitation identifier. Route it once, from the state
//! at the start of the frame, before an Update system can open a new prompt.
use super::{academy::Academies, exchange::Exchanges, party::Parties, revival::Offers, union::Unions};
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
    Union,
    Academy,
}

#[derive(Message)]
pub(crate) struct Reply {
    pub player: Entity,
    pub owner: Owner,
    pub input: InvitationAnswer,
}

fn unique(active: [bool; 6]) -> Option<Owner> {
    let mut owners = [Owner::Party, Owner::Guild, Owner::Revival, Owner::Exchange, Owner::Union, Owner::Academy]
        .into_iter()
        .zip(active)
        .filter_map(|(owner, enabled)| enabled.then_some(owner));
    let one = owners.next()?;
    owners.next().is_none().then_some(one)
}

pub(super) fn install(app: &mut App) {
    app.add_message::<Reply>()
        .add_systems(PreUpdate, (super::social::trade_preferences, route).chain());
}

pub(super) fn route(
    mut answers: MessageReader<PlayerInputEvent<InvitationAnswer>>,
    mut replies: MessageWriter<Reply>,
    parties: Res<Parties>,
    guilds: Res<Directory>,
    offers: Res<Offers>,
    exchanges: Res<Exchanges>,
    unions: Res<Unions>,
    academies: Res<Academies>,
    time: Res<Time>,
) {
    let mut handled = HashSet::new();
    for answer in answers.read() {
        let player = answer.player;
        if !handled.insert(player) {
            continue;
        }
        let Some(owner) = unique([
            parties.owns_prompt(player),
            guilds.has_prompt(player),
            offers.has_prompt(player, time.elapsed()),
            exchanges.has_prompt(player),
            unions.has_prompt(player),
            academies.has_prompt(player),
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
        for mask in 0..64usize {
            let active = std::array::from_fn(|i| mask & (1 << i) != 0);
            let expected = match mask {
                1 => Some(Owner::Party),
                2 => Some(Owner::Guild),
                4 => Some(Owner::Revival),
                8 => Some(Owner::Exchange),
                16 => Some(Owner::Union),
                32 => Some(Owner::Academy),
                _ => None,
            };
            assert_eq!(unique(active), expected);
        }
    }

    #[test]
    fn the_exchange_route_sees_the_latest_preference_in_the_same_frame() {
        use crate::comp::player::Player;
        use crate::game::social::Preferences;
        use silkroad_agent_persistence::ServerUser;
        use silkroad_game_base::{Character, Race, SpawningState, Stats};
        use silkroad_protocol::inventory::TradesAllowedResponse::{self, Allowed, Disallowed};

        #[derive(Resource, Default)]
        struct Seen(Vec<bool>);

        fn observe(players: Query<&Player>, mut seen: ResMut<Seen>) {
            seen.0.push(players.single().unwrap().preferences.accepts_trades());
        }

        let mut app = App::new();
        install(&mut app);
        app.init_resource::<Time>()
            .init_resource::<Parties>()
            .init_resource::<Directory>()
            .init_resource::<Offers>()
            .init_resource::<Exchanges>()
            .init_resource::<Unions>()
            .init_resource::<Academies>()
            .init_resource::<Seen>()
            .add_message::<PlayerInputEvent<InvitationAnswer>>()
            .add_message::<PlayerInputEvent<TradesAllowedResponse>>()
            .add_systems(PreUpdate, observe.after(route));
        let player = app
            .world_mut()
            .spawn(Player {
                preferences: Preferences::new(0),
                timers: default(),
                user: ServerUser {
                    id: 1,
                    username: "recipient".into(),
                    permissions: default(),
                    job: 0,
                    premium_type: 0,
                    premium_end: None,
                },
                character: Character {
                    id: 1,
                    name: "recipient".into(),
                    race: Race::Chinese,
                    scale: 0,
                    level: 1,
                    max_level: 1,
                    exp: 0,
                    sp: 0,
                    sp_exp: 0,
                    stats: Stats::new_preallocated(20, 20),
                    stat_points: 0,
                    current_hp: 1,
                    current_mp: 1,
                    berserk_points: 0,
                    gold: 0,
                    beginner_mark: false,
                    gm: false,
                    state: SpawningState::Finished,
                    masteries: vec![],
                    skills: vec![],
                },
                return_teleport_id: None,
                reverse: Default::default(),
            })
            .id();
        app.update();
        for batch in [
            vec![Allowed],
            vec![Disallowed],
            vec![Allowed, Disallowed],
            vec![Disallowed, Allowed],
        ] {
            for reply in batch {
                app.world_mut().write_message(PlayerInputEvent::new(player, reply));
            }
            app.update();
        }
        assert_eq!(app.world().resource::<Seen>().0, [false, true, false, false, true]);
    }

    #[test]
    fn one_incoming_answer_per_recipient_and_never_for_the_sender() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<Parties>()
            .init_resource::<Directory>()
            .init_resource::<Offers>()
            .init_resource::<Exchanges>()
            .init_resource::<Unions>()
            .init_resource::<Academies>()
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
