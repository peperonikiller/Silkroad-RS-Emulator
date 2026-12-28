//! Titles that the client data ties to a condition the server can check, or to an item.
use pk2_sync::sync::Pk2;
use silkroad_data::FileError;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::sync::OnceLock;
use std::time::Duration;

static CATALOG: OnceLock<Catalog> = OnceLock::new();

/// What a condition counts, by its kind. The client names them UIIT_STT_ACHIEVE_TYPE_*.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Deed {
    EarnGold,
    SpendGold,
    UseItem([u8; 4]),
    ReachLevel(u8),
    FortressWin,
    StyriaWin,
    /// Kind 10, "Slay %s".
    Slay(u32),
    /// Kind 17, "Win %d Battle Arena matches".
    BattleArenaWin,
    /// Kind 21, "Successfully complete %d consignment trading".
    Consignment,
    /// Kind 22, "Successfully complete %d target trade trading".
    TargetTrade,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Condition {
    pub id: u32,
    pub deed: Deed,
    pub amount: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Achievement {
    pub id: u32,
    pub title: Option<u32>,
    pub level: u8,
    /// All of them are needed.
    pub conditions: Vec<Condition>,
}

/// A title that ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Timed {
    pub id: u32,
    pub lasts: Duration,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Catalog {
    pub achievements: Vec<Achievement>,
    /// By the code that an item names.
    pub timed: HashMap<String, Timed>,
}

/// Without the tables nobody gains a title. Everything else works.
pub(crate) fn load(media: &Pk2<impl Read + std::io::Seek>) {
    match read(media) {
        Ok(catalog) => {
            tracing::info!(
                achievements = catalog.achievements.len(),
                conditions = catalog.achievements.iter().map(|a| a.conditions.len()).sum::<usize>(),
                title_rewards = catalog.achievements.iter().filter(|a| a.title.is_some()).count(),
                "Loaded character achievements"
            );
            let _ = CATALOG.set(catalog);
        },
        Err(error) => tracing::warn!(%error, "No achievement tables. Nobody can gain a title"),
    }
}

pub(super) fn get() -> &'static Catalog {
    CATALOG.get_or_init(Catalog::default)
}

pub(super) fn read(media: &Pk2<impl Read + std::io::Seek>) -> Result<Catalog, FileError> {
    let table = |name: &str| -> Result<String, FileError> {
        let mut data = Vec::new();
        media
            .open_file(format!("/server_dep/silkroad/textdata/{name}.txt").as_str())
            .map_err(FileError::from)?
            .read_to_end(&mut data)?;
        let units: Vec<_> = data
            .chunks_exact(2)
            .map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
            .collect();
        Ok(String::from_utf16_lossy(&units))
    };
    Ok(Catalog::parse(
        &table("reftitle")?,
        &table("refachievement")?,
        &table("refachievementrewardtitle")?,
        &table("refachievementcondition")?,
        &table("refachievementconditionmonster")?,
        &table("refachievementconditionitem")?,
        &table("refachievementconditionlevel")?,
    ))
}

fn rows(text: &str) -> impl Iterator<Item = Vec<&str>> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(|line| line.trim_end().split('\t').collect())
}

fn number<T: std::str::FromStr>(row: &[&str], column: usize) -> Option<T> {
    row.get(column)?.parse().ok()
}

impl Catalog {
    /// Keeps an achievement only when every active condition is understood.
    pub fn parse(
        titles: &str,
        achievements: &str,
        rewards: &str,
        conditions: &str,
        monsters: &str,
        items: &str,
        levels: &str,
    ) -> Self {
        let items: HashMap<u32, silkroad_definitions::TypeId> = rows(items)
            .filter(|r| r.get(1) == Some(&"0"))
            .filter_map(|r| {
                Some((
                    number(&r, 0)?,
                    silkroad_definitions::TypeId(number(&r, 2)?, number(&r, 3)?, number(&r, 4)?, number(&r, 5)?),
                ))
            })
            .collect();
        let levels: HashMap<u32, u8> = rows(levels)
            .filter_map(|r| Some((number(&r, 0)?, number(&r, 1)?)))
            .collect();
        // Column 5 marks a title that ends and column 6 has its minutes (28 days for the survival
        // arena). None of those has a condition.
        let timed = rows(titles)
            .filter(|row| row.get(4) == Some(&"1"))
            .filter_map(|row| {
                let lasts = Duration::from_secs(60 * number::<u64>(&row, 5).filter(|&minutes| minutes > 0)?);
                Some((row.get(1)?.to_string(), Timed { id: number(&row, 0)?, lasts }))
            })
            .collect();
        let titles: HashSet<u32> = rows(titles)
            .filter(|row| row.get(4) == Some(&"0"))
            .filter_map(|row| number(&row, 0))
            .collect();
        let rewards: HashMap<u32, u32> = rows(rewards)
            .filter_map(|row| Some((number(&row, 0)?, number(&row, 1)?)))
            .collect();
        let monsters: HashMap<u32, u32> = rows(monsters)
            .filter_map(|row| Some((number(&row, 0)?, number(&row, 1)?)))
            .collect();
        let mut needed: HashMap<u32, Vec<Option<Condition>>> = HashMap::new();
        for row in rows(conditions).filter(|row| row.get(4) == Some(&"1")) {
            let Some(achievement) = number(&row, 1) else { continue };
            let condition = (|| {
                let id = number(&row, 0)?;
                let amount = number(&row, 2).filter(|&amount| amount > 0)?;
                let deed = match row[3] {
                    "0" => Deed::EarnGold,
                    "1" => Deed::SpendGold,
                    "6" => Deed::UseItem(items.get(&id)?.to_packed_le_bytes()),
                    "8" => Deed::ReachLevel(*levels.get(&id)?),
                    "19" => Deed::StyriaWin,
                    "20" => Deed::FortressWin,
                    "10" => Deed::Slay(*monsters.get(&id)?),
                    "17" => Deed::BattleArenaWin,
                    "21" => Deed::Consignment,
                    "22" => Deed::TargetTrade,
                    _ => return None,
                };
                Some(Condition { id, deed, amount })
            })();
            needed.entry(achievement).or_default().push(condition);
        }
        let achievements = rows(achievements)
            .filter(|row| row.get(8) == Some(&"1"))
            .filter_map(|row| {
                let id = number(&row, 0)?;
                let title = rewards.get(&id).copied();
                if title.is_some_and(|t| !titles.contains(&t)) {
                    return None;
                }
                let conditions = needed.remove(&id)?.into_iter().collect::<Option<Vec<_>>>()?;
                Some(Achievement {
                    id,
                    title,
                    level: number(&row, 2)?,
                    conditions,
                })
            })
            .collect();
        Self { achievements, timed }
    }
}
