//! The list of academies that look for members, and applications to them.
use super::requests::admits;
use super::*;
use rules::recruited;
use silkroad_protocol::community::MentorPageResponse;

/// Rows per page besides the own listing. Local choice.
const PAGE: usize = 10;

fn row(group: &Group, ranking: &ranking::Ranking, players: &HashMap<u32, super::super::party::PartyPeerItem>) -> Option<AcademyListing> {
    let recruiting = group.recruiting.as_ref()?;
    // Only a guardian who is here can answer.
    let seat = group.guardian()?;
    let guardian = players.get(&seat.character)?;
    Some(AcademyListing {
        form: AcademyForm {
            listing: group.id,
            academy: group.id,
            kind: recruiting.kind,
            text: recruiting.text.clone(),
        },
        time: 0,
        level: guardian.level.current_level(),
        max_level: guardian.level.max_level_reached(),
        model: guardian.object.ref_id,
        guardian: guardian.player.character.name.clone(),
        graduates: seat.graduates,
        honor_grade: ranking::grade_for(ranking, group),
        assistants: group.count(AcademyRole::Assistant) as u32,
        apprentices: group.count(AcademyRole::Apprentice) as u32,
    })
}

pub(super) fn list(
    config: Res<GameConfig>,
    academies: Res<Academies>,
    ranking: Res<ranking::Ranking>,
    players: Query<PartyPeer>,
    mut requests: MessageReader<PlayerInputEvent<MentorPageRequest>>,
) {
    if requests.is_empty() {
        return;
    }
    let online: HashMap<u32, _> = players.iter().map(|peer| (peer.player.character.id, peer)).collect();
    let mut rows: Vec<_> = academies.groups.values().filter_map(|group| row(group, &ranking, &online)).collect();
    rows.sort_unstable_by_key(|row| row.form.listing);
    for event in requests.read() {
        let Ok(peer) = players.get(event.player) else { continue };
        if !config.systems.academy {
            continue;
        }
        // The client takes the first row for the own listing if the name fits.
        let own = academies.led_by(peer.player.character.id).map(|group| group.id).ok();
        let (mine, others): (Vec<_>, Vec<_>) = rows.iter().cloned().partition(|row| Some(row.form.listing) == own);
        let pages = others.len().div_ceil(PAGE).min(usize::from(u8::MAX));
        let page = usize::from(event.input.page).min(pages.saturating_sub(1));
        let shown = mine.into_iter().chain(others.into_iter().skip(page * PAGE).take(PAGE)).collect();
        peer.client.send(MentorPageResponse::page(pages as u8, page as u8, shown));
    }
}

pub(super) fn apply(
    config: Res<GameConfig>,
    mut academies: ResMut<Academies>,
    players: Query<PartyPeer>,
    time: Res<Time<Real>>,
    mut requests: MessageReader<PlayerInputEvent<AcademyApply>>,
) {
    for event in requests.read() {
        let Ok(peer) = players.get(event.player) else { continue };
        if !config.systems.academy || peer.player.character.state != SpawningState::Finished {
            continue;
        }
        let checked = (|| {
            let waiting = academies.applications.values().any(|open| open.candidate == event.player);
            if !peer.ready() || waiting || academies.busy(event.player) || academies.has_prompt(event.player) {
                return Err(reason::FAILED);
            }
            let group = academies.groups.get(&event.input.listing).ok_or(reason::NOT_LISTED)?;
            let kind = group.recruiting.as_ref().ok_or(reason::NOT_LISTED)?.kind;
            let role = admits(&academies, group, &peer).map_err(|error| match error {
                reason::FAILED => reason::OTHER_KIND,
                error => error,
            })?;
            if recruited(kind) != Some(role) {
                return Err(reason::OTHER_KIND);
            }
            let guardian = group
                .guardian()
                .and_then(|seat| players.iter().find(|other| other.player.character.id == seat.character))
                .filter(|guardian| guardian.ready() && !academies.applications.contains_key(&guardian.entity));
            Ok((guardian, group.id, kind))
        })();
        let (guardian, academy, kind) = match checked {
            Ok((Some(guardian), academy, kind)) => (guardian, academy, kind),
            Ok((None, ..)) => {
                peer.client.send(AcademyApplyResponse::Answered { outcome: APPLICATION_UNANSWERED });
                continue;
            },
            Err(reason) => {
                peer.client.send(AcademyApplyResponse::Failure { reason });
                continue;
            },
        };
        academies.next_request = academies.next_request.wrapping_add(1);
        let request = academies.next_request;
        let character = peer.player.character.id;
        guardian.client.send(AcademyApplicant {
            request,
            applicant: peer.object.unique_id,
            character,
            same_character: character,
            level: peer.level.current_level(),
            max_level: peer.level.max_level_reached(),
            model: peer.object.ref_id,
            name: peer.player.character.name.clone(),
        });
        let expires_at = time.elapsed() + ANSWER_TIMEOUT;
        let application = Application { request, candidate: event.player, academy, kind, expires_at };
        academies.applications.insert(guardian.entity, application);
    }
}

pub(super) fn answers(
    mut academies: ResMut<Academies>,
    players: Query<PartyPeer>,
    time: Res<Time<Real>>,
    mut store: Store,
    mut replies: MessageReader<PlayerInputEvent<AcademyApplicantAnswer>>,
) {
    let tell = |candidate: Entity, outcome: u8| {
        if let Ok(candidate) = players.get(candidate) {
            candidate.client.send(AcademyApplyResponse::Answered { outcome });
        }
    };
    let now = time.elapsed();
    academies.applications.retain(|guardian, open| {
        let present = [*guardian, open.candidate].iter().all(|&e| players.get(e).is_ok_and(|peer| peer.ready()));
        if !present || open.expires_at <= now {
            tell(open.candidate, APPLICATION_UNANSWERED);
            return false;
        }
        true
    });
    for reply in replies.read() {
        let Some(&open) = academies.applications.get(&reply.player).filter(|open| open.request == reply.input.request)
        else {
            continue;
        };
        academies.applications.remove(&reply.player);
        if reply.input.accepted != 1 {
            tell(open.candidate, APPLICATION_DECLINED);
            continue;
        }
        let (Ok(guardian), Ok(candidate)) = (players.get(reply.player), players.get(open.candidate)) else { continue };
        if academies.busy(reply.player) || academies.busy(open.candidate) {
            tell(open.candidate, APPLICATION_UNANSWERED);
            continue;
        }
        let character = candidate.player.character.id;
        let command = Command::Join {
            academy: open.academy,
            candidate: character,
            level: candidate.level.max_level_reached(),
            listed: Some(open.kind),
        };
        let ask = Ask::Apply { candidate: open.candidate, character };
        store.ask(&mut academies, reply.player, guardian.player, ask, command);
    }
}
