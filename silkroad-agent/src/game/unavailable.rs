//! Known failure layouts for unavailable 1.696 operations. The only component
//! this handler can access is the requesting connection.
use crate::comp::net::Client;
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use silkroad_protocol::unavailable::*;

pub(crate) fn install(app: &mut App) {
    app.add_message::<PlayerInputEvent<ModeThreeRequest>>();
    app.add_message::<PlayerInputEvent<LegacyNpcRequest>>();
    app.add_message::<PlayerInputEvent<LegacyContributionRequest>>();
    app.add_message::<PlayerInputEvent<StallEffectEndRequest>>();
    app.add_message::<PlayerInputEvent<FormerStorageRequest>>();
    app.add_message::<PlayerInputEvent<JoinSurveyRequest>>();
    app.add_message::<PlayerInputEvent<GemAppraisalRequest>>();
    app.add_systems(Update, refuse);
}

// Local fallback from the client's inventory error table ("cannot use").
// No claim about the historical error chosen by the operator.
const UNAVAILABLE: u16 = 0x183e;

fn refuse(
    clients: Query<&Client>,
    mut mode: MessageReader<PlayerInputEvent<ModeThreeRequest>>,
    mut npc: MessageReader<PlayerInputEvent<LegacyNpcRequest>>,
    mut contribution: MessageReader<PlayerInputEvent<LegacyContributionRequest>>,
    mut effect: MessageReader<PlayerInputEvent<StallEffectEndRequest>>,
    mut storage: MessageReader<PlayerInputEvent<FormerStorageRequest>>,
    mut survey: MessageReader<PlayerInputEvent<JoinSurveyRequest>>,
    mut appraisal: MessageReader<PlayerInputEvent<GemAppraisalRequest>>,
) {
    for event in mode.read() {
        if let Ok(client) = clients.get(event.player) {
            client.send(ModeThreeReply::Failure(UNAVAILABLE));
        }
    }
    for event in npc.read() {
        if let Ok(client) = clients.get(event.player) {
            client.send(LegacyNpcReply::Failure(UNAVAILABLE));
        }
    }
    for event in contribution.read() {
        if let Ok(client) = clients.get(event.player) {
            client.send(LegacyContributionReply::Failure(UNAVAILABLE));
        }
    }
    // B160 consumes but ignores one byte on failure. Zero has no assigned meaning here.
    for event in effect.read() {
        if let Ok(client) = clients.get(event.player) {
            client.send(StallEffectEndReply::Failure(0));
        }
    }
    for event in storage.read() {
        if let Ok(client) = clients.get(event.player) {
            client.send(FormerStorageReply::Failure(UNAVAILABLE));
        }
    }
    for event in survey.read() {
        if let Ok(client) = clients.get(event.player) {
            client.send(JoinSurveyReply::Failure);
        }
    }
    for event in appraisal.read() {
        if let Ok(client) = clients.get(event.player) {
            client.send(GemAppraisalReply::Failure(UNAVAILABLE));
        }
    }
}
