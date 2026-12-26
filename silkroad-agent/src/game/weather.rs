//! Rain and snow (`3809`). See docs/systems/weather.md.
use super::recovery::Recovery;
use crate::comp::{net::Client, player::Player, pos::Position};
use crate::input::PlayerInputEvent;
use silkroad_protocol::character::FinishLoading;
use bevy::{prelude::*, time::common_conditions::on_timer};
use pk2_sync::sync::readonly::Pk2;
use silkroad_game_base::SpawningState;
use silkroad_protocol::world::{WeatherType, WeatherUpdate};
use std::{
    collections::HashMap,
    io::{Read, Seek},
    sync::OnceLock,
    time::Duration,
};

/// The weather may change this often. Real time, in seconds.
const SPELL: i64 = 20 * 60;
/// One spell in so many is wet.
const WET: u64 = 4;
/// The client takes a byte. Its upper end was never seen, so stay in the middle.
const STRENGTH: std::ops::RangeInclusive<u64> = 30..=80;

/// What falls in a region, and the area that shares its weather.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Climate {
    wet: WeatherType,
    area: u64,
}

static CLIMATES: OnceLock<HashMap<u16, Climate>> = OnceLock::new();

pub(crate) fn load(media: &Pk2<impl Read + Seek>) -> std::io::Result<()> {
    let mut raw = Vec::new();
    media.open_file("/server_dep/silkroad/textdata/refregion.txt")?.read_to_end(&mut raw)?;
    let wide: Vec<u16> = raw.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
    let _ = CLIMATES.set(climates(&String::from_utf16_lossy(&wide)));
    Ok(())
}

fn climates(text: &str) -> HashMap<u16, Climate> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .filter_map(|line| {
            let mut columns = line.split('\t').map(str::trim);
            // Regions below zero are caves and other places with a roof.
            let region = columns.next()?.parse::<i16>().ok().filter(|&region| region > 0)?;
            let (area, name) = (columns.nth(2)?, columns.nth(1)?);
            let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
            let wet = match area {
                "Roc" => WeatherType::Snow,
                "Oasis_Kingdom" | "West_China" if has(&["Karakoram", "Pamir"]) => WeatherType::Snow,
                "West_China" if !has(&["Desert", "Waste", "Tarim"]) => WeatherType::Rain,
                "CHINA" | "Eu" | "Am" | "Ca" | "FORT_JA_AREA" | "FORT_BJ_AREA" | "FORT_CT_AREA" => WeatherType::Rain,
                _ => return None,
            };
            // A fortress has the sky of the land around it.
            let land = match area {
                "FORT_JA_AREA" | "FORT_BJ_AREA" => "CHINA",
                "FORT_CT_AREA" => "Eu",
                area => area,
            };
            let area = land.bytes().fold(wet as u64, |sum, byte| sum.wrapping_mul(31).wrapping_add(byte.into()));
            Some((region as u16, Climate { wet, area }))
        })
        .collect()
}

/// The same for everybody in an area, also after a restart.
fn sky(climate: Option<Climate>, now: i64) -> (WeatherType, u8) {
    let Some(climate) = climate else {
        return (WeatherType::Clear, 0);
    };
    let mut roll = climate.area ^ (now.div_euclid(SPELL) as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    roll = (roll ^ (roll >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    roll = (roll ^ (roll >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    roll ^= roll >> 31;
    if roll % WET != 0 {
        return (WeatherType::Clear, 0);
    }
    let width = STRENGTH.end() - STRENGTH.start() + 1;
    (climate.wet, (STRENGTH.start() + (roll >> 8) % width) as u8)
}

/// Says it again after every loading screen, because the client starts anew there.
fn announce(
    mut loaded: MessageReader<PlayerInputEvent<FinishLoading>>,
    players: Query<(Entity, &Client, &Player, &Position, Has<Recovery>)>,
    mut told: Local<HashMap<Entity, (WeatherType, u8)>>,
) {
    // A short teleport can begin and finish between consecutive weather polls.
    for event in loaded.read() {
        told.remove(&event.player);
    }
    let climates = CLIMATES.get();
    let now = chrono::Utc::now().timestamp();
    let mut seen = HashMap::with_capacity(told.len());
    for (entity, client, player, position, loading) in &players {
        if loading || player.character.state != SpawningState::Finished {
            continue;
        }
        let climate = climates.and_then(|climates| climates.get(&position.location().region().id()).copied());
        let sky = sky(climate, now);
        if told.get(&entity) != Some(&sky) {
            client.send(WeatherUpdate::new(sky.0, sky.1));
        }
        seen.insert(entity, sky);
    }
    *told = seen;
}

pub(super) fn install(app: &mut App) {
    let enabled = |config: Res<crate::config::GameConfig>| config.systems.weather;
    app.add_systems(Update, announce.run_if(enabled).run_if(
        on_timer(Duration::from_secs(1)).or_eager(on_message::<PlayerInputEvent<FinishLoading>>),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "\u{feff}-32767\t0\t0\tWest_China\tG\tDonwhang Stone Cave\t1\n\
        100\t0\t0\tCHINA\tG\tTown_Jangan\t1\n101\t0\t0\tCHINA\tG\tSwamp area\t1\n102\t0\t0\tFORT_JA_AREA\tG\tJangan Fortress\t1\n\
        200\t0\t0\tOasis_Kingdom\tG\tEast-Karakoram\t1\n201\t0\t0\tOasis_Kingdom\tG\tNorth-Taklamakan\t1\n\
        300\t0\t0\tWest_China\tG\tGobi Desert\t1\n301\t0\t0\tEu\tG\tEu\t1\n400\t0\t0\tSURVIVAL_PALACE\tG\tPalace\t1\n";

    #[test]
    fn deserts_caves_and_arenas_stay_dry_and_mountains_get_snow() {
        let climates = climates(TABLE);
        let wet = |region: u16| climates.get(&region).map(|climate| climate.wet);
        assert_eq!([100, 101, 102, 301].map(wet), [Some(WeatherType::Rain); 4]);
        assert_eq!(wet(200), Some(WeatherType::Snow));
        assert_eq!([201, 300, 400, (-32767i16) as u16].map(wet), [None; 4]);
        assert_eq!(climates[&100], climates[&102], "a fortress shares the sky around it");
        assert_ne!(climates[&100].area, climates[&301].area);
    }

    #[test]
    fn the_weather_holds_for_a_spell_and_is_wet_about_one_time_in_four() {
        let climate = climates(TABLE)[&100];
        let mut wet = 0;
        for spell in 0..4_000 {
            let start = spell * SPELL;
            let now = sky(Some(climate), start);
            assert_eq!(now, sky(Some(climate), start + SPELL - 1));
            match now {
                (WeatherType::Clear, strength) => assert_eq!(strength, 0),
                (kind, strength) => {
                    assert_eq!(kind, WeatherType::Rain);
                    assert!(STRENGTH.contains(&strength.into()));
                    wet += 1;
                },
            }
            assert_eq!(sky(None, start), (WeatherType::Clear, 0));
        }
        assert!((850..1_150).contains(&wet), "{wet}");
    }
}
