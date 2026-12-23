use skrillax_serde::{ByteSize, Deserialize, SerdeContext, SerializationError, Serialize};
use std::io::Read;

const MAX_SKILLS: usize = 64;

mod automation;
pub use automation::{AutoSkills, HuntConfig, SkillSet};

// 1.696 writes a 72-byte v3 block (006EBF73). Only edit the player HP
// and MP fields from ED43C0. Other slots and native padding must survive.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PotionConfig([u8; 72]);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PotionRule {
    pub item: u32,
    pub percent: u8,
    pub checked: bool,
}

impl Default for PotionConfig {
    fn default() -> Self {
        Self([0; 72])
    }
}

impl PotionConfig {
    pub fn rules(&self) -> [PotionRule; 2] {
        std::array::from_fn(|i| {
            let row = &self.0[i * 8..][..8];
            PotionRule {
                item: u32::from_le_bytes(row[..4].try_into().unwrap()),
                percent: row[4],
                checked: row[5] == 1,
            }
        })
    }

    pub fn update(mut self, rules: [PotionRule; 2]) -> Self {
        for (row, rule) in self.0.chunks_exact_mut(8).zip(rules) {
            row[..4].copy_from_slice(&rule.item.to_le_bytes());
            row[4] = rule.percent;
            row[5] = u8::from(rule.checked);
        }
        self
    }

    pub fn request(&self) -> crate::character::MacroRequest {
        let mut config_bytes = vec![3, 0, self.0[68]];
        config_bytes.extend_from_slice(&self.0);
        crate::character::MacroRequest::SaveConfig { section: 0, config_bytes }
    }

    pub fn snapshot(self, enabled: bool) -> MacroSection {
        let mut body = vec![3, 0, 72, 0];
        body.extend_from_slice(&self.0);
        MacroSection { section: 0, enabled, body }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MacroSection {
    section: u8,
    enabled: bool,
    body: Vec<u8>,
}

impl MacroSection {
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn potion_config(&self) -> Option<PotionConfig> {
        (self.section == 0).then(|| PotionConfig(self.body[4..].try_into().unwrap()))
    }

    pub fn section(&self) -> u8 {
        self.section
    }

    /// Bytes after the enabled flag in the target's login snapshot.
    pub fn body(&self) -> &[u8] {
        &self.body
    }

    pub fn from_saved(section: u8, body: Vec<u8>) -> Option<Self> {
        let mut bytes = body.as_slice();
        let fixed = match (section, take_word(&mut bytes)?) {
            (0, 3) => Some(72),
            (1, 2) => None,
            (2, 2) => Some(12),
            _ => return None,
        };
        let valid = match fixed {
            Some(expected) => take_word(&mut bytes)? as usize == expected && bytes.len() == expected,
            None => SkillSections::read(&mut bytes).is_some() && bytes.is_empty(),
        };
        valid.then_some(Self { section, body, enabled: false })
    }

    pub fn merge_update(section: u8, update: &[u8], previous: Option<&Self>) -> Option<Self> {
        let mut bytes = update;
        let version = take_word(&mut bytes)?;
        let mut body = version.to_le_bytes().to_vec();
        match (section, version) {
            (0, 3) | (2, 2) => {
                let (_, settings) = bytes.split_first()?;
                let expected = if section == 0 { 72 } else { 12 };
                if settings.len() != expected {
                    return None;
                }
                body.extend_from_slice(&(expected as u16).to_le_bytes());
                body.extend_from_slice(settings);
            },
            (1, 2) => {
                let mut skills = previous
                    .and_then(|previous| previous.body.get(2..))
                    .and_then(|mut saved| SkillSections::read(&mut saved))
                    .unwrap_or_default();
                let mut seen = 0;
                while let Some((&field, rest)) = bytes.split_first() {
                    bytes = rest;
                    if field > 5 || seen & (1 << field) != 0 {
                        return None;
                    }
                    seen |= 1 << field;
                    if field % 3 == 2 {
                        skills.lists[usize::from(field / 3)] = take_list(&mut bytes)?.to_vec();
                    } else {
                        let slot = usize::from(field - field / 3);
                        let (&value, rest) = bytes.split_first()?;
                        skills.slots[slot] = value;
                        bytes = rest;
                    }
                }
                if seen == 0 {
                    return None;
                }
                skills.write(&mut body);
            },
            _ => return None,
        }
        Self::from_saved(section, body)
    }
}

impl ByteSize for MacroSection {
    fn byte_size(&self) -> usize {
        2 + self.body.len()
    }
}

impl Serialize for MacroSection {
    fn write_to(&self, writer: &mut bytes::BytesMut, ctx: &SerdeContext) -> Result<(), SerializationError> {
        self.section.write_to(writer, ctx)?;
        u8::from(self.enabled).write_to(writer, ctx)?;
        writer.extend_from_slice(&self.body);
        Ok(())
    }
}

impl Deserialize for MacroSection {
    fn read_from<T: Read + skrillax_serde::__internal::byteorder::ReadBytesExt>(
        reader: &mut T,
        ctx: &SerdeContext,
    ) -> Result<Self, SerializationError> {
        let section = u8::read_from(reader, ctx)?;
        let enabled = u8::read_from(reader, ctx)? == 1;
        let version = u16::read_from(reader, ctx)?;
        let mut body = version.to_le_bytes().to_vec();
        match section {
            0 | 2 => read_blob(reader, ctx, &mut body, 72)?,
            1 => {
                for _ in 0..2 {
                    body.push(u8::read_from(reader, ctx)?);
                    body.push(u8::read_from(reader, ctx)?);
                    read_blob(reader, ctx, &mut body, MAX_SKILLS * 5)?;
                }
            },
            _ => return Err(invalid_settings().into()),
        }
        let mut settings = Self::from_saved(section, body).ok_or_else(invalid_settings)?;
        settings.enabled = enabled;
        Ok(settings)
    }
}

fn read_blob<T: Read + skrillax_serde::__internal::byteorder::ReadBytesExt>(
    reader: &mut T,
    ctx: &SerdeContext,
    buffer: &mut Vec<u8>,
    max: usize,
) -> Result<(), SerializationError> {
    let size = u16::read_from(reader, ctx)?;
    if usize::from(size) > max {
        return Err(invalid_settings().into());
    }
    buffer.extend_from_slice(&size.to_le_bytes());
    for _ in 0..size {
        buffer.push(u8::read_from(reader, ctx)?);
    }
    Ok(())
}

fn invalid_settings() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, "invalid Silkroad macro section")
}

struct SkillSections {
    slots: [u8; 4],
    lists: [Vec<u8>; 2],
}

impl Default for SkillSections {
    fn default() -> Self {
        Self {
            slots: [0xff; 4],
            lists: [vec![0], vec![0]],
        }
    }
}

impl SkillSections {
    fn read(bytes: &mut &[u8]) -> Option<Self> {
        let mut skills = Self::default();
        for group in 0..2 {
            let (slots, rest) = bytes.split_at_checked(2)?;
            skills.slots[group * 2..group * 2 + 2].copy_from_slice(slots);
            *bytes = rest;
            skills.lists[group] = take_list(bytes)?.to_vec();
        }
        Some(skills)
    }

    fn write(&self, wire: &mut Vec<u8>) {
        for group in 0..2 {
            wire.extend_from_slice(&self.slots[group * 2..group * 2 + 2]);
            let list = &self.lists[group];
            wire.extend_from_slice(&(list.len() as u16).to_le_bytes());
            wire.extend_from_slice(list);
        }
    }
}

fn take_word(bytes: &mut &[u8]) -> Option<u16> {
    let (word, rest) = bytes.split_first_chunk::<2>()?;
    *bytes = rest;
    Some(u16::from_le_bytes(*word))
}

fn take_list<'a>(bytes: &mut &'a [u8]) -> Option<&'a [u8]> {
    let len = usize::from(take_word(bytes)?);
    let (list, rest) = bytes.split_at_checked(len)?;
    if list != [0] && (len == 0 || len > MAX_SKILLS * 5 || len % 5 != 0) {
        return None;
    }
    *bytes = rest;
    Some(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_potion_save_preserves_non_player_fields_and_master_switch() {
        use crate::character::{MacroRequest, MacroStatus, MACRO_POTION};
        let mut update = vec![3, 0, 1];
        update.extend([8, 0, 0, 0, 61, 1, 0, 0, 15, 0, 0, 0, 45, 1, 0, 0]);
        update.resize(75, 0);
        update[35] = 29;
        update[71] = 1;
        assert!(MacroSection::merge_update(0, &update[..74], None).is_none());
        let saved = MacroSection::merge_update(0, &update, None).unwrap().potion_config().unwrap();
        let mut rules = saved.rules();
        assert_eq!(rules[0], PotionRule { item: 8, percent: 61, checked: true });
        assert_eq!(rules[1], PotionRule { item: 15, percent: 45, checked: true });
        rules[1].percent = 72;
        let changed = saved.update(rules);
        update[15] = 72;
        assert_eq!(changed.request(), MacroRequest::SaveConfig { section: 0, config_bytes: update });
        let ctx = SerdeContext::default();
        let mut bytes = bytes::BytesMut::new();
        MacroStatus::Possible(MACRO_POTION, vec![changed.snapshot(true)]).write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(&bytes[..9], &[0, 1, 1, 0, 1, 3, 0, 72, 0]);
        let MacroStatus::Possible(_, list) = MacroStatus::read_from(&mut &bytes[..], &ctx).unwrap() else { panic!() };
        assert!(list[0].enabled());
        assert_eq!(list[0].potion_config(), Some(changed));
    }

    #[test]
    fn partial_skill_save_keeps_other_slots_and_lists() {
        let saved = MacroSection::merge_update(1, &[2, 0, 0, 9, 2, 5, 0, 7, 8, 0, 0, 0], None).unwrap();
        let merged = MacroSection::merge_update(1, &[2, 0, 3, 12], Some(&saved)).unwrap();
        assert_eq!(merged.body(), &[2, 0, 9, 255, 5, 0, 7, 8, 0, 0, 0, 12, 255, 1, 0, 0]);
        assert!(MacroSection::merge_update(1, &[2, 0, 2, 5, 0, 7], None).is_none());
    }

    #[test]
    fn hunting_save_projects_original_version_and_twelve_settings_bytes() {
        let update = [2, 0, 1, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
        let settings = MacroSection::merge_update(2, &update, None).unwrap();
        assert_eq!(&settings.body()[..4], &[2, 0, 12, 0]);
        assert_eq!(&settings.body()[4..], &update[3..]);
    }
}
