use super::{MacroSection, SkillSections, MAX_SKILLS};
use crate::character::MacroRequest;

/// The gear references are bag slots, not item IDs. 255 leaves a slot unassigned.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SkillSet {
    pub gear: [u8; 2],
    pub skills: Vec<(u8, u32)>,
}

impl Default for SkillSet {
    fn default() -> Self {
        Self {
            gear: [255; 2],
            skills: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AutoSkills {
    pub attack: SkillSet,
    pub buff: SkillSet,
}

impl MacroSection {
    pub fn auto_skills(&self) -> Option<AutoSkills> {
        if self.section != 1 {
            return None;
        }
        let raw = SkillSections::read(&mut &self.body[2..])?;
        let group = |i: usize| {
            let mut set = SkillSet {
                gear: [raw.slots[2 * i], raw.slots[2 * i + 1]],
                ..Default::default()
            };
            for entry in raw.lists[i].chunks_exact(5) {
                set.skills
                    .push((entry[0], u32::from_le_bytes(entry[1..].try_into().unwrap())));
            }
            set
        };
        Some(AutoSkills {
            attack: group(0),
            buff: group(1),
        })
    }

    pub fn hunt_config(&self) -> Option<HuntConfig> {
        (self.section == 2).then(|| HuntConfig(self.body[4..].try_into().unwrap()))
    }
}

impl AutoSkills {
    /// Native v2 uses tagged changes. Leave untouched lists and gear slots alone.
    pub fn changes(&self, previous: &Self) -> Option<MacroRequest> {
        let mut out = vec![2, 0];
        for (base, set, old) in [(0, &self.attack, &previous.attack), (3, &self.buff, &previous.buff)] {
            for i in 0..2 {
                if set.gear[i] != old.gear[i] {
                    out.extend([base + i as u8, set.gear[i]]);
                }
            }
            if set.skills == old.skills {
                continue;
            }
            if set.skills.len() > MAX_SKILLS {
                return None;
            }
            out.push(base + 2);
            if set.skills.is_empty() {
                out.extend([1, 0, 0]);
            } else {
                out.extend_from_slice(&((5 * set.skills.len()) as u16).to_le_bytes());
                for &(slot, id) in &set.skills {
                    out.push(slot);
                    out.extend_from_slice(&id.to_le_bytes());
                }
            }
        }
        (out.len() > 2).then_some(MacroRequest::SaveConfig {
            section: 1,
            config_bytes: out,
        })
    }
}

/// 1.696 hunting options copied by 00ECA2A0. Keep the two hidden bytes in place.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HuntConfig(pub [u8; 12]);

impl Default for HuntConfig {
    fn default() -> Self {
        Self([0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])
    }
}

impl HuntConfig {
    pub fn request(self) -> MacroRequest {
        let mut config_bytes = vec![2, 0, self.0[1]];
        config_bytes.extend(self.0);
        MacroRequest::SaveConfig {
            section: 2,
            config_bytes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip_native_skill_lists_and_clear_attack_without_touching_buffs() {
        let raw = vec![
            2, 0, 255, 255, 10, 0, 0, 55, 4, 0, 0, 1, 192, 3, 0, 0, 17, 18, 5, 0, 0, 143, 5, 0, 0,
        ];
        let saved = MacroSection::from_saved(1, raw).unwrap();
        let skills = saved.auto_skills().unwrap();
        assert_eq!(skills.attack.skills, [(0, 1079), (1, 960)]);
        assert_eq!(skills.buff.skills, [(0, 1423)]);
        assert_eq!(skills.buff.gear, [17, 18]);
        assert!(skills.changes(&skills).is_none());
        let Some(MacroRequest::SaveConfig { config_bytes, .. }) = skills.changes(&Default::default()) else {
            panic!()
        };
        assert_eq!(MacroSection::merge_update(1, &config_bytes, None), Some(saved.clone()));
        let mut edited = skills.clone();
        edited.attack.skills.clear();
        edited.attack.gear[0] = 21;
        let Some(MacroRequest::SaveConfig { config_bytes, .. }) = edited.changes(&skills) else {
            panic!()
        };
        assert_eq!(config_bytes, [2, 0, 0, 21, 2, 1, 0, 0]);
        assert_eq!(
            MacroSection::merge_update(1, &config_bytes, Some(&saved))
                .unwrap()
                .auto_skills(),
            Some(edited)
        );
    }
    #[test]
    fn hunting_edit_preserves_unexposed_fields() {
        let mut v = HuntConfig([1, 1, 2, 0, 0, 0, 1, 0, 1, 7, 0, 0]);
        v.0[0] = 3;
        let MacroRequest::SaveConfig { config_bytes, .. } = v.request() else {
            panic!()
        };
        assert_eq!(
            MacroSection::merge_update(2, &config_bytes, None)
                .unwrap()
                .hunt_config(),
            Some(v)
        );
    }
}
