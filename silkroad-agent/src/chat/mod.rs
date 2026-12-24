mod academy;
pub(crate) mod honor;
pub(crate) mod native_academy;
mod system;
mod mail;
mod attachment;
mod limits;
#[cfg(test)]
mod fixture;
pub(crate) mod guild;

use crate::chat::system::{handle_chat, handle_gm_commands};
use bevy::prelude::*;

pub(crate) struct ChatPlugin;

impl Plugin for ChatPlugin {
    fn build(&self, app: &mut App) {
        if std::env::var("SILKROAD_LOCAL_ACADEMY").as_deref() == Ok("1")
            && std::env::var("SILKROAD_LOCAL_HONOR_TEST").as_deref() == Ok("1")
        {
            app.add_systems(Update, honor::sync.after(academy::handle));
        }
        app.add_message::<academy::GraduationXp>().init_resource::<academy::Known>().init_resource::<academy::Directory>().add_systems(Update, (native_academy::deliver, academy::handle, academy::grant_xp).chain().before(handle_chat));
        app.init_resource::<guild::Directory>().init_resource::<guild::Queue>().init_resource::<attachment::Pending>().add_systems(Update, (attachment::handle, mail::handle, handle_chat, handle_gm_commands, guild::handle.after(crate::game::party::invitations)));
    }
}
