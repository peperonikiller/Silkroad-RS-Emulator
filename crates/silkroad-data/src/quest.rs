use crate::FileError;
use encoding_rs::{Encoding, UTF_8};
use pk2_sync::sync::Pk2;
use std::collections::{HashMap, HashSet};
use std::io::{self, Read, Seek};

const TEXT_DATA: &str = "/server_dep/silkroad/textdata";

/// Static client metadata. Eligibility, objective rules, and grantable rewards
/// require server-side evidence in addition to these tables.
#[derive(Debug, Default)]
pub struct QuestCatalog {
    by_id: HashMap<u32, QuestDefinition>,
    by_code: HashMap<String, u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuestCategory {
    Normal,
    Daily,
    Event,
}

impl QuestCategory {
    /// Catalogue groups from target v1.696 data. Repeat limits and event
    /// availability are separate server rules.
    fn from_target_code(code: &str) -> Self {
        if code == "QEVENT_GUIDE" || code.starts_with("QEV_ALL_BASIC") {
            Self::Event
        } else if ["QSP_DAILY_", "QNO_FW_RB2_", "QNO_FW_BA2_", "QNO_FW_GS2_", "QNO_FW_RS2_"]
            .iter()
            .any(|prefix| code.starts_with(prefix))
        {
            Self::Daily
        } else {
            Self::Normal
        }
    }
}

#[derive(Debug)]
pub struct QuestDefinition {
    pub id: u32,
    pub code: String,
    pub level: u8,
    pub category: QuestCategory,
    pub name_key: String,
    pub reward_key: String,
    /// The two Sky Temple rewards outside RefQuestReward have two known editions.
    pub revised_sky_reward: bool,
    pub objective_keys: Vec<String>,
    pub npc_codes: [Option<String>; 2],
    pub reward: Option<QuestRewardDisplay>,
}

/// Values published to the client. Missing rows must remain distinguishable
/// from a published row with zero values.
#[derive(Debug, PartialEq, Eq)]
pub struct QuestRewardDisplay {
    pub visible: bool,
    pub has_basic_reward: bool,
    pub has_item_reward: bool,
    pub gold: u64,
    pub exp: u64,
    pub sp_exp: u32,
    pub sp: u32,
    /// Whether the row has anything else: job experience, honor, a condition or a choice of items.
    pub has_more: bool,
    /// The client changes the amounts with the level of the player (RefQuestRewardGrade.txt).
    pub graded: bool,
}

impl QuestCatalog {
    pub fn load(pk2: &Pk2<impl Read + Seek>) -> Result<Self, FileError> {
        let manifest = read_text(pk2, "QuestData.txt")?;
        let mut catalog = Self::default();
        for name in manifest.lines().map(str::trim).filter(|line| !line.is_empty()) {
            let definitions = read_text(pk2, name)?;
            catalog.read_definitions(name, &definitions)?;
        }
        if catalog.by_id.is_empty() {
            return Err(invalid_data("QuestData.txt", "no active quests"));
        }
        catalog.read_contents(&read_text(pk2, "QuestContentsData.txt")?)?;
        catalog.read_rewards(&read_text(pk2, "RefQuestReward.txt")?)?;
        catalog.read_grades(&read_text(pk2, "RefQuestRewardGrade.txt")?)?;
        if let Ok(text) = read_text(pk2, "textquest_otherstring_5000.txt") {
            catalog.read_sky_edition(&text);
        }
        Ok(catalog)
    }

    // Match known editions only. Never interpret free-form text as grant amounts.
    fn read_sky_edition(&mut self, text: &str) {
        for row in text.split("\r\n") {
            let mut fields = row.split('\t');
            let (id, signature) = match fields.nth(2) {
                Some("SN_PAYCON_QNO_SKYTEMPLE_024") => (1803, "161594000 / Skill Points 5000 / <br>GOLD 774000<"),
                Some("SN_PAYCON_QNO_SKYTEMPLE_026") => (1805, "66516480 / Skill Points 15400 / <br>GOLD 960000<"),
                _ => continue,
            };
            if let Some(definition) = self.by_id.get_mut(&id) {
                definition.revised_sky_reward = definition.reward.is_none()
                    && fields.nth(6).is_some_and(|value| value.replace(',', "").contains(signature));
            }
        }
    }

    pub fn find_id(&self, id: u32) -> Option<&QuestDefinition> {
        self.by_id.get(&id)
    }

    pub fn find_code(&self, code: &str) -> Option<&QuestDefinition> {
        self.find_id(*self.by_code.get(code)?)
    }

    pub fn iter(&self) -> impl Iterator<Item = &QuestDefinition> {
        self.by_id.values()
    }

    pub fn in_category(&self, category: QuestCategory) -> impl Iterator<Item = &QuestDefinition> {
        self.iter().filter(move |quest| quest.category == category)
    }

    fn read_definitions(&mut self, source: &str, text: &str) -> Result<(), FileError> {
        for (line, fields) in rows(source, text, 11) {
            let fields = fields?;
            if !flag(source, line, fields[0])? {
                continue;
            }
            let id = number(source, line, fields[1])?;
            let code = fields[2];
            if id == 0 || code.is_empty() || self.by_id.contains_key(&id) || self.by_code.contains_key(code) {
                return Err(invalid_data(
                    source,
                    format!("line {line}: invalid or duplicate quest {id} {code}"),
                ));
            }
            self.by_id.insert(
                id,
                QuestDefinition {
                    id,
                    code: code.to_owned(),
                    level: number(source, line, fields[3])?,
                    category: QuestCategory::from_target_code(code),
                    name_key: fields[5].to_owned(),
                    reward_key: fields[6].to_owned(),
                    revised_sky_reward: false,
                    objective_keys: Vec::new(),
                    npc_codes: [None, None],
                    reward: None,
                },
            );
            self.by_code.insert(code.to_owned(), id);
        }
        Ok(())
    }

    fn read_contents(&mut self, text: &str) -> Result<(), FileError> {
        const SOURCE: &str = "QuestContentsData.txt";
        let mut seen = HashSet::new();
        for (line, fields) in rows(SOURCE, text, 19) {
            let fields = fields?;
            let Some(id) = self.by_code.get(fields[0]) else {
                continue;
            };
            if !seen.insert(*id) {
                return Err(invalid_data(
                    SOURCE,
                    format!("line {line}: duplicate content for quest {id}"),
                ));
            }
            let quest = self.by_id.get_mut(id).expect("Quest IDs and codes indexed together");
            quest.objective_keys = fields[5..13].iter().filter_map(|key| optional_key(key)).collect();
            quest.npc_codes = [optional_key(fields[17]), optional_key(fields[18])];
        }
        Ok(())
    }

    fn read_rewards(&mut self, text: &str) -> Result<(), FileError> {
        const SOURCE: &str = "RefQuestReward.txt";
        for (line, fields) in rows(SOURCE, text, 25) {
            let fields = fields?;
            let id = number(SOURCE, line, fields[0])?;
            let Some(quest) = self.by_id.get_mut(&id) else { continue };
            if quest.code != fields[1] || quest.reward.is_some() {
                return Err(invalid_data(
                    SOURCE,
                    format!("line {line}: conflicting reward for quest {id}"),
                ));
            }
            quest.reward = Some(QuestRewardDisplay {
                visible: flag(SOURCE, line, fields[2])?,
                has_basic_reward: flag(SOURCE, line, fields[3])?,
                has_item_reward: flag(SOURCE, line, fields[4])?,
                gold: number(SOURCE, line, fields[10])?,
                exp: number(SOURCE, line, fields[11])?,
                sp_exp: number(SOURCE, line, fields[12])?,
                sp: number(SOURCE, line, fields[13])?,
                has_more: fields[5..10].iter().chain(&fields[14..]).any(|field| !matches!(*field, "" | "0" | "xxx")),
                graded: false,
            });
        }
        Ok(())
    }

    fn read_grades(&mut self, text: &str) -> Result<(), FileError> {
        const SOURCE: &str = "RefQuestRewardGrade.txt";
        for (line, row) in text.lines().enumerate().filter(|(_, row)| !row.trim().is_empty()) {
            let id = number(SOURCE, line + 1, row.split('\t').next().unwrap_or_default())?;
            if let Some(reward) = self.by_id.get_mut(&id).and_then(|quest| quest.reward.as_mut()) {
                reward.graded = true;
            }
        }
        Ok(())
    }
}

fn optional_key(field: &str) -> Option<String> {
    (!field.is_empty() && field != "xxx").then(|| field.to_owned())
}

fn read_text(pk2: &Pk2<impl Read + Seek>, name: &str) -> Result<String, FileError> {
    let mut bytes = Vec::new();
    pk2.open_file(format!("{TEXT_DATA}/{name}"))?.read_to_end(&mut bytes)?;
    let (encoding, bom_length) = Encoding::for_bom(&bytes).unwrap_or((UTF_8, 0));
    encoding
        .decode_without_bom_handling_and_without_replacement(&bytes[bom_length..])
        .map(|text| text.into_owned())
        .ok_or_else(|| invalid_data(name, "invalid text encoding"))
}

fn rows<'a>(
    source: &'a str,
    text: &'a str,
    columns: usize,
) -> impl Iterator<Item = (usize, Result<Vec<&'a str>, FileError>)> + 'a {
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.is_empty())
        .map(move |(index, line)| {
            let fields: Vec<_> = line.split('\t').collect();
            let line = index + 1;
            let fields = if fields.len() == columns {
                Ok(fields)
            } else {
                Err(invalid_data(
                    source,
                    format!("line {line}: expected {columns} columns, got {}", fields.len()),
                ))
            };
            (line, fields)
        })
}

fn number<T: std::str::FromStr>(source: &str, line: usize, field: &str) -> Result<T, FileError> {
    field
        .parse()
        .map_err(|_| invalid_data(source, format!("line {line}: invalid number {field:?}")))
}

fn flag(source: &str, line: usize, field: &str) -> Result<bool, FileError> {
    match field {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err(invalid_data(source, format!("line {line}: invalid flag {field:?}"))),
    }
}

fn invalid_data(source: &str, reason: impl std::fmt::Display) -> FileError {
    io::Error::new(io::ErrorKind::InvalidData, format!("{source}: {reason}")).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexes_active_target_quests_and_preserves_missing_rewards() {
        let mut catalog = QuestCatalog::default();
        catalog
            .read_definitions(
                "test",
                concat!(
                    "1\t1128\tQNO_N_CH_001\t1\tDesc\tName\tReward\txxx\txxx\txxx\txxx\r\n",
                    "0\t3\tQNO_CH_SMITH_1\t1\tDesc\tName\tReward\txxx\txxx\txxx\txxx\r\n",
                ),
            )
            .unwrap();
        catalog
            .read_contents(concat!(
                "QNO_N_CH_001\tDesc\t0\txxx\t1\tSN_CON_QNO_N_CH_001_1",
                "\txxx\txxx\txxx\txxx\txxx\txxx\txxx\t0\t1\txxx\t0",
                "\tNPC_CH_GENARAL\tNPC_LEVEL_CH_SOLDIER_01",
            ))
            .unwrap();
        catalog
            .read_rewards(
                "3\tQNO_CH_SMITH_1\t1\t1\t0\t0\t0\t0\t0\t0\t0\t270\t0\t0\t0\txxx\t0\t0\t0\t0\txxx\t0\txxx\t0\txxx",
            )
            .unwrap();
        let quest = catalog.find_code("QNO_N_CH_001").unwrap();
        assert_eq!(catalog.find_id(1128).unwrap().code, quest.code);
        assert_eq!(quest.level, 1);
        assert_eq!(quest.objective_keys, ["SN_CON_QNO_N_CH_001_1"]);
        assert_eq!(quest.npc_codes[0].as_deref(), Some("NPC_CH_GENARAL"));
        assert!(quest.reward.is_none());
        assert!(catalog.find_id(3).is_none());
    }

    #[test]
    fn separates_target_categories_independently_of_repeat_policy() {
        for (code, category) in [
            ("QNO_N_CH_002", QuestCategory::Normal),
            ("QSP_DAILY_01", QuestCategory::Daily),
            ("QSP_DAILY_LAMP_06_EU", QuestCategory::Daily),
            ("QNO_FW_RB2_003", QuestCategory::Daily),
            ("QNO_FW_BA2_003", QuestCategory::Daily),
            ("QNO_FW_GS2_003", QuestCategory::Daily),
            ("QNO_FW_RS2_003", QuestCategory::Daily),
            ("QEV_ALL_BASIC2_1", QuestCategory::Event),
            ("QEVENT_GUIDE", QuestCategory::Event),
        ] {
            assert_eq!(QuestCategory::from_target_code(code), category);
        }
    }

    #[test]
    fn rewards_require_matching_id_and_code() {
        let mut catalog = QuestCatalog::default();
        catalog
            .read_definitions(
                "test",
                "1\t1084\tQNO_LV_WEAPON_CH_1\t1\tDesc\tName\tReward\txxx\txxx\txxx\txxx",
            )
            .unwrap();
        let row =
            "1084\tQNO_LV_WEAPON_CH_1\t1\t1\t1\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\txxx\t0\t0\t0\t0\txxx\t0\txxx\t0\txxx";
        assert!(catalog
            .read_rewards(&row.replace("QNO_LV_WEAPON_CH_1", "OTHER_QUEST"))
            .is_err());
        catalog.read_rewards(row).unwrap();
        let reward = catalog.find_id(1084).unwrap().reward.as_ref().unwrap();
        assert!(reward.has_item_reward);
        assert_eq!(reward.exp, 0);
        assert!(catalog.read_rewards(row).is_err());
    }
}
