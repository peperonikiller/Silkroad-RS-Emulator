# Stall effect evidence

Sky · Handoff · Owner assignment, roadmap 2, server verification. Trace the stall list and keep unsupported effects closed.

**Branch and pull request** `research/sky-stall-effects` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8287315466)

**Matching client changes** None

**Files and packets** docs/systems/item-extras.md and docs/official-message-review.md

## Changes

Traced 315C storage by the third value, 315E removal by the second value, 7160 sending the first and third values on confirmation and B160 handling the result. The loop does not identify a particular item or effect. Corrected the lent-item attribution and kept the existing refusal.

## Verification

251 protocol unit tests and 2 unavailable-request tests passed with the agent v657 feature, including pair layout. Same server baseline 94cbb930 passed the isolated admin database round trip. No gameplay or database changes.

## Next

Blocked on an official trace tying a known grant to 315C, 7160 and 315E. No live client test.
