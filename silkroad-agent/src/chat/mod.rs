mod system;
mod mail;
mod attachment;
mod limits;
#[cfg(test)]
pub(crate) mod fixture;
pub(crate) mod guild;

use crate::chat::system::{handle_chat, handle_gm_commands};
use bevy::prelude::*;

pub(crate) struct ChatPlugin;

impl Plugin for ChatPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<guild::Directory>().init_resource::<guild::Queue>().init_resource::<attachment::Pending>().add_systems(Update, (attachment::handle, mail::handle, handle_chat, handle_gm_commands, guild::handle.after(crate::game::party::invitations).after(crate::game::union::Invitations)));
    }
}
