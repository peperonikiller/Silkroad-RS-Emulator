//! The subscription runs in real time. Only monster combat spends the daily allowance.
use super::*;
use crate::{
    comp::{monster::Monster, GameEntity},
    event::DamageReceiveEvent,
    ext::ActionIdCounter,
    sync::{SynchronizationCollector, Update as SyncUpdate},
};
use silkroad_data::{skilldata::RefSkillData, DataMap, FileError};
use silkroad_protocol::world::{SingleBuffRemoved, TimedItemBuffAdded};
use std::{
    collections::HashMap,
    io::{Read, Seek},
    sync::OnceLock,
};

const DAY: i64 = 86_400_000;
const BATTLE: i64 = 20_000;
#[derive(Clone, Copy, Debug)]
pub(super) struct Ticket {
    pub(super) kind: Kind,
    pub(super) period: i64,
    pub(super) daily: i64,
    pub(super) xp: u32,
    pub(super) sp: u32,
    icon: u32,
    skill: Option<u32>,
}
static TABLE: OnceLock<HashMap<u32, Ticket>> = OnceLock::new();

pub(crate) fn load(
    media: &pk2_sync::sync::Pk2<impl Read + Seek>,
    items: &DataMap<RefItemData>,
    skills: &DataMap<RefSkillData>,
) -> Result<(), FileError> {
    let mut map = HashMap::new();
    crate::game::attendance::rewards::rows(media, "itemdata.txt", |r| {
        if r.len() < 127 {
            return;
        }
        if r[9..12] != ["3", "3", "13"] || !matches!(r[12], "4" | "5" | "14") {
            return;
        }
        let Some(item) = items.find_code(r[2]) else { return };
        let package = item.common.type_id == PACKAGE;
        if !package && !matches!(item.common.type_id, TypeId(3, 3, 13, 4 | 5)) {
            return;
        }
        let code = |tag: &str| {
            r[119..=125]
                .iter()
                .find_map(|s| s.split_once(tag)?.1.split_once(']').map(|(c, _)| c.trim()))
        };
        let buff = code("[USU1:").filter(|s| s.contains("_APRU_"));
        let skill = buff.and_then(|s| skills.find_code(s)).map(|s| s.ref_id);
        if buff.is_some() && skill.is_none() {
            return;
        }
        let part = if package {
            code("[UIU1:").and_then(|id| items.find_code(id))
        } else {
            Some(item)
        };
        let (kind, daily, xp, sp, icon) = match part {
            Some(p) if matches!(p.common.type_id, TypeId(3, 3, 13, 4 | 5)) => {
                let daily = p.params[2] as i64;
                let xp = p.params[3];
                let sp = p.extra_params[0];
                if !(1..=65_535_000).contains(&daily) || !(0..=1000).contains(&xp) || !(1..=1000).contains(&sp) {
                    return;
                }
                (
                    if xp == 0 { Kind::SkillTime } else { Kind::Time },
                    daily,
                    xp as u32,
                    sp as u32,
                    p.common.ref_id,
                )
            },
            None if skill.is_some() && r[2].contains("EXPERT_PACKAGE") => (Kind::Expert, 0, 0, 0, 0),
            _ => return,
        };
        if !(1..=31_536_000).contains(&item.params[0]) {
            return;
        }
        map.insert(
            item.common.ref_id,
            Ticket {
                kind,
                daily,
                xp,
                sp,
                period: item.params[0] as i64 * 1000,
                icon,
                skill,
            },
        );
    })?;
    let _ = TABLE.set(map);
    Ok(())
}
pub(super) fn get(id: u32) -> Option<Ticket> {
    TABLE.get()?.get(&id).copied()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Budget {
    // Day number since activation, milliseconds spent today, yesterday's remaining balance,
    // and the last monster strike. Only the last strike's unaccounted tail is projected.
    pub(super) day: i64,
    pub(super) spent: i64,
    pub(super) carry: i64,
    pub(super) hit: i64,
}
impl Budget {
    fn spend(&mut self, delta: i64, daily: i64) {
        let old = delta.min(self.carry);
        self.carry -= old;
        self.spent = (self.spent + delta - old).min(daily);
    }
    fn at(mut self, start: i64, now: i64, daily: i64) -> Self {
        let day = (now - start).max(0) / DAY;
        let boundary = start + day * DAY;
        let last = self.hit;
        let end = now.min(last + BATTLE);
        if day > self.day {
            if last > 0 && day == self.day + 1 {
                self.spend((end.min(boundary) - last).max(0), daily)
            }
            self.carry = if day == self.day + 1 { daily - self.spent } else { daily };
            self.day = day;
            self.spent = 0;
        }
        if last > 0 {
            self.spend((end - last.max(boundary)).max(0), daily)
        }
        self
    }
}
impl Boost {
    fn clock(&self, t: Ticket, now: i64) -> Budget {
        self.budget.at(self.until - t.period, now, t.daily)
    }
    /// Nothing is left of the hours that the ticket has for today.
    pub(super) fn exhausted(&self, now: i64) -> bool {
        get(self.item).is_some_and(|ticket| {
            let clock = self.clock(ticket, now);
            clock.spent >= ticket.daily && clock.carry == 0
        })
    }
    pub(super) fn bonus(&self, kind: Kind, now: i64) -> u32 {
        if self.until <= now {
            return 0;
        }
        if self.kind == kind {
            return self.percent;
        }
        if !matches!(self.kind, Kind::Time | Kind::SkillTime) {
            return 0;
        }
        let Some(t) = get(self.item) else { return 0 };
        let c = self.clock(t, now);
        if c.spent >= t.daily && c.carry == 0 {
            return 0;
        }
        match kind {
            Kind::Experience => t.xp,
            Kind::SkillExperience => t.sp,
            _ => 0,
        }
    }
    pub(super) fn display(&self, now: i64, client: &Client) -> bool {
        if !matches!(self.kind, Kind::Time | Kind::SkillTime | Kind::Expert) {
            return false;
        }
        let Some(t) = get(self.item) else { return true };
        if t.icon == 0 {
            return true;
        }
        let c = self.clock(t, now);
        let seconds = ((self.until - now).max(0) as u64).div_ceil(1000) as u32;
        let left = |ms: i64| {
            if seconds == 0 {
                0
            } else {
                (ms.max(0) as u64).div_ceil(1000) as u16
            }
        };
        let (item, today, carried) = (t.icon, left(t.daily - c.spent), left(c.carry));
        client.send(if self.kind == Kind::SkillTime {
            BoosterIcon::SkillTime {
                item,
                seconds,
                today,
                carried,
            }
        } else {
            BoosterIcon::Time {
                item,
                seconds,
                today,
                carried,
            }
        });
        true
    }
}
pub(super) fn incompatible(a: &Boost, b: &Boost) -> bool {
    use Kind::*;
    if a.kind == b.kind {
        return !a.kind.replaceable();
    }
    let pair = (a.kind, b.kind);
    if matches!(pair, (Berserk, _) | (_, Berserk)) {
        return false;
    }
    if matches!(
        pair,
        (Experience | SkillExperience, Time | SkillTime) | (Time | SkillTime, Experience | SkillExperience)
    ) {
        return true;
    }
    if matches!(pair, (Expert, Time) | (Time, Expert)) {
        return [a, b]
            .into_iter()
            .any(|b| b.kind == Time && get(b.item).is_some_and(|t| t.skill.is_some()));
    }
    if matches!(pair, (Time, SkillTime) | (SkillTime, Time)) {
        return [a, b]
            .into_iter()
            .any(|b| b.kind == Time && get(b.item).is_some_and(|t| t.skill.is_some()));
    }
    false
}

// Save absolute snapshots in the same queue as consumption and logout. A maximum of one
// hit per player per frame counts, including a blow against several monsters at once.
pub(super) fn combat(
    mut hits: MessageReader<DamageReceiveEvent>,
    monsters: Query<(), With<Monster>>,
    mut players: Query<(&Player, &mut Boosters)>,
    pool: Res<DbPool>,
    tasks: Res<TaskCreator>,
    mut writes: ResMut<ProgressionWrites>,
) {
    let now = current_unix_ms();
    for hit in hits.read() {
        let (a, b) = (hit.source.0, hit.target.0);
        let who = if monsters.contains(a) {
            b
        } else if monsters.contains(b) {
            a
        } else {
            continue;
        };
        let Ok((player, mut boosters)) = players.get_mut(who) else {
            continue;
        };
        for boost in &mut boosters.running {
            if !matches!(boost.kind, Kind::Time | Kind::SkillTime) || boost.until <= now || boost.budget.hit >= now {
                continue;
            }
            let Some(t) = get(boost.item) else { continue };
            let mut c = boost.clock(t, now);
            if c.spent >= t.daily && c.carry == 0 {
                continue;
            }
            c.hit = now;
            boost.budget = c;
            let (id, kind, until) = (player.character.id as i32, boost.kind as i16, boost.until);
            let db = (**pool).clone();
            writes.save(&tasks, player.user.id, "ticket battle", move || {
                let db = db.clone();
                async move {
                    sqlx::query(
                        "UPDATE character_boosters SET ticket_day=$4,ticket_spent=$5,ticket_carry=$6,ticket_hit=$7
                    WHERE character_id=$1 AND kind=$2 AND expires_at_ms=$3 AND ticket_hit<$7",
                    )
                    .bind(id)
                    .bind(kind)
                    .bind(until)
                    .bind(c.day)
                    .bind(c.spent)
                    .bind(c.carry)
                    .bind(c.hit)
                    .execute(&db)
                    .await?;
                    Ok::<_, sqlx::Error>(())
                }
            });
        }
    }
}

pub(super) fn maintain(
    mut players: Query<(
        Entity,
        &GameEntity,
        &Player,
        &Client,
        &mut Boosters,
        &mut ActiveStatusEffects,
    )>,
    ids: Res<ActionIdCounter>,
    updates: Res<SynchronizationCollector>,
) {
    let now = current_unix_ms();
    for (entity, actor, player, client, mut boosters, mut status) in &mut players {
        if player.character.state != SpawningState::Finished {
            continue;
        }
        let mut refresh = false;
        for b in &boosters.running {
            if !matches!(b.kind, Kind::Time | Kind::SkillTime | Kind::Expert) {
                continue;
            }
            let Some(t) = get(b.item) else { continue };
            if boosters.announced
                && b.until > now
                && (boosters.next_ticket <= now
                    || (b.budget.hit > 0
                        && b.budget.hit + BATTLE <= now
                        && boosters.last_ticket < b.budget.hit + BATTLE))
            {
                b.display(now, client);
                refresh = true;
            }
            let Some(id) = t.skill else { continue };
            let existing = status.buffs.iter().position(|v| v.skill_id == id);
            if b.until <= now {
                if let Some(i) = existing {
                    let token = status.buffs.remove(i).token;
                    updates.send_update(SyncUpdate::update_all(entity, SingleBuffRemoved { count: 1, token }));
                }
                continue;
            }
            let Some(skill) = WorldData::skills().find_id(id) else {
                continue;
            };
            let ms = (b.until - now).clamp(1, i64::from(u32::MAX - 1)) as u32;
            let token = if let Some(i) = existing {
                status.buffs[i].remaining_ms = ms;
                if boosters.announced {
                    continue;
                }
                status.buffs[i].token
            } else {
                let token = ids.next();
                let mut effect = crate::game::status::build_skill_buff(skill, token, 0, 0);
                effect.remaining_ms = ms;
                effect.mods.hit_rate_pct = std::mem::take(&mut effect.mods.hit_rate_flat);
                effect.mods.parry_rate_pct = std::mem::take(&mut effect.mods.parry_rate_flat);
                status.buffs.push(effect);
                token
            };
            updates.send_update(SyncUpdate::update_all(
                entity,
                TimedItemBuffAdded {
                    entity: actor.unique_id,
                    skill_id: id,
                    token,
                    timer_mode: 0,
                    remaining_ms: ms,
                },
            ));
        }
        if refresh || !boosters.announced {
            boosters.last_ticket = now;
            boosters.next_ticket = boosters
                .running
                .iter()
                .filter_map(|b| {
                    let t = get(b.item)?;
                    let start = b.until - t.period;
                    let next = start + ((now - start) / DAY + 1) * DAY;
                    Some(next.min(now + 60_000))
                })
                .min()
                .unwrap_or(i64::MAX);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn battle_consumes_the_union_and_carries_only_yesterday() {
        let start = 1000;
        let daily = 10800000;
        let mut c = Budget {
            hit: start,
            ..Default::default()
        };
        c = c.at(start, start + 5000, daily);
        c.hit = start + 5000;
        assert_eq!(c.at(start, start + 100000, daily).spent, 25000);
        assert_eq!(c.at(start, start + DAY, daily).carry, daily - 25000);
        assert_eq!(c.at(start, start + 3 * DAY, daily).carry, daily);
        c.hit = start + DAY - 5000;
        let next = c.at(start, start + DAY + 20000, daily);
        assert_eq!((next.spent, next.carry), (0, daily - 25000));
        let c = Budget {
            spent: daily,
            hit: start,
            ..Default::default()
        };
        assert_eq!(c.at(start, start + DAY, daily).carry, 0);
    }
    #[test]
    #[ignore = "requires local game data"]
    fn ticket_pack() {
        let media = pk2_sync::sync::readonly::Pk2::open_readonly(
            std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(),
            crate::world::BLOWFISH_KEY,
        )
        .unwrap();
        let items = crate::world::packed_test_items();
        let skills = crate::world::packed_test_skills();
        load(&media, items, skills).unwrap();
        println!("recognized {} time offers", TABLE.get().unwrap().len());
        let begin = 100000;
        let activate = |id| effects(items.find_id(id).unwrap(), |i| items.find_id(i), begin);
        for (id, xp, sp, hours) in [
            (24305, 100, 100, 5),
            (41358, 200, 200, 5),
            (22606, 60, 60, 3),
            (23270, 0, 100, 3),
            (24442, 50, 50, 3),
            (24444, 100, 100, 3),
            (23268, 0, 50, 3),
        ] {
            let t = get(id).unwrap_or_else(|| panic!("unknown {id}"));
            assert_eq!((t.xp, t.sp, t.daily), (xp, sp, hours * 3600000));
            let mut list = Boosters::default();
            list.start(activate(id));
            assert!(list.blocks(&activate(id), begin));
            assert_eq!(list.raise(Kind::Experience, 100, begin), 100 + xp as u64);
            assert_eq!(list.raise(Kind::SkillExperience, 100, begin), 100 + sp as u64);
            assert_eq!(list.raise(Kind::SkillExperience, 100, begin + t.period), 100);
            list.running[0].budget.spent = t.daily;
            assert_eq!(list.raise(Kind::SkillExperience, 100, begin + 1), 100);
        }
        assert_eq!(get(24305).unwrap().skill, Some(31120));
        assert_eq!(get(41358).unwrap().skill, Some(37355));
        let mut state = Boosters::default();
        state.start(activate(24444));
        assert!(!state.blocks(&activate(23270), begin));
        assert!(state.blocks(&activate(24305), begin));
        state.start(activate(23270));
        assert_eq!(state.raise(Kind::SkillExperience, 100, begin), 300);
        let mut package = Boosters::default();
        package.start(activate(24305));
        assert!(package.blocks(&activate(24196), begin));
    }
}
