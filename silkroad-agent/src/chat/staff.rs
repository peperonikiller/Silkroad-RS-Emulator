//! The staff commands that move, look up or disconnect somebody. `handle_gm_commands` has checked
//! the permission and the pace before an order gets here. See docs/systems/character-gm.md.
use super::guild::Directory;
use crate::agent::goal::GoalTracker;
use crate::agent::state::AgentStateQueue;
use crate::cmd::history::Journal;
use crate::comp::exp::Leveled;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::visibility::Visibility;
use crate::comp::Health;
use crate::config::GameConfig;
use crate::event::ClientDisconnectedEvent;
use crate::ext::{Navmesh, NpcPositionList};
use crate::game::arena::Contestant;
use crate::game::companions::PetKeeper;
use crate::game::exchange::Exchanges;
use crate::game::jobs::Career;
use crate::game::recovery::{self, Recovery, ReturnPointSave};
use crate::world::{EntityLookup, WorldData};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use cgmath::{Vector2, Vector3};
use silkroad_game_base::{Heading, LocalLocation, LocalPosition, SpawningState};
use silkroad_protocol::gm::{GmCommand, GmPlace, GmResponse};
use std::time::Duration;

/// A command that its sender may give.
#[derive(Message)]
pub(super) struct Order {
    pub(super) staff: Entity,
    pub(super) command: GmCommand,
}

type Traveller = (
    &'static Client,
    &'static mut Player,
    &'static Position,
    &'static Health,
    &'static Leveled,
    &'static PlayerInventory,
    &'static mut Visibility,
    &'static mut GoalTracker,
    &'static mut AgentStateQueue,
    Option<&'static PetKeeper>,
    Has<Career>,
    (Has<Recovery>, Has<ReturnPointSave>, Has<Contestant>),
);

#[derive(SystemParam)]
pub(super) struct World<'w, 's> {
    players: Query<'w, 's, Traveller>,
    lookup: Option<Res<'w, EntityLookup>>,
    navmesh: Option<Res<'w, Navmesh>>,
    settings: Option<Res<'w, GameConfig>>,
    npcs: Option<Res<'w, NpcPositionList>>,
    guilds: Option<Res<'w, Directory>>,
    exchanges: Option<Res<'w, Exchanges>>,
    time: Res<'w, Time<Real>>,
}

impl World<'_, '_> {
    fn named(&self, name: &String) -> Option<Entity> {
        self.lookup.as_ref()?.get_entity_for_name(name).filter(|&player| self.players.contains(player))
    }

    /// Somewhere outdoors, where the server is open. `at` is a point of the client.
    fn outdoors(&self, at: LocalPosition) -> Option<Position> {
        let LocalPosition(region, point) = at;
        let finite = point.x.is_finite() && point.y.is_finite() && point.z.is_finite();
        if !finite || !(0. ..=1920.).contains(&point.x) || !(0. ..=1920.).contains(&point.z) || region.is_dungeon() {
            return None;
        }
        let navmesh = self.navmesh.as_ref().filter(|mesh| mesh.has_region(region))?;
        if self.settings.as_ref()?.disabled_regions.contains(&region.id()) {
            return None;
        }
        let ground = LocalLocation(region, Vector2::new(point.x, point.z)).to_global();
        let y = navmesh.walkable_height_near(ground, point.y)?;
        Some(Position::new(LocalPosition(region, Vector3::new(point.x, y, point.z)).to_global(), Heading::from(0u16)))
    }

    /// Where the staff member stands. Nobody is called into a dungeon or a copy of a map.
    fn beside(&self, staff: Entity) -> Option<Position> {
        let place = *self.players.get(staff).ok()?.2;
        (place.copy_number() == 0).then(|| self.outdoors(place.position().to_local())).flatten()
    }

    /// Why this player cannot be moved now.
    fn held(&self, player: Entity, to_town: bool) -> Option<&'static str> {
        let Ok((_, player_data, _, health, _, bag, _, _, _, pets, job, (loading, saving, contest))) = self.players.get(player)
        else {
            return Some("is not in the world");
        };
        if loading || saving || player_data.character.state != SpawningState::Finished {
            Some("is on a loading screen")
        } else if health.is_dead() {
            Some("is dead")
        } else if contest {
            Some("is in an arena")
        } else if pets.is_some_and(PetKeeper::has_cargo) {
            Some("has a transport")
        } else if job && !to_town {
            Some("wears a job suit")
        } else if bag.busy() || self.exchanges.as_ref().is_some_and(|exchanges| exchanges.busy(player)) {
            Some("is busy with items")
        } else {
            None
        }
    }

    /// Through a loading screen, like a return scroll.
    fn send(&mut self, player: Entity, place: Position, commands: &mut Commands) {
        let timeout = self.settings.as_ref().map_or(60, |settings| u64::from(settings.client_timeout));
        let now: Duration = self.time.elapsed();
        if let Ok((client, mut data, _, _, _, _, mut sight, mut goals, mut queue, ..)) = self.players.get_mut(player) {
            recovery::start_scroll_teleport(
                player, client, &mut data, &mut sight, &mut goals, &mut queue, place, timeout, now, commands,
            );
        }
    }
}

fn point(place: &GmPlace) -> LocalPosition {
    LocalPosition(place.region.into(), Vector3::new(place.x, place.y, place.z))
}

pub(super) fn carry_out(
    mut orders: MessageReader<Order>,
    // Both look at the players, one of them for writing.
    mut access: ParamSet<(World, Journal)>,
    mut leaving: MessageWriter<ClientDisconnectedEvent>,
    mut commands: Commands,
) {
    // The teleport of the first order is not visible yet to the second one of the same tick.
    let mut moved = std::collections::HashSet::new();
    let mut entries = Vec::new();
    let mut world = access.p0();
    for Order { staff, command } in orders.read() {
        let (action, subject, result, reply) = match command {
            GmCommand::Stat { name } => {
                let found = world.named(name).and_then(|player| world.players.get(player).ok()).map(|row| {
                    let LocalPosition(region, at) = row.2.position().to_local();
                    format!(
                        "{}: level {}, HP {}, region {} X {:.1} Y {:.1}{}",
                        row.1.character.name, row.4.current_level(), row.3.current_health, region.id(), at.x, at.z,
                        if row.10 { ", job suit" } else { "" }
                    )
                });
                let result = if found.is_some() { "OK" } else { "Unavailable" };
                ("Player state", name.clone(), result, found.unwrap_or_else(|| format!("{name} is not online.")))
            },
            GmCommand::Kick { name } => match world.named(name) {
                Some(player) if player == *staff => ("Disconnect player", name.clone(), "Rejected", "That is you.".into()),
                Some(player) => {
                    leaving.write(ClientDisconnectedEvent(player));
                    ("Disconnect player", name.clone(), "OK", format!("Disconnected {name}. The account stays open."))
                },
                None => ("Disconnect player", name.clone(), "Unavailable", format!("{name} is not online.")),
            },
            GmCommand::MoveTo { place } | GmCommand::Summon { place: Some(place), .. } if world.outdoors(point(place)).is_none() =>
                ("Move", format!("Region {}", place.region), "Blocked", "Nobody can stand there.".into()),
            _ => {
                let (action, subject, place, who): (_, String, _, Vec<Entity>) = match command {
                    GmCommand::ToTown { name } => {
                        let who = world.named(name);
                        let place = who.and_then(|player| world.players.get(player).ok()).and_then(|row| {
                            recovery::player_return_point(row.1.character.race, row.1.return_teleport_id, world.navmesh.as_ref()?)
                        });
                        ("Send to town", name.clone(), place, who.into_iter().collect())
                    },
                    GmCommand::Summon { name, place } => {
                        let place = match place {
                            Some(place) => world.outdoors(point(place)),
                            None => world.beside(*staff),
                        };
                        ("Summon player", name.clone(), place, world.named(name).into_iter().collect())
                    },
                    GmCommand::SummonGuild { name } => {
                        let members = world.guilds.as_ref().map(|guilds| {
                            let same = |guild: &str| guild.eq_ignore_ascii_case(name);
                            guilds.0.iter().filter(|(_, (_, guild))| same(guild)).map(|(&player, _)| player)
                                .filter(|&player| player != *staff && world.players.contains(player)).collect()
                        });
                        ("Summon guild", name.clone(), world.beside(*staff), members.unwrap_or_default())
                    },
                    GmCommand::MoveTo { place } => {
                        ("Move to place", format!("Region {}", place.region), world.outdoors(point(place)), vec![*staff])
                    },
                    GmCommand::MoveToNpc { name } => {
                        let place = world.npcs.as_ref().and_then(|npcs| {
                            let npc = WorldData::characters().iter().find(|npc| npc.common.id.eq_ignore_ascii_case(name))?;
                            npcs.positions_of(npc.common.ref_id).find_map(|npc| {
                                world.outdoors(LocalPosition(npc.region.into(), Vector3::new(npc.x, npc.y, npc.z)))
                            })
                        });
                        ("Move to NPC", name.clone(), place, vec![*staff])
                    },
                    _ => continue,
                };
                let to_town = matches!(command, GmCommand::ToTown { .. });
                if who.is_empty() {
                    (action, subject.clone(), "Unavailable", format!("{subject} is not online."))
                } else if let Some(place) = place {
                    let (mut sent, mut why) = (0, None);
                    for &player in &who {
                        match world.held(player, to_town).or(moved.contains(&player).then_some("is on a loading screen")) {
                            Some(reason) => why = Some(reason),
                            None => {
                                world.send(player, place, &mut commands);
                                moved.insert(player);
                                sent += 1;
                            },
                        }
                    }
                    match why {
                        _ if sent > 0 => (action, subject, "Queued", format!("Moving {sent} of {}.", who.len())),
                        why => (action, subject.clone(), "Blocked", format!("{subject} {}.", why.unwrap_or("cannot be moved"))),
                    }
                } else {
                    (action, subject, "Blocked", "That place is not open.".into())
                }
            },
        };
        let review = matches!(command, GmCommand::Kick { .. } | GmCommand::SummonGuild { .. });
        entries.push((*staff, action, result, subject, review));
        if let Ok(row) = world.players.get(*staff) {
            row.0.send(GmResponse::success_message(reply));
        }
    }
    let mut journal = access.p1();
    for (staff, action, result, subject, review) in entries {
        journal.record(staff, action, result, &subject, review);
    }
}

#[cfg(test)]
#[path = "staff_tests.rs"]
mod tests;
