pub(crate) mod web;
mod system;
mod channels;
pub(crate) mod global_chat;
mod mail;
pub(crate) mod staff;
mod attachment;
pub(crate) mod limits;
pub(crate) mod links;
#[cfg(test)]
pub(crate) mod fixture;
pub(crate) mod guild;
pub(crate) mod guild_extras;
pub(crate) mod guild_wars;
pub(crate) mod guild_crests;

use crate::chat::system::{handle_chat, handle_gm_commands};
use bevy::prelude::*;

pub(crate) struct ChatPlugin;

/// Only the handler of chat lines, for tests of other modules.
#[cfg(test)]
pub(crate) fn install_for_test(app: &mut App) {
    app.add_systems(Update, handle_chat);
}

impl Plugin for ChatPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, crate::game::quest::staff_quests.after(handle_gm_commands)
            .before(crate::game::quest::abandon).run_if(on_message::<staff::Order>));
        guild_extras::install(app);
        guild_wars::install(app);
        guild_crests::install(app);
        links::install(app);
        global_chat::install(app);
        app.add_systems(Update,web::dispatch.before(handle_chat).before(global_chat::use_scroll));
        app.add_message::<staff::Order>().init_resource::<guild::Directory>().init_resource::<guild::Queue>().init_resource::<attachment::Pending>().add_systems(Update, (attachment::handle, mail::handle, handle_chat, (handle_gm_commands, staff::carry_out).chain(), guild::handle.after(crate::game::party::invitations).after(crate::game::union::Invitations)));
    }
}
