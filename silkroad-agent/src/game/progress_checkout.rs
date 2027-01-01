//! Skill, mastery, recipe and event count changes that share a transaction with the bag.
use super::*;
use crate::comp::skill::SkillBook;
use crate::game::boosters::{Boost, Boosters};
use crate::game::crafting::KnownRecipes;
use crate::game::events::claims::{Claim, Claims};
use crate::game::collection::Talisman;
use crate::game::quest::QuestJournal;
use crate::game::stall::Decoration;
use silkroad_agent_persistence::SavedStats;

/// The new values are complete, not differences, so that the stored state
/// equals the live state from which the change was planned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::game) enum Progress {
    /// Five points, from a potion of the bag or from the one that the energy of life lends.
    Berserk { from: u8, lent: bool },
    Skill { group: u32, from: u8, to: u8, refund: u32, sp: u32 },
    Mastery { mastery: u32, to: u8, refund: u32, sp: u32 },
    /// All learned skills with their ranks, and all masteries. See `withdrawal::recall`.
    Reset { skills: Vec<(u32, u8)>, masteries: Vec<u32>, refund: u32, sp: u32 },
    Recipe { recipe: u32 },
    /// The recipe rests until this time in Unix seconds.
    RecipeUsed { recipe: u32, ready_at: i64 },
    Event(Claim),
    Styria(crate::game::jobs::Gain),
    Boost(Vec<Boost>),
    StallDecoration(Decoration),
    Talisman(Talisman),
    /// Strength and intelligence that become free points again, and the values that remain.
    Stats { strength: u16, intelligence: u16, left: SavedStats },
}

pub(super) type ProgressParts = (
    Option<&'static mut SkillBook>,
    Option<&'static mut MasteryKnowledge>,
    Option<&'static mut SP>,
    Option<&'static mut KnownRecipes>,
    Option<&'static mut Claims>,
    Option<&'static mut Boosters>,
    Option<&'static mut Decoration>,
    Option<&'static mut QuestJournal>,
    Option<&'static mut crate::game::jobs::Career>,
);

impl Progress {
    pub(super) fn moves_points(&self) -> bool {
        matches!(self, Self::Skill { .. } | Self::Mastery { .. } | Self::Reset { .. })
    }

    /// False when the stored state is not the one that the change was planned for.
    pub(super) async fn write(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        character: i32,
    ) -> Result<bool, sqlx::Error> {
        if let Self::Event(claim) = self {
            return claim.write(&mut **tx, character).await;
        }
        if let Self::Boost(boosts) = self {
            let now = current_unix_ms();
            for boost in boosts {
                if !boost.write(&mut **tx, character, now).await? {
                    return Ok(false);
                }
            }
            return Ok(true);
        }
        if let Self::Reset { skills, masteries, sp, .. } = self {
            let (groups, ranks): (Vec<i32>, Vec<i16>) =
                skills.iter().map(|&(group, rank)| (group as i32, i16::from(rank))).unzip();
            let gone = sqlx::query(
                "DELETE FROM character_skills WHERE character_id = $1
                 AND (skill_group_id, level) IN (SELECT * FROM UNNEST($2::int[], $3::smallint[]))",
            )
            .bind(character).bind(&groups).bind(&ranks).execute(&mut **tx).await?;
            if gone.rows_affected() != skills.len() as u64 {
                return Ok(false);
            }
            // Mastery levels are saved now and then, so the rows can be older.
            let ids: Vec<i32> = masteries.iter().map(|&id| id as i32).collect();
            sqlx::query(
                "INSERT INTO character_masteries(character_id, mastery_id, level) SELECT $1, id, 0 FROM UNNEST($2::int[]) AS id
                 ON CONFLICT(character_id, mastery_id) DO UPDATE SET level = 0",
            )
            .bind(character).bind(&ids).execute(&mut **tx).await?;
            let paid = sqlx::query("UPDATE characters SET sp = $2 WHERE id = $1")
                .bind(character).bind(*sp as i32).execute(&mut **tx).await?;
            return Ok(paid.rows_affected() == 1);
        }
        let changed = match *self {
            Self::Styria(gain) => {
                sqlx::query("UPDATE character_jobs SET level=$1, exp=$2 WHERE character_id=$3 AND level=$4 AND exp=$5")
                    .bind(i16::from(gain.after.0)).bind(gain.after.1 as i64).bind(character)
                    .bind(i16::from(gain.before.0)).bind(gain.before.1 as i64).execute(&mut **tx).await?
            },
            Self::Berserk { from, lent } => {
                if lent && !crate::game::boosters::write_refill(&mut **tx, character, current_unix_ms()).await? {
                    return Ok(false);
                }
                sqlx::query(
                    "UPDATE characters SET berserk_points = 5
                     WHERE id = $1 AND berserk_points = $2 AND berserk_points < 5",
                )
                .bind(character)
                .bind(i16::from(from))
                .execute(&mut **tx)
                .await?
            },
            Self::Skill { group, from, to: 0, .. } => {
                sqlx::query("DELETE FROM character_skills WHERE character_id = $1 AND skill_group_id = $2 AND level = $3")
                    .bind(character)
                    .bind(group as i32)
                    .bind(i16::from(from))
                    .execute(&mut **tx)
                    .await?
            },
            Self::Skill { group, from, to, .. } => {
                sqlx::query(
                    "UPDATE character_skills SET level = $4
                     WHERE character_id = $1 AND skill_group_id = $2 AND level = $3",
                )
                .bind(character)
                .bind(group as i32)
                .bind(i16::from(from))
                .bind(i16::from(to))
                .execute(&mut **tx)
                .await?
            },
            // Mastery levels are saved now and then, so the row can be older.
            Self::Mastery { mastery, to, .. } => {
                sqlx::query(
                    "INSERT INTO character_masteries(character_id, mastery_id, level) VALUES ($1, $2, $3)
                     ON CONFLICT(character_id, mastery_id) DO UPDATE SET level = EXCLUDED.level",
                )
                .bind(character)
                .bind(mastery as i32)
                .bind(i16::from(to))
                .execute(&mut **tx)
                .await?
            },
            Self::Recipe { recipe } => {
                sqlx::query("INSERT INTO character_recipes(character_id, recipe_id) VALUES ($1, $2) ON CONFLICT DO NOTHING")
                    .bind(character)
                    .bind(recipe as i32)
                    .execute(&mut **tx)
                    .await?
            },
            // Two crafts of one rest would find the row in use here.
            Self::RecipeUsed { recipe, ready_at } => {
                sqlx::query(
                    "UPDATE character_recipes SET ready_at = $3
                     WHERE character_id = $1 AND recipe_id = $2 AND ready_at <= $4",
                )
                .bind(character)
                .bind(recipe as i32)
                .bind(ready_at)
                .bind(chrono::Utc::now().timestamp())
                .execute(&mut **tx)
                .await?
            },
            Self::StallDecoration(Decoration(item)) => {
                sqlx::query(
                    "INSERT INTO character_stall_decorations(character_id, item_ref_id) VALUES ($1, $2)
                     ON CONFLICT (character_id) DO UPDATE SET item_ref_id = excluded.item_ref_id",
                )
                .bind(character)
                .bind(item as i32)
                .execute(&mut **tx)
                .await?
            },
            // The stats are saved now and then, so the row can be older.
            Self::Stats { left, .. } => {
                sqlx::query("UPDATE characters SET strength = $2, intelligence = $3, stat_points = $4 WHERE id = $1")
                    .bind(character)
                    .bind(left.strength as i16)
                    .bind(left.intelligence as i16)
                    .bind(left.points as i16)
                    .execute(&mut **tx)
                    .await?
            },
            // A page that is in the book already changes no row.
            Self::Talisman(talisman) => {
                sqlx::query(
                    "INSERT INTO character_collections AS book (character_id, theme, pages) VALUES ($1, $2, $3)
                     ON CONFLICT (character_id, theme) DO UPDATE SET pages = book.pages | excluded.pages
                     WHERE book.pages & excluded.pages = 0",
                )
                .bind(character)
                .bind(talisman.theme as i16)
                .bind(talisman.bit() as i32)
                .execute(&mut **tx)
                .await?
            },
            Self::Event(_) | Self::Boost(_) | Self::Reset { .. } => return Ok(false),
        };
        if changed.rows_affected() != 1 {
            return Ok(false);
        }
        if let Self::Skill { sp, .. } | Self::Mastery { sp, .. } = *self {
            let paid = sqlx::query("UPDATE characters SET sp = $2 WHERE id = $1")
                .bind(character)
                .bind(sp as i32)
                .execute(&mut **tx)
                .await?;
            return Ok(paid.rows_affected() == 1);
        }
        Ok(true)
    }

    /// Skill points that the player gained meanwhile stay, so add the refund.
    pub(super) fn apply(
        self,
        (skills, masteries, points, recipes, claims, boosters, decoration, journal, career): &mut <ProgressParts as bevy::ecs::query::QueryData>::Item<'_, '_>,
        player: Option<&mut Player>,
    ) {
        let refund = match self {
            Self::Styria(gain) => {
                if let Some(job) = career { job.grown(gain); }
                return;
            },
            Self::Berserk { lent, .. } => {
                if let Some(boosters) = boosters.as_mut().filter(|_| lent) {
                    boosters.spend_refill();
                }
                if let Some(player) = player {
                    player.character.berserk_points = 5;
                }
                return;
            },
            Self::Skill { group, to, refund, .. } => {
                if let Some(skills) = skills {
                    skills.set_stored_rank(group, to);
                }
                refund
            },
            Self::Mastery { mastery, to, refund, .. } => {
                if let Some(masteries) = masteries {
                    masteries.set_stored_level(mastery, to);
                }
                refund
            },
            Self::Reset { skills: gone, masteries: lowered, refund, .. } => {
                if let Some(skills) = skills {
                    for (group, _) in gone {
                        skills.set_stored_rank(group, 0);
                    }
                }
                if let Some(masteries) = masteries {
                    for mastery in lowered {
                        masteries.set_stored_level(mastery, 0);
                    }
                }
                refund
            },
            Self::Recipe { recipe } => {
                if let Some(recipes) = recipes {
                    recipes.learn(recipe);
                }
                return;
            },
            Self::StallDecoration(new) => {
                if let Some(shown) = decoration {
                    **shown = new;
                }
                return;
            },
            Self::Talisman(talisman) => {
                if let Some(journal) = journal {
                    journal.book.put(talisman);
                }
                return;
            },
            Self::RecipeUsed { recipe, ready_at } => {
                if let Some(recipes) = recipes {
                    recipes.rest(recipe, ready_at);
                }
                return;
            },
            // `checkout::finish` holds the stats.
            Self::Stats { .. } => return,
            Self::Event(claim) => {
                if let Some(claims) = claims {
                    claims.record(claim);
                }
                return;
            },
            Self::Boost(boosts) => {
                if let Some(boosters) = boosters {
                    boosters.start(boosts);
                }
                return;
            },
        };
        if let Some(points) = points.as_mut().filter(|_| refund > 0) {
            points.gain(refund);
        }
    }
}

#[cfg(test)]
#[path = "progress_checkout_tests.rs"]
mod tests;
