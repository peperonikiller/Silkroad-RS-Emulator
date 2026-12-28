//! The guild master pays the manager for a blessing on the guild that owns the
//! fortress and its allies.
use super::campaign::fought;
use super::store::{Purse, Settled};
use super::upgrades::{pay, seat, Price};
use super::Fortresses;
use crate::chat::guild::Directory;
use crate::chat::guild_extras::lock_guilds;
use crate::comp::player::Player;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::{GameEntity, Health, Mana};
use crate::ext::ActionIdCounter;
use crate::game::action::apply_buff;
use crate::game::arena::Contestant;
use crate::game::recovery::Recovery;
use crate::game::statues::blessing;
use crate::sync::SynchronizationCollector;
use bevy::prelude::*;
use silkroad_data::skilldata::RefSkillData;
use silkroad_game_base::SpawningState;
use silkroad_protocol::fortress::codes;
use silkroad_protocol::guild_war::role::COMMANDER;
use sqlx::PgConnection;
use std::collections::HashMap;
use std::time::Duration;

const SPENT_ON_BLESSING: u8 = 0;
/// The reuse time of every one of these skills. The client says "There is still
/// time left to reuse the skill". That it counts for each blessing of a fortress
/// is a local choice, and a restart forgets it.
const REUSE: Duration = Duration::from_secs(3_600);

/// A row of refsiegeblessbuff.txt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Blessing {
    pub(super) id: u32,
    pub(super) fortress: u32,
    skill: u32,
    gold: u64,
    points: i32,
}

const fn row(id: u32, fortress: u32, skill: u32, gold: u64, points: i32) -> Blessing {
    Blessing { id, fortress, skill, gold, points }
}

/// 32093 physical and 32094 magical attack, 32095 absorption, 32096 speed, 32097
/// parry rate, 32098 hit rate.
const BLESSINGS: [Blessing; 11] = [
    row(1, 1, 32093, 700_000, 1_800),
    row(2, 1, 32094, 700_000, 1_800),
    row(3, 1, 32098, 120_000, 800),
    row(4, 6, 32095, 700_000, 1_800),
    row(5, 6, 32096, 120_000, 800),
    row(6, 3, 32093, 700_000, 1_800),
    row(7, 3, 32094, 700_000, 1_800),
    row(8, 3, 32097, 120_000, 800),
    row(9, 4, 32093, 700_000, 1_800),
    row(10, 4, 32094, 700_000, 1_800),
    row(11, 4, 32097, 120_000, 800),
];

#[cfg(not(test))]
fn skill_of(blessing: &Blessing) -> Option<&'static RefSkillData> {
    crate::world::WorldData::skills().find_id(blessing.skill)
}

/// Most tests have no game data.
#[cfg(test)]
fn skill_of(blessing: &Blessing) -> Option<&'static RefSkillData> {
    use crate::game::status::tests::dummy_skill;
    use silkroad_data::skilldata::{SkillParam, SkillType};
    let mut skill = dummy_skill(SkillType::Action, vec![SkillParam::IncreaseEvasion { evasion: 0, parry: 60 }]);
    (skill.ref_id, skill.group) = (blessing.skill, blessing.skill as _);
    Some(Box::leak(Box::new(skill)))
}

#[derive(Resource, Default)]
pub(super) struct Blessings {
    /// Paid, but nobody has it yet.
    paid: Vec<Blessing>,
    ready: HashMap<u32, Duration>,
}

impl Blessings {
    pub(super) fn choose(&self, fortress: u32, id: u32, now: Duration) -> Result<Blessing, u16> {
        let one = BLESSINGS.iter().find(|one| (one.fortress, one.id) == (fortress, id)).ok_or(codes::NO_BLESSING)?;
        if self.ready.get(&id).is_some_and(|ready| now < *ready) {
            return Err(codes::BLESSING_TOO_EARLY);
        }
        // Nobody pays for something that the server does not know.
        skill_of(one).map(|_| *one).ok_or(codes::BLESSING_FAILED)
    }

    pub(super) fn receive(&mut self, blessing: Blessing, now: Duration) {
        self.ready.insert(blessing.id, now + REUSE);
        self.paid.push(blessing);
    }
}

pub(super) async fn buy(
    db: &mut PgConnection,
    server: u16,
    character: i32,
    blessing: Blessing,
    purse: Purse,
) -> Result<Settled, sqlx::Error> {
    let (server, fortress) = (i32::from(server), blessing.fortress as i16);
    lock_guilds(db).await?;
    let Some((guild, _)) = seat(db, server, fortress, character, COMMANDER).await? else {
        return Ok(Settled::Refused(codes::NOT_MASTER));
    };
    if fought(db, server, fortress).await? {
        return Ok(Settled::Refused(codes::NOT_DURING_WAR));
    }
    let Blessing { gold, points, .. } = blessing;
    let price = Price { gold, points, purpose: SPENT_ON_BLESSING, no_gold: codes::GOLD };
    Ok(match pay(db, guild, character, purse, price).await? {
        Some(refusal) => refusal,
        None => Settled::Blessed { guild: guild as u32, blessing, paid: gold },
    })
}

type Friend = (
    Entity,
    &'static GameEntity,
    &'static Player,
    &'static Health,
    Option<&'static Mana>,
    &'static mut ActiveStatusEffects,
);

/// Everybody of the guild and its allies who is there and alive. Whoever comes
/// later goes without.
pub(super) fn bless(
    mut blessings: ResMut<Blessings>,
    fortresses: Res<Fortresses>,
    directory: Res<Directory>,
    mut friends: Query<Friend, (Without<Recovery>, Without<Contestant>)>,
    ids: Res<ActionIdCounter>,
    collector: Res<SynchronizationCollector>,
) {
    if blessings.paid.is_empty() {
        return;
    }
    for one in std::mem::take(&mut blessings.paid) {
        let (Some(skill), Some(holding)) = (skill_of(&one), fortresses.holding(one.fortress)) else { continue };
        let mut count = 0;
        for (entity, model, player, health, mana, mut status) in &mut friends {
            let ours = directory.0.get(&entity).is_some_and(|guild| holding.admits(guild.0));
            if !ours || health.is_dead() || player.character.state != SpawningState::Finished {
                continue;
            }
            let token = match ids.next() {
                0 => ids.next(),
                token => token,
            };
            let buff = blessing(skill, token, health.max_health, mana.map_or(0, |mana| mana.max_mana));
            apply_buff(entity, model.unique_id, &mut status, buff, &collector);
            count += 1;
        }
        tracing::info!(fortress = one.fortress, blessing = one.id, count, "Fortress blessing");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blessing_belongs_to_its_fortress_and_comes_once_an_hour() {
        let mut blessings = Blessings::default();
        let now = Duration::from_secs(50);
        assert_eq!(blessings.choose(6, 1, now), Err(codes::NO_BLESSING));
        assert_eq!(blessings.choose(6, 12, now), Err(codes::NO_BLESSING));
        let speed = blessings.choose(6, 5, now).unwrap();
        blessings.receive(speed, now);
        assert_eq!(blessings.choose(6, 5, now + REUSE - Duration::from_millis(1)), Err(codes::BLESSING_TOO_EARLY));
        assert!(blessings.choose(6, 4, now).is_ok(), "another one");
        assert_eq!(blessings.choose(6, 5, now + REUSE), Ok(speed));
    }

    /// Prices, times and effects as the client has them.
    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
    fn the_blessings_are_those_of_the_client() {
        use crate::world::WorldData;
        use std::io::Read;
        let path = std::env::var_os("SILKROAD_MEDIA_PK2").unwrap();
        let media = pk2_sync::sync::readonly::Pk2::open_readonly(path, "169841").unwrap();
        WorldData::load_data_from(&media).unwrap();
        let mut raw = Vec::new();
        let table = "/server_dep/silkroad/textdata/refsiegeblessbuff.txt";
        media.open_file(table).unwrap().read_to_end(&mut raw).unwrap();
        let wide: Vec<u16> = raw.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
        let text = String::from_utf16_lossy(&wide);
        let shipped: Vec<Blessing> = text
            .trim_start_matches('\u{feff}')
            .lines()
            .filter(|line| line.starts_with('1'))
            .map(|line| {
                let numbers: Vec<u32> = line.split('\t').map(|number| number.trim().parse().unwrap()).collect();
                row(numbers[1], numbers[2], numbers[3], numbers[4].into(), numbers[5] as i32)
            })
            .collect();
        assert_eq!(shipped, BLESSINGS);
        let of = |id: u32| {
            let skill = WorldData::skills().find_id(id).unwrap();
            assert_eq!(Duration::from_millis(skill.timings.cooldown as u64), REUSE, "{id}");
            blessing(skill, 1, 1_000, 1_000)
        };
        assert_eq!([32093, 32095, 32096, 32098].map(|id| of(id).remaining_ms), [1_800_000, 1_800_000, 3_600_000, 3_600_000]);
        assert_eq!((of(32093).mods.phy_atk_pct, of(32093).mods.mag_atk_pct), (11., 0.));
        assert_eq!((of(32094).mods.phy_atk_pct, of(32094).mods.mag_atk_pct), (0., 11.));
        assert_eq!((of(32097).mods.parry_rate_pct, of(32097).mods.parry_rate_flat), (60., 0.));
        assert_eq!((of(32098).mods.hit_rate_pct, of(32098).mods.hit_rate_flat), (60., 0.));
        println!("{:?}\n{:?}", of(32095).mods, of(32096).mods);
    }
}
