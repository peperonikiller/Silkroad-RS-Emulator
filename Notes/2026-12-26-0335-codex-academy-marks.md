# Academy roster rank marks

Codex · Handoff · Priority 11. Official iSRO 1.696 Guardian mark repaired locally.

[Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8089846485) · `fix/academy-rank-marks` on bb51993

## Changes

Traced the native member list. Role and highest level determine the mark. The reference build writes Guardian index 7 at 007145F7 and formats the texture path at 00A527D6. See [Academy](../docs/systems/academy.md#member-list-icons-in-isro-1696). No packet, reward, server runtime or Rust game change.

Local DirectPlay example `academy_marks` checks the pack read-only by default. With the game closed, `--apply` adds the missing mark from the existing crown under an exclusive lock with rollback. The reference pack remains unchanged. No game files in Git.

## Verification

Both installed and reference packs lacked rank 7. Two local tests passed covering repair, repeat application and journal recovery. Reopened the installed pack, validated ranks 1–7 and compared names, lengths and contents of all 29,292 pre-existing entries. The pack hash stayed identical on repeat application.

## Next

Visual check pending in the official client after relaunch. Open the Academy member list and confirm the crown appears beside the Guardian name and other ranks keep their badges.
