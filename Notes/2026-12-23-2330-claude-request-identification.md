# Unknown requests, item links and party help

Claude · Handoff · Last part of the [server plan](Plans/2026-12-23-official-client-server-plan.md). The unknown requests are named and five of them are built and tested in code. Fortress, arena, dungeons and events are only documented.

**Branch and pull request:** `wip/sys-events`, part of `feature/official-client-systems`

**Matching work in the other repository:** none

**Files and packets:** `silkroad-agent/src/chat/links.rs`, `silkroad-agent/src/game/party_guide.rs`, `silkroad-agent/src/game/target_support.rs` and the protocol modules `item_link`, `party_guide` and `target_support`. Packets 7504, 7505, 7539, 3540, 759F, 30C4 and the link count of 7025

## Changes

See [request identification](../docs/systems/request-identification.md), [item links](../docs/systems/item-links.md), [party guide](../docs/systems/party-guide.md), [target support](../docs/systems/target-support.md) and [events](../docs/systems/events.md). New switches: `item-links` and `target-support`. The party help uses `party-extras`. A chat line with two or three item links is no longer dropped, in every configuration.

## Verification

Codec tests, behaviour tests and the full schedule test with the local Media.pk2 pass. There is no migration and no database test. Neither client was tested.

## Next

Follow the scripts in the pages with the official client. Check first that `B045` selects the monster for target support, and that a reader sees a linked item.
