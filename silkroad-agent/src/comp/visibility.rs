use crate::comp::EntityReference;
use bevy::prelude::*;
use std::collections::HashSet;

#[derive(Component)]
pub struct Visibility {
    pub visibility_radius: f32,
    pub entities_in_radius: HashSet<EntityReference>,
    pub added_entities: Vec<EntityReference>,
    pub removed_entities: Vec<EntityReference>,
    /// Tokens of the buffs that this client got in this frame outside the
    /// queued updates: in a spawn message or in the list after loading.
    pub announced_buffs: HashSet<u32>,
    /// In view, but this client never got their spawn. It must not get a despawn either.
    pub unannounced: HashSet<EntityReference>,
    /// IDs retired for this viewer before the queued combat messages in this frame.
    pub retired: HashSet<u32>,
}

impl Visibility {
    /// For everybody who moves. `synchronize_updates` sends nothing about somebody without a view
    /// of their own, not even that they walk.
    pub(crate) fn of_a_body() -> Self {
        Self::with_radius(500.)
    }

    pub fn with_radius(radius: f32) -> Self {
        Visibility {
            visibility_radius: radius,
            entities_in_radius: HashSet::new(),
            added_entities: vec![],
            removed_entities: vec![],
            announced_buffs: HashSet::new(),
            unannounced: HashSet::new(),
            retired: HashSet::new(),
        }
    }
}

#[derive(Component, Default)]
pub struct Invisible {
    by_command: bool,
}

impl Invisible {
    pub fn from_command() -> Self {
        Invisible { by_command: true }
    }

    pub fn gm_invisible(&self) -> bool {
        self.by_command
    }
}
