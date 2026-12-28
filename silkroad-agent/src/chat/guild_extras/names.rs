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
    /// Crest numbers of the guild and the alliance.
    crests: (u32, u32),
    role: u8,
}

impl Plate {
    fn packet(&self, uid: u32) -> GuildPlate {
        GuildPlate::new(uid, self.guild, self.name.clone(), self.title.clone(), self.alliance)
            .with_crests(self.crests.0, self.crests.1)
            .with_role(self.role)
    }

    /// The tail of the spawn message. Its text is the title. The guild name has
    /// a field of its own in front of it.
    pub(crate) fn information(&self) -> GuildInformation {
        let (guild, alliance) = self.crests;
        GuildInformation::new(self.guild, self.title.clone(), guild, self.alliance, alliance, 0).with_role(self.role)
    }
}

/// What the clients were told. Stays empty while the switch is off.
#[derive(Resource, Default)]
pub(crate) struct Plates {
    pub(super) shown: HashMap<Entity, Plate>,
    sent_to_owner: HashMap<Entity, Plate>,
    enabled: bool,
}

impl Plates {
    /// The two guild fields of a spawn message. Reader 00A114E0 takes the guild
    /// name first and the title after the ID. While the switch is off this stays
    /// as it was, with the name in place of the title, because the Rust client
    /// shows guild names from there.
    pub(crate) fn spawn_fields(&self, entity: Entity, guild: Option<&(u32, String)>) -> (String, GuildInformation) {
        if let Some(plate) = self.shown.get(&entity) {
            return (plate.name.clone(), plate.information());
        }
        match guild {
            Some((id, name)) if self.enabled => (name.clone(), GuildInformation::new(*id, String::new(), 0, 0, 0, 0)),
            Some((id, name)) => (String::new(), GuildInformation::new(*id, name.clone(), 0, 0, 0, 0)),
            None => (String::new(), GuildInformation::default()),
        }
    }
}

#[test]
fn spawn_messages_only_change_when_the_switch_is_on() {
    let entity = Entity::from_raw_u32(1).unwrap();
    let guild = (7, "Guild".to_owned());
    let mut plates = Plates::default();
    let old = GuildInformation::new(7, "Guild".into(), 0, 0, 0, 0);
    assert_eq!(plates.spawn_fields(entity, Some(&guild)), (String::new(), old));
    plates.enabled = true;
    let untitled = GuildInformation::new(7, String::new(), 0, 0, 0, 0);
    assert_eq!(plates.spawn_fields(entity, Some(&guild)), ("Guild".to_owned(), untitled));
    let plate = Plate { guild: 7, name: "Guild".into(), title: "Scout".into(), alliance: 3, crests: (6, 0), role: 2 };
    let packet = plate.packet(123);
    assert_eq!((packet.uid, packet.guild, packet.role()), (123, 7, 2));
    assert_eq!((packet.name.as_str(), packet.title.as_str()), ("Guild", "Scout"));
    plates.shown.insert(entity, plate.clone());
    assert_eq!(plates.spawn_fields(entity, Some(&guild)), ("Guild".to_owned(), plate.information()));
    assert_eq!(plates.spawn_fields(entity, None).0, "Guild");
}

type Seen = (Without<Invisible>, Without<Recovery>);

pub(super) fn refresh(
    directory: Res<Directory>,
    queue: Res<Queue>,
    mut plates: ResMut<Plates>,
    owners: Query<&Player>,
    models: Query<&GameEntity, Seen>,
    sides: crate::game::jobs::Sides,
    viewers: Query<(Entity, &Client, &Visibility), Without<Recovery>>,
) {
    plates.enabled = true;
    let mut changed = Vec::new();
    plates.shown.retain(|entity, _| {
        let member = directory.0.contains_key(entity);
        if !member {
            changed.push((*entity, None, false));
        }
        member
    });
    for (&entity, (guild, name)) in &directory.0 {
        let Ok(player) = owners.get(entity) else { continue };
        if name.is_empty() {
            continue;
        }
        let sheet = queue.sheet(entity).filter(|sheet| sheet.guild == *guild);
        let person = sheet.and_then(|sheet| sheet.people.get(&player.character.id));
        let (title, role) = person.map_or(("", 0), |person| (&*person.title, person.role));
        let alliance = sheet.and_then(|sheet| sheet.alliance.as_ref());
        let crests = (sheet.map_or(0, |sheet| sheet.crest), alliance.map_or(0, |alliance| alliance.emblem));
        let alliance = alliance.map_or(0, |alliance| alliance.id);
        let before = plates.shown.get(&entity);
        let ended = before.is_some_and(|plate| {
            !plate.title.is_empty() && title.is_empty() || plate.role != 0 && role == 0
        });
        let same = before.is_some_and(|plate| {
            plate.guild == *guild
                && plate.name == *name
                && plate.title == title
                && plate.alliance == alliance
                && plate.crests == crests
                && plate.role == role
        });
        if !same {
            let plate = Plate { guild: *guild, name: name.clone(), title: title.into(), alliance, crests, role };
            plates.shown.insert(entity, plate.clone());
            changed.push((entity, Some(plate), ended));
        }
    }
    // Native clients get their own nickname and role in the guild roster.
    // Local guild subscribers use a reduced roster and never see their own
    // spawn. Sync their plate independently, including late subscriptions.
    plates.sent_to_owner.retain(|&entity, _| queue.is_local(entity) && viewers.contains(entity));
    for (entity, client, _) in &viewers {
        if !queue.is_local(entity) {
            continue;
        }
        let Ok(model) = models.get(entity) else { continue };
        let next = plates.shown.get(&entity).filter(|_| !sides.dressed(entity));
        if next == plates.sent_to_owner.get(&entity) {
            continue;
        }
        if let Some(plate) = next.cloned() {
            client.send(plate.packet(model.unique_id));
            plates.sent_to_owner.insert(entity, plate);
        } else {
            client.send(GuildPlateGone { uid: model.unique_id });
            plates.sent_to_owner.remove(&entity);
        }
    }
    for (entity, plate, ended) in changed {
        // A job outfit hides the guild. Without it the character appears anew.
        if sides.dressed(entity) {
            continue;
        }
        let Ok(model) = models.get(entity) else { continue };
        for (viewer, client, view) in &viewers {
            // The client crashes on a character that it has not been shown.
            // One that was added in this frame still gets its spawn message.
            let shown = view.entities_in_radius.iter().any(|other| other.0 == entity)
                && !view.added_entities.iter().any(|other| other.0 == entity);
            // The roster names the own guild, but nothing in it takes the name
            // from above a character that left. 3100 finds the own one too.
            // The roster also skips an empty title and role 0 (00DC7CB0), so a
            // title that ended stays until 30FF writes both.
            let own_loss = viewer == entity && (plate.is_none() || ended) && !queue.is_local(entity);
            if !own_loss && (viewer == entity || !shown) {
                continue;
            }
            match &plate {
                Some(plate) => client.send(plate.packet(model.unique_id)),
                None => client.send(GuildPlateGone { uid: model.unique_id }),
            }
        }
    }
}
