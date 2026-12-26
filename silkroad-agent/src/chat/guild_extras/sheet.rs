//! What a client knows about its guild beyond the names and ranks. A change is
//! found by comparing the stored guild with what this client was sent last, so
//! an update can neither be lost nor arrive in the wrong order.
use crate::comp::net::Client;
use silkroad_protocol::guild_extras::{
    AllianceGuild, AllianceInfo, GuildInfo, MemberInfo, Notice, TitleChange,
};
use silkroad_protocol::guild_crest::CrestChange;
use silkroad_protocol::guild_events::OpenVote;
use silkroad_protocol::guild_war::RoleChange;
use silkroad_protocol::local_guild::{GuildBegin, GuildChange, GuildEnd, GuildRoster, GuildRow, GuildState};
use sqlx::PgConnection;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::chat) struct Person {
    pub name: String,
    pub contribution: u32,
    pub title: String,
    pub role: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::chat) struct Sheet {
    pub guild: u32,
    pub level: u8,
    pub points: u32,
    pub notice: Notice,
    /// The name and crest number, 0 for none. 3257 needs the name.
    pub name: String,
    pub crest: u32,
    pub alliance: Option<AllianceInfo>,
    pub people: BTreeMap<u32, Person>,
}

impl Default for Sheet {
    fn default() -> Self {
        Self {
            guild: 0,
            level: 1,
            points: 0,
            notice: Notice::default(),
            name: String::new(),
            crest: 0,
            alliance: None,
            people: BTreeMap::new(),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Update {
    Guild(GuildInfo),
    Member(MemberInfo),
    Title(TitleChange),
    Role(RoleChange),
    Crest(CrestChange),
}

impl Update {
    fn send(self, client: &Client) {
        match self {
            Self::Guild(info) => client.send(GuildChange::Guild { info }),
            Self::Member(info) => client.send(GuildChange::Member { info }),
            Self::Title(change) => client.send(change),
            Self::Role(change) => client.send(change),
            Self::Crest(change) => client.send(change),
        }
    }
}

/// The crest of an alliance has a message of its own.
fn same_alliance(one: Option<&AllianceInfo>, other: Option<&AllianceInfo>) -> bool {
    match (one, other) {
        (Some(one), Some(other)) => {
            (one.id, one.leader) == (other.id, other.leader) && one.guilds == other.guilds
        },
        (one, other) => one.is_none() && other.is_none(),
    }
}

impl Sheet {
    /// The client can only learn about an alliance after a new roster, and it
    /// has no member to update until it knows the same people.
    pub(in crate::chat) fn needs_roster(&self, known: Option<&Self>) -> bool {
        known.is_none_or(|known| {
            known.guild != self.guild
                || !same_alliance(known.alliance.as_ref(), self.alliance.as_ref())
                || !known.people.keys().eq(self.people.keys())
        })
    }

    pub(super) fn updates(&self, known: &Self) -> Vec<Update> {
        let mut updates = Vec::new();
        if self.level != known.level {
            updates.push(Update::Guild(GuildInfo::level(self.level, self.points)));
        } else if self.points != known.points {
            updates.push(Update::Guild(GuildInfo::points(self.points)));
        }
        if self.notice != known.notice {
            updates.push(Update::Guild(GuildInfo::notice(self.notice.clone())));
        }
        if self.crest != known.crest && !self.name.is_empty() {
            let (guild, name, number) = (self.guild, self.name.clone(), self.crest);
            updates.push(Update::Crest(CrestChange::Guild { guild, name, number }));
        }
        if let (Some(alliance), Some(before)) = (&self.alliance, &known.alliance) {
            if alliance.emblem != before.emblem {
                updates.push(Update::Crest(CrestChange::Alliance {
                    alliance: alliance.id,
                    guilds: alliance.guilds.iter().map(|guild| guild.name.clone()).collect(),
                    number: alliance.emblem,
                }));
            }
        }
        for (&id, person) in &self.people {
            let Some(before) = known.people.get(&id) else { continue };
            if person.contribution != before.contribution {
                updates.push(Update::Member(MemberInfo::contribution(id, person.contribution)));
            }
            if person.title != before.title {
                updates.push(Update::Title(TitleChange {
                    guild: self.guild,
                    name: person.name.clone(),
                    title: person.title.clone(),
                }));
            }
            if person.role != before.role {
                let (guild, name) = (self.guild, person.name.clone());
                updates.push(Update::Role(RoleChange { guild, name, role: person.role }));
            }
        }
        updates
    }

    pub(in crate::chat) fn send_updates(&self, known: &Self, client: &Client) {
        for update in self.updates(known) {
            update.send(client);
        }
    }

    pub(in crate::chat) fn send_roster(
        &self,
        state: &GuildState,
        members: Vec<GuildRow>,
        votes: Vec<OpenVote>,
        client: &Client,
    ) {
        client.send(GuildBegin);
        client.send(GuildRoster {
            id: state.guild,
            name: state.name.clone(),
            level: self.level,
            points: self.points,
            title: self.notice.title.clone(),
            notice: self.notice.text.clone(),
            emblem: self.crest,
            flags: 0,
            members,
            votes,
        });
        client.send(GuildEnd);
        if let Some(alliance) = &self.alliance {
            client.send(alliance.clone());
        }
    }
}

/// Online members, to mark the others in the roster and to tell them.
#[derive(Default)]
pub(in crate::chat) struct Presence(HashSet<u32>);

impl Presence {
    /// Characters that came or went since the last call.
    pub(in crate::chat) fn changes(&mut self, now: HashSet<u32>) -> Vec<MemberInfo> {
        let mut changes: Vec<_> = now
            .difference(&self.0)
            .map(|&id| (id, false))
            .chain(self.0.difference(&now).map(|&id| (id, true)))
            .collect();
        changes.sort_unstable();
        self.0 = now;
        changes.into_iter().map(|(id, offline)| MemberInfo::offline(id, offline)).collect()
    }
}

/// Members cross regions often, so the others hear of it with a pause.
const REGION_PAUSE: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::chat) struct Place {
    pub level: u8,
    pub highest: u8,
    pub region: u16,
}

/// Level and region of the online members, as the others were told.
#[derive(Default)]
pub(in crate::chat) struct Whereabouts(HashMap<u32, (Place, Duration)>);

impl Whereabouts {
    pub(in crate::chat) fn get(&self, character: u32) -> Option<Place> {
        self.0.get(&character).map(|(place, _)| *place)
    }

    pub(in crate::chat) fn changes(
        &mut self,
        members: impl Iterator<Item = (u32, Place)>,
        now: Duration,
    ) -> Vec<MemberInfo> {
        let mut before = std::mem::take(&mut self.0);
        let mut changes = Vec::new();
        for (id, place) in members {
            let Some((mut told, mut next)) = before.remove(&id) else {
                // The other windows still show where the member logged off.
                changes.push(MemberInfo::region(id, place.region));
                self.0.insert(id, (place, now + REGION_PAUSE));
                continue;
            };
            if place.level != told.level {
                changes.push(MemberInfo::level(id, place.level, place.highest));
                (told.level, told.highest) = (place.level, place.highest);
            }
            if place.region != told.region && now >= next {
                changes.push(MemberInfo::region(id, place.region));
                (told.region, next) = (place.region, now + REGION_PAUSE);
            }
            self.0.insert(id, (told, next));
        }
        changes
    }
}

/// These guilds and every guild that is allied with one of them.
pub(in crate::chat) async fn with_allies(db: &mut PgConnection, guilds: Vec<i32>) -> Result<Vec<i32>, sqlx::Error> {
    if guilds.is_empty() {
        return Ok(guilds);
    }
    sqlx::query_scalar(
        "SELECT unnest($1::integer[]) UNION
         SELECT o.guild_id FROM local_alliance_guild p
         JOIN local_alliance_guild o ON o.alliance_id = p.alliance_id WHERE p.guild_id = ANY($1)",
    )
    .bind(guilds)
    .fetch_all(db)
    .await
}

/// The sheets of these guilds without their people.
pub(in crate::chat) async fn load(db: &mut PgConnection, guilds: &[i32]) -> Result<HashMap<i32, Sheet>, sqlx::Error> {
    let rows: Vec<(i32, i16, i32, String, String, String, i32)> = sqlx::query_as(
        "SELECT g.id, g.level, g.points, g.notice_title, g.notice, g.name, coalesce(c.number, 0)
         FROM local_guild g LEFT JOIN local_guild_crest c ON c.guild_id = g.id WHERE g.id = ANY($1)",
    )
    .bind(guilds)
    .fetch_all(&mut *db)
    .await?;
    let mut sheets: HashMap<i32, Sheet> = rows
        .into_iter()
        .map(|(id, level, points, title, text, name, crest)| {
            let sheet = Sheet {
                guild: id as u32,
                level: level as u8,
                points: points as u32,
                notice: Notice { title, text },
                name,
                crest: crest as u32,
                ..Default::default()
            };
            (id, sheet)
        })
        .collect();
    let allied: Vec<(i32, i32, i32, String, i16, String, i32, i64, i32)> = sqlx::query_as(
        "SELECT a.id, a.leader, g.id, g.name, g.level, c.charname::text, c.character_type::integer,
           (SELECT count(*) FROM local_guild_member n WHERE n.guild_id = g.id),
           coalesce((SELECT e.number FROM local_alliance_crest e WHERE e.alliance_id = a.id), 0)
         FROM local_alliance a
         JOIN local_alliance_guild p ON p.alliance_id = a.id
         JOIN local_guild g ON g.id = p.guild_id
         JOIN local_guild_member m ON m.guild_id = g.id AND m.grade = 3
         JOIN characters c ON c.id = m.character_id
         WHERE a.id IN (SELECT alliance_id FROM local_alliance_guild WHERE guild_id = ANY($1))
         ORDER BY a.id, g.id <> a.leader, g.id",
    )
    .bind(guilds)
    .fetch_all(db)
    .await?;
    let mut alliances: BTreeMap<i32, AllianceInfo> = BTreeMap::new();
    for (alliance, leader, id, name, level, master, model, members, crest) in allied {
        let info = alliances.entry(alliance).or_insert_with(|| AllianceInfo {
            id: alliance as u32,
            emblem: crest as u32,
            leader: leader as u32,
            guilds: Vec::new(),
        });
        info.guilds.push(AllianceGuild {
            id: id as u32,
            name,
            level: level as u8,
            master,
            model: model as u32,
            members: members.min(u8::MAX.into()) as u8,
        });
    }
    // One guild alone is what remains after the others were disbanded.
    for info in alliances.into_values().filter(|info| info.guilds.len() > 1) {
        for guild in &info.guilds {
            if let Some(sheet) = sheets.get_mut(&(guild.id as i32)) {
                sheet.alliance = Some(info.clone());
            }
        }
    }
    Ok(sheets)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet() -> Sheet {
        let person = |name: &str| Person { name: name.into(), contribution: 0, title: String::new(), role: 0 };
        Sheet {
            guild: 9,
            people: BTreeMap::from([(1, person("Ann")), (2, person("Bo"))]),
            ..Default::default()
        }
    }

    #[test]
    fn only_differences_are_sent() {
        let known = sheet();
        assert!(known.updates(&known).is_empty() && !known.needs_roster(Some(&known)));
        let mut next = known.clone();
        next.points = 50;
        next.people.get_mut(&2).unwrap().contribution = 50;
        next.people.get_mut(&1).unwrap().title = "Ace".into();
        next.notice.title = "Hi".into();
        assert!(!next.needs_roster(Some(&known)));
        assert_eq!(
            next.updates(&known),
            [
                Update::Guild(GuildInfo::points(50)),
                Update::Guild(GuildInfo::notice(next.notice.clone())),
                Update::Title(TitleChange { guild: 9, name: "Ann".into(), title: "Ace".into() }),
                Update::Member(MemberInfo::contribution(2, 50)),
            ]
        );
        let mut shown = next.clone();
        (shown.crest, shown.name) = (6, "Dawn".into());
        shown.people.get_mut(&2).unwrap().role = 2;
        assert!(!shown.needs_roster(Some(&next)));
        assert_eq!(
            shown.updates(&next),
            [
                Update::Crest(CrestChange::Guild { guild: 9, name: "Dawn".into(), number: 6 }),
                Update::Role(RoleChange { guild: 9, name: "Bo".into(), role: 2 }),
            ]
        );
        let mut raised = next.clone();
        (raised.level, raised.points) = (2, 0);
        assert_eq!(raised.updates(&next), [Update::Guild(GuildInfo::level(2, 0))]);
    }

    #[test]
    fn unknown_people_and_alliances_need_the_full_roster() {
        let known = sheet();
        assert!(known.needs_roster(None));
        let mut other = known.clone();
        other.people.remove(&2);
        assert!(other.needs_roster(Some(&known)) && known.needs_roster(Some(&other)));
        let mut allied = known.clone();
        allied.alliance = Some(AllianceInfo { id: 1, emblem: 0, leader: 9, guilds: vec![] });
        assert!(allied.needs_roster(Some(&known)) && known.needs_roster(Some(&allied)));
        let mut crested = allied.clone();
        crested.alliance.as_mut().unwrap().emblem = 8;
        assert!(!crested.needs_roster(Some(&allied)));
        let change = CrestChange::Alliance { alliance: 1, guilds: vec![], number: 8 };
        assert_eq!(crested.updates(&allied), [Update::Crest(change)]);
    }

    #[test]
    fn levels_are_told_at_once_and_regions_with_a_pause() {
        let mut known = Whereabouts::default();
        let place = |level, region| Place { level, highest: 20, region };
        let at = Duration::from_millis;
        let mut step = |level, region, ms| known.changes([(1, place(level, region))].into_iter(), at(ms));
        assert_eq!(step(20, 7, 0), [MemberInfo::region(1, 7)]);
        assert!(step(20, 7, 100).is_empty());
        assert_eq!(step(19, 8, 200), [MemberInfo::level(1, 19, 20)]);
        assert!(step(19, 9, 2999).is_empty());
        assert_eq!(step(19, 9, 3000), [MemberInfo::region(1, 9)], "only the latest one");
        assert!(step(19, 7, 5999).is_empty() && step(19, 9, 6000).is_empty(), "came back");
        assert_eq!(known.get(1), Some(place(19, 9)));
        assert!(known.changes(std::iter::empty(), at(7000)).is_empty() && known.get(1).is_none());
    }

    #[test]
    fn presence_reports_each_change_once() {
        let mut presence = Presence::default();
        assert_eq!(presence.changes(HashSet::from([1, 2])).len(), 2);
        assert!(presence.changes(HashSet::from([1, 2])).is_empty());
        assert_eq!(
            presence.changes(HashSet::from([2, 3])),
            [MemberInfo::offline(1, true), MemberInfo::offline(3, false)]
        );
    }
}
