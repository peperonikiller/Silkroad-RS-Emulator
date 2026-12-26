//! The learned list, hotbar and Auto-Skills panel must refer to the same
//! skill IDs. A stored skill is one group and rank, not a list of its hits.
use crate::comp::skill::Hotbar;
use silkroad_data::skilldata::RefSkillData;
use silkroad_protocol::character::{MacroRequest, MacroStatus};
use silkroad_protocol::macro_settings::MacroSection;
use silkroad_protocol::skill::{HotbarItem, SkillData};
use std::collections::{HashMap, HashSet};

pub(super) struct SpawnSkills {
    pub(super) learned: Vec<SkillData>,
    current: HashMap<u32, u32>,
}

impl SpawnSkills {
    pub(super) fn new(book: &[(u32, u8)], catalog: &[RefSkillData], follow_up: impl Fn(u32) -> bool) -> Self {
        let mut groups = HashMap::new();
        for &(group, level) in book {
            if level > 0 {
                groups.insert(group, (level, None, false));
            }
        }
        // Match the exclusions in mastery::learn_skill. Combo hits can have
        // the same group AND level as the learnable initiating skill.
        let mut ranks = Vec::new();
        for skill in catalog {
            let Some((level, id, upgradable)) = groups.get_mut(&skill.group) else {
                continue;
            };
            if skill.mastery.is_none() || follow_up(skill.ref_id) || crate::game::revival::is_followup(&skill.id) {
                continue;
            }
            if skill.level == *level {
                id.get_or_insert(skill.ref_id);
            }
            *upgradable |= skill.level > *level;
            ranks.push((skill.ref_id, skill.group));
        }
        let current = ranks
            .into_iter()
            .filter_map(|(id, group)| Some((id, groups[&group].1?)))
            .collect();
        let learned = book
            .iter()
            .filter_map(|(group, _)| {
                let (_, id, upgradable) = groups.remove(group)?;
                Some(SkillData::new(id?, u8::from(upgradable)))
            })
            .collect();
        Self { learned, current }
    }

    pub(super) fn shortcuts(&self, hotbar: &Hotbar) -> Vec<HotbarItem> {
        hotbar
            .used_entries()
            .map(|(slot, action_flag, data)| {
                // Unknown client actions can be special skills outside the book.
                let action_data = if action_flag == HotbarItem::SKILL {
                    self.current.get(&data).copied().unwrap_or(data)
                } else {
                    data
                };
                HotbarItem {
                    slot,
                    action_flag,
                    action_data,
                }
            })
            .collect()
    }

    /// Project a copy only. A failed or interrupted drag must not rewrite the
    /// character's saved settings. Preserve gear, slot numbers and list order.
    pub(super) fn macros(&self, mut status: MacroStatus) -> MacroStatus {
        if let MacroStatus::Possible(_, sections) = &mut status {
            for section in sections {
                let Some(old) = section.auto_skills() else { continue };
                let mut updated = old.clone();
                for set in [&mut updated.attack, &mut updated.buff] {
                    let mut slots = HashSet::new();
                    let mut seen = HashSet::new();
                    set.skills.retain_mut(|(slot, id)| {
                        let Some(&current) = self.current.get(id) else {
                            return false;
                        };
                        if slots.contains(slot) || !seen.insert(current) {
                            return false;
                        }
                        slots.insert(*slot);
                        *id = current;
                        true
                    });
                }
                if let Some(MacroRequest::SaveConfig { config_bytes, .. }) = updated.changes(&old) {
                    *section = MacroSection::merge_update(1, &config_bytes, Some(section))
                        .expect("projected lists only remove or replace existing entries");
                }
            }
        }
        status
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::status::tests::dummy_skill;
    use silkroad_data::skilldata::SkillType;
    use silkroad_protocol::macro_settings::{AutoSkills, PotionConfig};

    fn rank(group: u32, level: u8, id: u32) -> RefSkillData {
        let mut s = dummy_skill(SkillType::Action, vec![]);
        s.group = group;
        s.level = level;
        s.ref_id = id;
        s.mastery = std::num::NonZeroU16::new(257);
        s
    }

    fn book() -> SpawnSkills {
        let mut catalog = vec![
            rank(5, 9, 509),
            rank(5, 9, 999),
            rank(5, 1, 501),
            rank(5, 10, 510),
            rank(6, 1, 601),
            rank(7, 1, 701),
        ];
        catalog[0].next_in_chain = std::num::NonZeroU32::new(999);
        catalog[5].mastery = None;
        catalog.reverse();
        let hits = crate::agent::chain::follow_ups(catalog.iter());
        SpawnSkills::new(&[(5, 9), (6, 1), (7, 1), (8, 1)], &catalog, |id| hits.contains(&id))
    }

    #[test]
    fn acquired_skills_and_shortcuts_share_the_learned_rank() {
        let view = book();
        assert_eq!(
            view.learned.iter().map(|s| (s.id, s.flag)).collect::<Vec<_>>(),
            [(509, 1), (601, 0)]
        );
        let bar = Hotbar::from_list(&[
            (1, HotbarItem::SKILL, 501),
            (2, HotbarItem::INVENTORY, 501),
            (3, 72, 501),
        ]);
        let rows = view.shortcuts(&bar);
        assert_eq!(rows.iter().map(|s| s.action_data).collect::<Vec<_>>(), [509, 501, 501]);
        assert_eq!(bar.as_list()[0].2, 501);
    }

    fn save(settings: &AutoSkills, old: Option<&MacroSection>) -> MacroSection {
        let previous = old.and_then(MacroSection::auto_skills).unwrap_or_default();
        let Some(MacroRequest::SaveConfig { config_bytes, .. }) = settings.changes(&previous) else {
            panic!()
        };
        MacroSection::merge_update(1, &config_bytes, old).unwrap()
    }

    fn project(saved: &MacroSection) -> MacroSection {
        let potion = PotionConfig::default().snapshot(true);
        let status = MacroStatus::Possible(7, vec![potion.clone(), saved.clone()]);
        let MacroStatus::Possible(7, mut sections) = book().macros(status) else {
            panic!()
        };
        assert_eq!(sections[0], potion);
        sections.pop().unwrap()
    }

    #[test]
    fn occupied_slot_replacement_survives_reentry_without_mutating_saved_rows() {
        let mut initial = AutoSkills::default();
        initial.attack.gear = [17, 255];
        initial.attack.skills = vec![(0, 601)];
        initial.buff.skills = vec![(3, 501)];
        let previous = save(&initial, None);
        let restored = project(&previous);
        let mut edit = restored.auto_skills().unwrap();
        assert_eq!(edit.buff.skills, [(3, 509)]);
        edit.attack.skills[0] = (0, 509);
        let saved = save(&edit, Some(&previous));
        assert_eq!(project(&saved).auto_skills(), Some(edit));
        assert_eq!(project(&restored), restored);
        assert_eq!(previous.auto_skills(), Some(initial));
        assert!(MacroSection::merge_update(1, &[2, 0, 2, 5, 0, 0], Some(&previous)).is_none());
        assert_eq!(project(&previous), restored);
    }

    #[test]
    fn legacy_lists_omit_stale_ids_extra_hits_and_duplicate_slots_without_moving_survivors() {
        let mut old = AutoSkills::default();
        old.attack.skills = vec![(0, 501), (1, 509), (0, 601), (4, 999), (5, 601), (6, 701)];
        old.buff.skills = vec![(0, 999)];
        let cfg = project(&save(&old, None)).auto_skills().unwrap();
        assert_eq!(cfg.attack.skills, [(0, 509), (5, 601)]);
        assert!(cfg.buff.skills.is_empty());
    }

    #[test]
    #[ignore = "requires SILKROAD_MEDIA_PK2 from 1.696"]
    fn packed_spear_book_exposes_only_learned_combo_starters() {
        let catalog = crate::world::packed_test_skills();
        let hits = crate::agent::chain::follow_ups(catalog.iter());
        let mut groups = std::collections::BTreeMap::new();
        for skill in catalog
            .iter()
            .filter(|s| s.id.starts_with("SKILL_CH_SPEAR_") && s.mastery.is_some() && !hits.contains(&s.ref_id))
        {
            groups
                .entry(skill.group)
                .and_modify(|r: &mut u8| *r = (*r).max(skill.level))
                .or_insert(skill.level);
        }
        let wolf = SpawnSkills::new(&[(196, 9)], catalog, |id| hits.contains(&id));
        assert_eq!(wolf.learned.len(), 1);
        assert_eq!(wolf.learned[0].id, 708);
        assert_eq!(wolf.current.get(&41), Some(&708));
        assert_eq!(catalog.find_id(708).unwrap().consumed_mp, 94);
        let learned = groups.into_iter().collect::<Vec<_>>();
        let view = SpawnSkills::new(&learned, catalog, |id| hits.contains(&id));
        let old = catalog
            .iter()
            .filter(|s| learned.iter().any(|&(g, level)| s.group == g && s.level <= level))
            .count();
        println!("Spear rows before {old}, after {}", view.learned.len());
        assert!(old > learned.len() && learned.len() > 1);
        assert_eq!(view.learned.len(), learned.len());
        for (s, &(group, rank)) in view.learned.iter().zip(&learned) {
            let row = catalog.find_id(s.id).unwrap();
            assert_eq!((row.group, row.level, s.flag), (group, rank, 0));
            assert!(!hits.contains(&row.ref_id));
        }
    }
}
