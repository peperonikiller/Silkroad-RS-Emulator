//! The guild name above other characters. The spawn message carries it for a
//! character that comes into view. This keeps characters in view up to date.
use super::super::guild::{Directory, Queue};
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::visibility::{Invisible, Visibility};
use crate::comp::GameEntity;
use crate::game::recovery::Recovery;
use bevy::prelude::*;
use silkroad_protocol::community::GuildInformation;
use silkroad_protocol::guild_events::{GuildPlate, GuildPlateGone};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Plate {
    guild: u32,
    pub(crate) name: String,
    title: String,
    /// The client keeps one object per guild, so 0 would also clear the
    /// alliance in the guild window of an ally.
    alliance: u32,
}

impl Plate {
    /// The tail of the spawn message. Its text is the title. The guild name has
    /// a field of its own in front of it.
    pub(crate) fn information(&self) -> GuildInformation {
        GuildInformation::new(self.guild, self.title.clone(), 0, self.alliance, 0, 0)
    }
}

/// What the clients were told. Stays empty while the switch is off.
#[derive(Resource, Default)]
pub(crate) struct Plates(pub(crate) HashMap<Entity, Plate>);

type Seen = (Without<Invisible>, Without<Recovery>);

pub(super) fn refresh(
    directory: Res<Directory>,
    queue: Res<Queue>,
    mut plates: ResMut<Plates>,
    owners: Query<&Player>,
    models: Query<&GameEntity, Seen>,
    viewers: Query<(Entity, &Client, &Visibility), Without<Recovery>>,
) {
    let mut changed = Vec::new();
    plates.0.retain(|entity, _| {
        let member = directory.0.contains_key(entity);
        if !member {
            changed.push((*entity, None));
        }
        member
    });
    for (&entity, (guild, name)) in &directory.0 {
        let Ok(player) = owners.get(entity) else { continue };
        if name.is_empty() {
            continue;
        }
        let sheet = queue.sheet(entity).filter(|sheet| sheet.guild == *guild);
        let title = sheet.and_then(|sheet| sheet.people.get(&player.character.id)).map_or("", |person| &person.title);
        let alliance = sheet.and_then(|sheet| sheet.alliance.as_ref()).map_or(0, |alliance| alliance.id);
        let same = plates.0.get(&entity).is_some_and(|plate| {
            plate.guild == *guild && plate.name == *name && plate.title == title && plate.alliance == alliance
        });
        if !same {
            let plate = Plate { guild: *guild, name: name.clone(), title: title.into(), alliance };
            plates.0.insert(entity, plate.clone());
            changed.push((entity, Some(plate)));
        }
    }
    for (entity, plate) in changed {
        let Ok(model) = models.get(entity) else { continue };
        for (viewer, client, view) in &viewers {
            // The client crashes on a character that it has not been shown.
            // One that was added in this frame still gets its spawn message.
            let shown = view.entities_in_radius.iter().any(|other| other.0 == entity)
                && !view.added_entities.iter().any(|other| other.0 == entity);
            if viewer == entity || !shown {
                continue;
            }
            match &plate {
                Some(plate) => client.send(GuildPlate::new(
                    model.unique_id,
                    plate.guild,
                    plate.name.clone(),
                    plate.title.clone(),
                    plate.alliance,
                )),
                None => client.send(GuildPlateGone { uid: model.unique_id }),
            }
        }
    }
}
