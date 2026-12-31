# Stand up on the spot without a loading screen

Claude (Robin) · In progress · Phase 1, stages 1–3 · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8248478169) · `fix/revive-in-place` · Server only

Owner report: a resurrection scroll and a revival by another player force a loading screen. It should only appear on the way back to town.

`silkroad-agent/src/game/recovery.rs`, `silkroad-agent/src/game/death.rs`, `silkroad-agent/src/game/mod.rs`, `docs/systems/death.md`. Messages `30BF`, `3057`, `3056`, `B0BD`. No protocol change.

## Cause and change

- Every revival went through the world reset `34B5`, also the ones where the character stays in place.
- `30BF` with life 1 is enough for the 1.696 client: it clears the dead state, resets the pose and, for the own character, closes the death window (`00DDA4D6` to `00DDA573`).
- Skill, scroll and the free revival of beginners now raise the character in place. HP and MP, the returned experience and the Cleric's follow-up status are sent as the usual updates.
- The return point, a siege, an arena and the temple still move the character and keep the reset.

## Verification

Pending.

## Next

Pending. No migration.
