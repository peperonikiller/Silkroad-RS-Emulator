//! The client gets no message when a question expires, so its dialog may still
//! be on the screen. An answer names no question. A yes to the old dialog would
//! count for a war question that comes soon after.
use super::*;

/// Local choice: how long an old dialog keeps war questions away.
pub(super) const QUIET: Duration = Duration::from_secs(60);

#[derive(Resource, Default)]
pub(super) struct Unanswered {
    /// Players with a question at the last look, and whether they answered.
    open: HashMap<Entity, bool>,
    /// Until when the dialog of an expired question may still be open.
    stale: HashMap<Entity, Duration>,
}

impl Unanswered {
    /// `open` counts too, because a question can expire after the last look.
    pub(super) fn blocks(&self, player: Entity, now: Duration) -> bool {
        self.open.get(&player) == Some(&false) || self.stale.get(&player).is_some_and(|until| now < *until)
    }
}

/// Looks at the questions of all systems once in each frame, before `answers`
/// and `declare`. An answer is dealt with in the frame in which it arrives.
pub(super) fn watch(
    mut replies: MessageReader<Reply>,
    mut unanswered: ResMut<Unanswered>,
    directory: Res<Directory>,
    prompts: Prompts,
    players: Query<Entity, With<Player>>,
) {
    let now = prompts.now();
    let answered: HashSet<_> = replies.read().map(|reply| reply.player).collect();
    let Unanswered { open, stale } = &mut *unanswered;
    let asked = players.iter().filter(|player| prompts.asked(&directory, *player));
    let before = std::mem::replace(open, asked.map(|player| (player, answered.contains(&player))).collect());
    for (player, had_answered) in before {
        if !had_answered && !answered.contains(&player) && !open.contains_key(&player) {
            stale.insert(player, now + QUIET);
        }
    }
    stale.retain(|player, until| now < *until && players.contains(*player));
}
