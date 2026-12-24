//! Read-only details for the local Rust panel. Only send this in response to
//! an explicit query. The native store and matching handler own all changes.
use super::*;

pub(super) fn serve(
    mut queries: MessageReader<PlayerInputEvent<PanelQuery>>,
    mut waiting: Local<HashMap<Entity, u8>>,
    config: Res<GameConfig>,
    academies: Res<Academies>,
    players: Query<PartyPeer>,
) {
    for query in queries.read() {
        waiting.insert(query.player, query.input.page);
    }
    if waiting.is_empty() {
        return;
    }
    let enabled = config.systems.academy && std::env::var("SILKROAD_LOCAL_ACADEMY").as_deref() == Ok("1");
    let online: HashMap<_, _> = players.iter().map(|p| (p.player.character.id, p.level.current_level())).collect();
    waiting.retain(|entity, page| {
        let Ok(peer) = players.get(*entity) else { return false };
        if !enabled {
            peer.client.send(AcademyState { status: "Local Academy panel disabled.".into(), ..default() });
            return false;
        }
        // The first query can arrive before the login lookup completes.
        if academies.busy(*entity) {
            return true;
        }
        peer.client.send(snapshot(&academies, &online, peer.player.character.id, *page));
        false
    });
}

fn snapshot(academies: &Academies, online: &HashMap<u32, u8>, character: u32, page: u8) -> AcademyState {
    let mut state = AcademyState { valid: true, ..default() };
    if let Some(group) = academies.of(character) {
        state.academy = group.id;
        state.recruiting = group.recruiting.is_some();
        for seat in &group.seats {
            if seat.character == character {
                state.role = seat.role as u8;
                state.honor = seat.honor;
                state.graduates = seat.graduates;
            }
            state.roster.push(Student {
                name: seat.name.clone(),
                level: online.get(&seat.character).copied().unwrap_or(seat.level),
                entry: seat.entry,
                role: seat.role as u8,
            });
        }
    }
    let mut groups: Vec<_> = academies.groups.values().filter_map(|group| {
        let guardian = group.guardian()?;
        let recruiting = group.recruiting.as_ref()?;
        online.contains_key(&guardian.character).then_some((group, guardian, recruiting.kind))
    }).collect();
    groups.sort_unstable_by_key(|(g, guardian, _)| (std::cmp::Reverse(guardian.honor), g.id));
    let last = groups.len().saturating_sub(1) / PAGE_SIZE;
    state.page = usize::from(page).min(last) as u8;
    state.more = usize::from(state.page) < last && state.page < u8::MAX;
    for (g, guardian, kind) in groups.into_iter().skip(usize::from(state.page) * PAGE_SIZE).take(PAGE_SIZE) {
        state.listings.push(Listing {
            guardian: guardian.name.clone(),
            academy: g.id,
            honor: guardian.honor,
            apprentices: g.count(AcademyRole::Apprentice) as u8,
            assistants: g.count(AcademyRole::Assistant) as u8,
            recruiting: true,
            kind,
        });
    }
    state
}

#[test]
fn panel_reads_the_native_roster_and_only_lists_online_guardians() {
    use AcademyRole::*;
    let mut data = Academies::default();
    let mut g = super::tests::group(1, &[(100, Guardian), (101, Apprentice), (102, Assistant)]);
    g.recruiting = Some(store::Recruiting { kind: 2, text: "Assistants".into() });
    g.seats[0].honor = 30;
    data.groups.insert(g.id, g);
    let online = HashMap::from([(100, 70), (101, 40)]);
    let who = snapshot(&data, &online, 101, 0);
    assert_eq!(who.role, 2);
    assert_eq!(who.roster[1].level, 40);
    assert_eq!(who.listings[0].kind, 2);
    assert_eq!(who.listings[0].honor, 30);
    assert_eq!(snapshot(&data, &online, 100, 0).role, 0);
    assert_eq!(snapshot(&data, &online, 102, 0).role, 1);
    let other = snapshot(&data, &HashMap::new(), 201, 0);
    assert!(other.listings.is_empty() && other.roster.is_empty() && other.academy == 0);
}
