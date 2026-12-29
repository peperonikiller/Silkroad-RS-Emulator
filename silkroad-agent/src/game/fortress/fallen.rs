//! Getting up again in a war. The client counts 15 seconds after a death inside a
//! fortress by itself (009F8850). Its texts 3650 and 3651 say that nobody gets up
//! earlier, and that everybody does after three minutes.
use super::catalog::{self, Fortress};
use super::structures::{places, Kind, Structure, DEFENDERS};
use super::war::{field, inner, Wars};
use super::Fortresses;
use crate::chat::guild::Directory;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::Health;
use crate::ext::Navmesh;
use crate::game::recovery::Recovery;
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use cgmath::{InnerSpace, Vector2};
use rand::RngExt;
use silkroad_game_base::{GlobalLocation, SpawningState};
use silkroad_protocol::world::RebirthRequest;
use std::f32::consts::TAU;
use std::time::Duration;

const PENALTY: Duration = Duration::from_secs(15);
const PATIENCE: Duration = Duration::from_secs(180);

/// On the dead of a war.
#[derive(Component)]
pub(crate) struct Fallen {
    since: Duration,
    asked: bool,
    place: Option<Position>,
}

impl Fallen {
    /// The button was pressed. `None` while it is too early. Nobody has to press
    /// it again, because the client closes its window.
    pub(crate) fn rise(&mut self) -> Option<Position> {
        self.asked = true;
        self.place
    }
}

type Body = (
    Entity,
    &'static Player,
    &'static Position,
    &'static Health,
    Option<&'static mut Fallen>,
    Has<Recovery>,
);

pub(super) fn wait(
    mut bodies: Query<Body>,
    camps: Query<(&Structure, &Position)>,
    wars: Res<Wars>,
    fortresses: Res<Fortresses>,
    directory: Res<Directory>,
    navmesh: Res<Navmesh>,
    time: Res<Time>,
    mut requests: MessageWriter<PlayerInputEvent<RebirthRequest>>,
    mut commands: Commands,
) {
    let now = time.elapsed();
    for (entity, player, position, health, fallen, leaving) in &mut bodies {
        let lies = health.is_dead() && !leaving && player.character.state == SpawningState::Finished;
        let fortress = catalog::at(position.location().region()).filter(|one| lies && wars.rages(one.id));
        match (fortress, fallen) {
            (None, None) => {},
            (None, Some(fallen)) => {
                commands.entity(entity).try_remove::<Fallen>();
                // The war ended after the button was pressed.
                if lies && fallen.asked {
                    requests.write(PlayerInputEvent::new(entity, RebirthRequest { mode: RebirthRequest::RETURN_POINT }));
                }
            },
            (Some(_), None) => {
                commands.entity(entity).try_insert(Fallen { since: now, asked: false, place: None });
            },
            (Some(fortress), Some(mut fallen)) => {
                let waited = now.saturating_sub(fallen.since);
                if waited < PENALTY || !fallen.asked && waited < PATIENCE {
                    continue;
                }
                let guild = directory.0.get(&entity).map(|guild| guild.0);
                fallen.place = place(fortress, guild, &fortresses, &camps, &navmesh);
                if fallen.place.is_none() {
                    tracing::warn!(fortress = fortress.id, "No place to get up in the war");
                    continue;
                }
                requests.write(PlayerInputEvent::new(entity, RebirthRequest { mode: RebirthRequest::RETURN_POINT }));
            },
        }
    }
}

/// Help row 49 and the texts of the window (00BB3000): the guild that holds the
/// fortress gets up in front of the Gate of Resurrection, its allies in front of a
/// gate inside, attackers near a camp or else at the gate in the field.
fn place(
    fortress: &Fortress,
    guild: Option<u32>,
    fortresses: &Fortresses,
    camps: &Query<(&Structure, &Position)>,
    navmesh: &Navmesh,
) -> Option<Position> {
    let side = guild.and_then(|guild| fortresses.side(fortress.id, guild));
    if side == Some(DEFENDERS) {
        let holds = fortresses.holder(fortress.id).is_some_and(|holder| Some(holder.guild) == guild);
        return holds.then(|| resurrection(fortress, navmesh)).flatten().or_else(|| inner(fortress, navmesh));
    }
    // The own camp first, then those of the alliance.
    let near = |own: bool| {
        camps
            .iter()
            .filter(|(structure, _)| structure.fortress == fortress.id && structure.stands())
            .filter(|(structure, _)| {
                structure.camp.as_ref().is_some_and(|camp| Some(camp.side) == side && (Some(camp.guild) == guild) == own)
            })
            .find_map(|(_, position)| around(position, None, navmesh))
    };
    near(true).or_else(|| near(false)).or_else(|| field(fortress, navmesh))
}

/// Local choice: the files have the gate, but not where its front is. This is the
/// side of the heart.
fn resurrection(fortress: &Fortress, navmesh: &Navmesh) -> Option<Position> {
    let gate = fortress.resurrection_gate();
    let heart = places(fortress.id).find(|place| place.kind == Kind::Heart)?.stand();
    around(&gate, Some(heart.location().0 - gate.location().0), navmesh)
}

/// Open ground close to a building, first in this direction. Its distance is a
/// local choice: "in the vicinity".
fn around(center: &Position, front: Option<Vector2<f32>>, navmesh: &Navmesh) -> Option<Position> {
    const TRIES: usize = 32;
    let mut rng = rand::rng();
    let fortress = catalog::at(center.location().region()).map(|one| one.id);
    let front = front.map(|way| way.normalize() * 100.);
    let random = std::iter::repeat_with(|| {
        let (angle, far) = (rng.random_range(0. ..TAU), rng.random_range(90. ..150.));
        Vector2::new(angle.cos(), angle.sin()) * far
    });
    front.into_iter().chain(random.take(TRIES)).find_map(|step| {
        let place = GlobalLocation(center.location().0 + step);
        let level = center.position().0.y;
        let height = navmesh.walkable_height_near(place, level).filter(|height| (height - level).abs() < 40.)?;
        let place = place.with_y(height);
        let inside = catalog::at(place.to_location().region()).map(|one| one.id) == fortress;
        (inside && !navmesh.is_camp_place(place.to_location()) && !navmesh.trapped(place)).then(|| Position::new(place, center.rotation()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use silkroad_navmesh::region::GridRegion;

    /// Nobody may get up in a wall or on a roof.
    #[test]
    #[ignore = "set SILKROAD_DATA_PK2 to a local 1.696 archive"]
    fn there_is_ground_at_every_camp_and_every_gate_of_resurrection() {
        let path = std::env::var_os("SILKROAD_DATA_PK2").unwrap();
        let data = pk2_sync::sync::readonly::Pk2::open_readonly(path, "169841").unwrap();
        let centers = catalog::FORTRESSES.iter().flat_map(|fortress| {
            let camps = places(fortress.id).filter(|place| place.kind == Kind::Camp).map(|place| place.stand());
            camps.chain([fortress.resurrection_gate()])
        });
        let near: std::collections::HashSet<u16> = centers
            .flat_map(|center| center.location().region().with_grid_neighbours())
            .map(|region| region.id())
            .collect();
        let mesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&data, |region| near.contains(&region.id()));
        let mesh = Navmesh::from(mesh.unwrap());
        let mut without = Vec::new();
        for fortress in &catalog::FORTRESSES {
            if resurrection(fortress, &mesh).is_none() {
                without.push((fortress.id, 0));
            }
            for camp in places(fortress.id).filter(|place| place.kind == Kind::Camp) {
                if around(&camp.stand(), None, &mesh).is_none() {
                    without.push((fortress.id, camp.id));
                }
            }
        }
        assert_eq!(without, []);
    }
}
