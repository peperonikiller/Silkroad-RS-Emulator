# Devil’s Spirit on iSRO 1.696

The official client asks for confirmation before awakening. A successful use keeps the bracelet, sets its timer and returns the existing item-use acknowledgement. Equip it in the avatar panel. For more time, move it back to the bag and use extension gear on it. This consumes one extension and adds its Param1 seconds to the later of the deadline or the current time. A fresh item must be awakened first.

## Native client contract

- The confirmation prompt uses UIIT_STT_NASRUN_START at 0xBBA8CB. Item use at 0x885220 writes 0x704C with the bag slot and packed type. Targeted extension adds an absolute bag slot. The equipped-item branch rejects extension. The 0xB04C handler at 0xDAABA0 initializes the timer on awakening and uses the remembered target for extension.
- The rent reader at 0x1063120 and the Spirit branch at 0x106248D restore rent type 2, non-deletable, rechargeable, with remaining seconds. The official client converts to milliseconds for display. Empty rent is distinct from an expired meter.
- The avatar index at 0xAE958F is 3 + TypeID4, or 4. Clothes use TypeID4 - 1 instead, see [avatar clothes](systems/avatars.md). Operations 0x24 and 0x23 in the 0x7034 dispatcher at 0x881020 move bag to avatar and back. The codec at 0x8777D0 reads two slots and includes the quantity and extra moves on the response. The server uses slot 16 internally and sends the separate five-cell avatar list at login.
- The agent joins RefAbilityByItemOptLevelData, RefMagicOptByItemOptLevelData and RefSkillByItemOptLevelData by ability ID in Media.pk2. Options 354, 355 and 356 affect max HP, max MP and block. The official client selects the temporary hat and dress from CharacterVisualChange and renders the SkillAniSet, SkillEffectSet and ItemEffect entries from native skill and item state. No model or particle files travel over the network.

## Server choices and live checks

The deadline currently runs in real time, including offline. The exact offline policy and the interpretation of msid as a percentage of monster defense ignored still need comparison with a reference server. The local item format stores a tagged Unix deadline in the existing variance field for NASRUN gear only. These items have no rolled white attributes. The tag is stripped from the wire and all other items keep their variance. Upgrades stop at +10, the last documented table row. As with other skills, cooldowns are session-local.

1. Use a spare unawakened S-grade bracelet matching the character. Cancel once and verify no change. Confirm once and check the 28-day time. Reconnect to verify remaining time.
2. Equip the +0 item. Check +20% HP/MP and one extra block point. Cast 31146 and check the model, smoke, 20% attack and 10% speed bonus, including from a nearby client. Check 10 minutes of effect and 30 minutes of cooldown.
3. Remove it during the cast and after release. Verify cancellation, no further grants and normal HP/MP limits. Repeat with +3 and +6 for the higher ranks and secondary skill.
4. Try extension while worn and on a fresh item. Neither should spend the extension. Renew a bag item and verify exactly one extension consumed. Reconnect and verify the new timer.

## Awakening Enhancement Scroll

Item 39738 (3,3,3,17) raises an awakened spirit in the bag by 1 to 10 levels for three hours. The accessory shops sell it for 100,000 gold. It has not been tested with the official client yet.

Read from the client and its data:

- The scroll turns the pointer into a target pointer (`00C92907`). 704C then has the u8 slot of the scroll, its u32 type and the u8 raw slot of the target (`00888B32` to `00888C44`).
- After B04C the result arrives in 3040 (`00DC34C0`): kind 0, u8 slot, u16 flags `0100` and the four binding lists. List 3 (`01061C94`) has one entry: u8 0 and a u64 with the added levels in bits 16 to 31 and the seconds in the upper half. The client adds the levels to the enhancement level. With a spirit it shows "For the next %d minute(s), the grade of the %s enhancement will be adjusted to %d." (`00DC4644`).
- The item text gives 1 to 10 levels, three hours and "Cannot be used while item is equipped". The three hours are parameter 1 of the item.
- `refabilitybyitemoptleveldata.txt` ends at +10. Spirits for events have only +0, and a client text says that they cannot be reinforced.

Errors in B04C, from the table at `00CDE1B2`: `18DD` failed to enhance, `18DE` spirit for events, `18F8` only after awakening, `1803` everything else, `181E` busy.

Server choices, not read:

- Every possible number of levels is equally likely. The sum never passes +10, so a +7 spirit gets 1 to 3. A +10 spirit is refused.
- A second scroll while one is running is refused with `18DD` and kept.
- The time also runs while the player is away or the spirit is in a chest.
- At the end the abilities fall back at once. The client gets no message, because it would answer a 3040 with "You have failed to enhance Awakening Item". Its tooltip keeps the old level with no time left until the next sign-in.
- Other players see the own level of the spirit, without the added levels.

The levels and the end are stored in the first socket word of the spirit, as a number below -1. Spirits have no sockets, so no migration is needed and the levels move with the item. An older server ignores the word.

Live check: use the scroll on a fresh spirit, on a worn one and on a +10 one. All three are refused and the scroll stays. Use it on an awakened +0 spirit in the bag. One scroll is gone, the message names the levels and 180 minutes, and the tooltip has the time. Put the spirit on and compare HP and MP with the table. Sign out and in and check the level and the time again. After three hours HP and MP fall back without any action.

## Storage dialogue

1.696 can send 0x704B to close dialogue immediately before 0x7046 option 3. A standard storage NPC advertising mask 13 is eligible for the same brief selection handoff as a shop. The actual open still verifies the selected NPC identity, advertised option, character state and distance. Test both initial and cached opens and return after claiming a chest reward.
