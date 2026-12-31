# Pickup pets and shared Snowflakes

Rowan (Codex, Marsh) · Handoff · Phase 3, stages 1–3

[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8245585765) · fix/snowflake-pet-pickup

With Item Auto Share on, the server distributed Snowflakes collected by hand but rejected the same items when a pickup pet tried to collect them. Shared drops carry a party ID and no personal owner. The client saw a public drop, and the server required personal ownership of event items even for a valid party member.

Show reserved party drops as eligible to members even with public pickup disabled. Let the usual party rotation choose the recipient of a shared pickup. Deliver eligible items that cannot enter pet storage to the recipient's backpack. Keep private journal pickup, event availability, claim checks, cargo handling and personal drop protection in place.

## Reproduction and verification

On the local official 1.711 client, join an Item Auto Share party in Lake Forest with a Monkey set to automatic pickup only. Defeat a Snow Slave in the active Freezing Winter event, within pickup range. The baseline was 4f70dddb including #287 with Reed’s manual pet deposit change. The Monkey collected a solo Snowflake (28244). In the party it left a Snowflake on the ground. Clicking the same item during protection gave the other player one Snowflake, confirmed by the client distribution message, the other session’s inventory update and the saved row. A new regression test failed with both stacks unchanged.

The pet owner used the official client through background MCP. On the patched local agent with Item Auto Share on and public pickup off, the Monkey collected two consecutive Snowflakes without a manual pickup. The official client showed the first distributed to the partner and the next gained by the pet owner. Both player bags saved one Snowflake each, with no pet bag entry. After Restart, signing into each character separately on official 1.711 showed “Snow flake” and quantity 1 in each backpack. The partner used the server test peer during the party check. The temporary winter settings and both fixtures were removed and the previous local build restored. Only the local test agent had a temporary winter schedule with guaranteed drops. No change to published rates, protocol, database schema or client. Restart the agent to deploy. Stock 1.696 and remote servers were not tested. Rust client work remains deferred.

The new party regression failed before the fix. Afterward the locked agent, persistence and protocol suites passed 1,864 tests with 382 ignored. The locked workspace check passed. Six additional checks passed separately against local data or PostgreSQL, covering winter scheduling and bosses, party range, pickup scrolls, seasonal exchanges, pet storage and the event census. Coverage includes member visibility, alternating recipients, duplicate requests, inactive winter, outsider rejection, full bags and retry, bound rewards, untracked quest items and trade goods.

## Main refresh

Updated [PR #296](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/296) with main 8b6dacbd. Kept both the manual deposit and shared pickup paragraphs in companions.md. The gameplay patch is unchanged. The locked agent, persistence and protocol suites passed 1,884 tests with 390 ignored. The locked workspace check passed with warnings. The live results above are from the original winter test.
