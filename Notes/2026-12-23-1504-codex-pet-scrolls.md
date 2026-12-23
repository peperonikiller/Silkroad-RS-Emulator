# Unused pet scrolls in inventory

Codex · Handoff · Priority 3 pets, inventory tests passed. Live reconnect with both clients remains open.

Branch `fix/unused-pet-inventory`. Matching note in Silkroad-Rust-Client.

## Changes

In the 1.696 shared inventory codec, distinguish attack and pickup scrolls (3/2/1/1 and 3/2/1/2) by reference type. Send a single unused state byte and reject unimplemented states during decoding. Keep the database quantity at one. The agent inventory test exercises two scrolls, Devil’s Spirit and its extension using the local Media.pk2.

## Verification

The official 1.696 bag reader at 0x01062B49 reads one byte for state 1. A two-byte stack count would shift subsequent slots by one. Live official login is pending.

Agent and protocol suites passed 219 tests with exchange and riding enabled. The extra local Media.pk2 test passed. Rust client checks passed for all targets and 272 client tests passed with exchange enabled, including a mixed login bag.

## Next

Restart the agent and use a matched Rust build. No migration. Log in with unused Monkey and Grey Wolf scrolls followed by equipment and a stack, check each slot and count, reconnect, then repeat on Rust. This covers inventory loading only. Pet activation, behavior and gear extension use remain separate checks.
