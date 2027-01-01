use crate::persistence::ApplyToDatabase;
use async_trait::async_trait;
use bevy::prelude::*;
use silkroad_data::skilldata::RefSkillData;
use silkroad_game_base::{Change, ChangeTracked, MergeResult};
use silkroad_protocol::skill::HotbarItem;
use sqlx::{PgPool, QueryBuilder};
use std::collections::HashMap;
use std::mem;

#[derive(Component)]
pub(crate) struct SkillBook {
    skills: HashMap<u32, u8>,
    new_skills: Vec<(u32, u8)>, // u32 should be more like RefId(u32)
}

impl SkillBook {
    pub(crate) fn new(skills: &[(u32, u8)]) -> Self {
        Self {
            skills: skills.iter().copied().collect(),
            new_skills: Vec::new(),
        }
    }

    pub(crate) fn knows_rank(&self, group: u32, rank: u8) -> bool {
        rank > 0 && self.skills.get(&group).is_some_and(|&known| rank <= known)
    }

    pub(crate) fn next_rank(&self, group: u32, rank: u8) -> bool {
        self.skills.get(&group).copied().unwrap_or(0).checked_add(1) == Some(rank)
    }

    pub(crate) fn learn_skill(&mut self, skill: &'static RefSkillData) {
        self.skills.insert(skill.group, skill.level);
        self.new_skills.push((skill.group, skill.level));
    }

    /// Apply a rank that is stored already. Nothing is saved again.
    pub(crate) fn set_stored_rank(&mut self, group: u32, rank: u8) {
        if rank == 0 {
            self.skills.remove(&group);
        } else {
            self.skills.insert(group, rank);
        }
    }

    pub(crate) fn entries(&self) -> impl Iterator<Item = (u32, u8)> + '_ {
        self.skills.iter().map(|(&group, &level)| (group, level))
    }

    pub(crate) fn has_required_skills_for(&self, skill: &RefSkillData) -> bool {
        skill
            .required_skills
            .iter()
            .filter(|skill| skill.group != 0)
            .all(|required_skill| self.skills.get(&required_skill.group).copied().unwrap_or(0) >= required_skill.level)
    }
}

pub(crate) struct LearnedSkill(u32, u8);

impl Change for LearnedSkill {
    fn merge(self, other: Self) -> MergeResult<Self> {
        if other.0 == self.0 {
            MergeResult::Merged(other)
        } else {
            MergeResult::Unchanged(self, other)
        }
    }
}

impl ChangeTracked for SkillBook {
    type ChangeItem = LearnedSkill;

    fn changes(&mut self) -> Vec<Self::ChangeItem> {
        mem::take(&mut self.new_skills)
            .into_iter()
            .map(|s| LearnedSkill(s.0, s.1))
            .collect::<Vec<_>>()
    }
}

#[async_trait]
impl ApplyToDatabase for LearnedSkill {
    async fn apply(&self, character_id: u32, pool: &PgPool) -> Result<(), sqlx::Error> {
        let mut tx=pool.begin().await?;
        sqlx::query!(
            "INSERT INTO character_skills(character_id, skill_group_id, level) VALUES($1, $2, $3) ON CONFLICT(skill_group_id, character_id) DO UPDATE SET level = EXCLUDED.level",
            character_id as i32,
            self.0 as i32,
            self.1 as i16
        )
        .execute(&mut *tx)
        .await?;
        crate::game::macro_settings::hunt::ranks::upgrade(&mut tx,character_id as i32,self.0,self.1).await?;
        tx.commit().await
    }
}

#[derive(Component)]
pub(crate) struct Hotbar {
    rows: [Option<(u8, u32)>; 256],
    changed: bool,
}

impl Default for Hotbar {
    fn default() -> Self {
        Hotbar {
            rows: [None; 256],
            changed: false,
        }
    }
}

impl Hotbar {
    pub fn from_list(list: &[(u8, u8, u32)]) -> Self {
        let mut hotbar = Self::default();

        for (slot, kind, data) in list {
            hotbar.rows[*slot as usize] = Some((*kind, *data));
        }

        hotbar
    }

    pub fn used_entries(&self) -> impl Iterator<Item = (u8, u8, u32)> + use<'_> {
        self.rows
            .iter()
            .enumerate()
            .filter_map(|(i, entry)| entry.map(|(kind, data)| (i as u8, kind, data)))
    }

    /// Clear every entry of one kind.
    pub fn forget(&mut self, kind: u8) {
        for row in self.rows.iter_mut().filter(|row| row.is_some_and(|(shown, _)| shown == kind)) {
            (*row, self.changed) = (None, true);
        }
    }

    pub fn as_list(&self) -> Vec<(u8, u8, u32)> {
        self.used_entries().collect()
    }

    pub fn update_entries(&mut self, slots: &[HotbarItem]) {
        self.changed = true;
        for i in 0..self.rows.len() {
            self.rows[i] = None;
        }
        for HotbarItem {
            slot,
            action_flag,
            action_data,
        } in slots
        {
            self.rows[*slot as usize] = Some((*action_flag, *action_data));
        }
    }
}

pub enum HotbarChange {
    None,
    NewContent(Vec<(u8, u8, u32)>),
}

impl ChangeTracked for Hotbar {
    type ChangeItem = HotbarChange;

    fn changes(&mut self) -> Vec<Self::ChangeItem> {
        let changed = self.changed;
        self.changed = false;
        if changed {
            vec![HotbarChange::NewContent(self.as_list())]
        } else {
            vec![HotbarChange::None]
        }
    }
}

pub struct HotbarContent(Vec<(u8, u8, u32)>);

impl Change for HotbarChange {
    fn merge(self, other: Self) -> MergeResult<Self> {
        let result = match (self, other) {
            (_, HotbarChange::NewContent(content)) => HotbarChange::NewContent(content),
            (HotbarChange::NewContent(content), HotbarChange::None) => HotbarChange::NewContent(content),
            (HotbarChange::None, HotbarChange::None) => HotbarChange::None,
        };
        MergeResult::Merged(result)
    }
}

#[async_trait]
impl ApplyToDatabase for HotbarChange {
    async fn apply(&self, character_id: u32, pool: &PgPool) -> Result<(), sqlx::Error> {
        let HotbarChange::NewContent(changes) = self else {
            return Ok(());
        };

        let mut tx = pool.begin().await?;
        sqlx::query!(
            "DELETE FROM hotbar_entries WHERE character_id = $1",
            character_id as i32,
        )
        .execute(&mut *tx)
        .await?;

        if !changes.is_empty() {
            let mut query_builder = QueryBuilder::new("INSERT INTO hotbar_entries(character_id, slot, kind, data) ");
            query_builder.push_values(changes.iter(), |mut builder, (slot, kind, data)| {
                builder
                    .push_bind(character_id as i32)
                    .push_bind(*slot as i16)
                    .push_bind(*kind as i16)
                    .push_bind(*data as i32);
            });
            query_builder.build().execute(&mut *tx).await?;
        }
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod hotbar_tests {
    use super::*;

    #[tokio::test]
    #[ignore = "requires local Postgres, uses a temporary table only"]
    async fn shared_hotbar_round_trip() -> Result<(), sqlx::Error> {
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1)
            .connect(&std::env::var("DATABASE_URL").unwrap()).await?;
        sqlx::query("CREATE TEMP TABLE hotbar_entries (LIKE public.hotbar_entries INCLUDING ALL)")
            .execute(&pool).await?;
        let mut bar = Hotbar::default();
        let entries: Vec<_> = (0..90).map(|slot| HotbarItem {
            slot, action_flag: if slot % 2 == 0 {73} else {70}, action_data: if slot % 2 == 0 {1288} else {22}
        }).collect();
        for n in [90, 13, 1, 0] {
            bar.update_entries(&entries[..n]);
            assert_eq!(HotbarItem::wire_size(&entries[..n]), 1 + 6*n as u32);
            bar.changes().pop().unwrap().apply((-100_i32) as u32, &pool).await?;
            let rows: Vec<(i16,i16,i32)> = sqlx::query_as("SELECT slot,kind,data FROM pg_temp.hotbar_entries WHERE character_id=-100 ORDER BY slot")
                .fetch_all(&pool).await?;
            let saved: Vec<_> = rows.into_iter().map(|(s,k,d)|(s as u8,k as u8,d as u32)).collect();
            let restored = Hotbar::from_list(&saved);
            assert_eq!(restored.as_list(), bar.as_list());
            assert_eq!(saved.len(), n);
            if n > 0 { assert_eq!(saved[0], (0,73,1288)); }
        }
        Ok(())
    }
}
