# Beginner's Mark through level 20

Codex · Handoff · Owner-assigned official client compatibility, character progression and display. Tested locally.

**Branch and pull request** [fix/beginner-mark-level into main](https://github.com/peperonikiller/Silkroad-RS-Emulator/compare/main...fix/beginner-mark-level)

**Matching work in the other repository** none

**Files and packets** silkroad-agent/src/comp/player.rs and game/exp.rs, existing character spawn data.

## Changes

Keep the saved display choice through level 20. Stop advertising the mark after level 20 on login and level-up. No shared visibility or protocol edits.

## Verification

Official 1.701 showed the yellow mark beside a level 72 character with beginner_mark enabled. After returning to login, restarting the local agent and re-entering the world on the same character, the mark was gone. No character record edit was needed. The 20 to 21 transition was tested by the server suite only. Live refresh for the player and an already present observer, official 1.696 and the Rust client are unverified.

cargo check --locked --workspace and the agent build passed with warnings. The locked agent, protocol and persistence library and binary tests finished with 1,290 passed and 239 ignored. The two new tests cover saved preference, current and highest levels and level events through 20, 21 and 22.

## Related behavior

The official UIIT_STT_GAME_NAMEVIEW_TTDESC_06 text describes a visual signal to helpers. Server reads of the flag feed the character and nearby player spawn records. No combat, rewards, PvP or other eligibility check consumes it. UIIT_MSG_NEWBIE_RETURN_LV20_OVER describes a separate level cap for beginner reverse return. Server enforcement of this particular return option is unconfirmed. Free in-place revival uses levels 1 through 10. Guild founding, job selection and default Battle Arena eligibility start at 20 independently.

## Next

Restart the agent to apply. No new migration. The existing local test database received the Berserk and Fortress War migrations from main. Check an actual 20 to 21 transition with an observer before claiming immediate client refresh. Highest level prevents the mark returning after level loss.
