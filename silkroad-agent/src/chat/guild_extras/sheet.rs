//! What a client knows about its guild beyond the names and ranks. A change is
//! found by comparing the stored guild with what this client was sent last, so
//! an update can neither be lost nor arrive in the wrong order.
use crate::comp::net::Client;
use silkroad_protocol::guild_extras::{
    AllianceGuild, AllianceInfo, GuildInfo, MemberInfo, Notice, TitleChange,
};
use silkroad_protocol::guild_events::OpenVote;
use silkroad_protocol::local_guild::{GuildBegin, GuildChange, GuildEnd, GuildRoster, GuildRow, GuildState};
use sqlx::PgConnection;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::chat) struct Person {
    pub name: String,
    pub contribution: u32,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::chat) struct Sheet {
    pub guild: u32,
    pub level: u8,
    pub points: u32,
    pub notice: Notice,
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
}

impl Update {
    fn send(self, client: &Client) {
        match self {
            Self::Guild(info) => client.send(GuildChange::Guild { info }),
            Self::Member(info) => client.send(GuildChange::Member { info }),
            Self::Title(change) => client.send(change),
        }
    }
}

impl Sheet {
    /// The client can only learn about an alliance after a new roster, and it
    /// has no member to update until it knows the same people.
    pub(in crate::chat) fn needs_roster(&self, known: Option<&Self>) -> bool {
        known.is_none_or(|known| {
            known.guild != self.guild
                || known.alliance != self.alliance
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
            emblem: 0,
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
    let rows: Vec<(i32, i16, i32, String, String)> =
        sqlx::query_as("SELECT id, level, points, notice_title, notice FROM local_guild WHERE id = ANY($1)")
            .bind(guilds)
            .fetch_all(&mut *db)
            .await?;
    let mut sheets: HashMap<i32, Sheet> = rows
        .into_iter()
        .map(|(id, level, points, title, text)| {
            let sheet = Sheet {
                guild: id as u32,
                level: level as u8,
                points: points as u32,
                notice: Notice { title, text },
                ..Default::default()
            };
            (id, sheet)
        })
        .collect();
    let allied: Vec<(i32, i32, i32, String, i16, String, i32, i64)> = sqlx::query_as(
        "SELECT a.id, a.leader, g.id, g.name, g.level, c.charname::text, c.character_type::integer,
           (SELECT count(*) FROM local_guild_member n WHERE n.guild_id = g.id)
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
    for (alliance, leader, id, name, level, master, model, members) in allied {
        let info = alliances.entry(alliance).or_insert_with(|| AllianceInfo {
            id: alliance as u32,
            emblem: 0,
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
        let person = |name: &str| Person { name: name.into(), contribution: 0, title: String::new() };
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
