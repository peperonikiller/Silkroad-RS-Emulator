# Reference monster drops

Handoff — [draft #269](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/269) includes 179 of the 206 reviewed R assignments.

Server only on `fix/reference-drop-tables` from ef006776. [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8240206546).

Use the original raw tables inside Rate analysis as primary, with Silkroad R supplements by code.
The [loot guide](../docs/loot-tables.md#shipped-defaults) records the selection choices, fallback tiers and regeneration commands.
No changes to trade, the rate multiplier, EXP, alchemy success, running services or PR 262.

## Review before deployment

- Progression tokens retain the original 20% chance in each applicable band. Gold now also drops below level 71.
  Elixirs reach 0.16% instead of the previous 0.5%. The base Unique rewards remain in place.
- Additional world Unique rolls scale with the configured mean respawn interval. Compare the 90-minute and daily tiers in the [schedule](../docs/loot-tables.md#unique-loot). None of the shipped world timers averages 24 hours. Spawns are unchanged.
- 1,068 direct paths for 422 monsters include 77 R supplements. Primary values win 22 conflicting Envy key rows.
  Check the 0–1 convention, daily supply of Temple coins and key availability during play.
- 97 primary group targets span encounters, Shipwreck and the existing collection system.
  Do not add another reward for Togui or Flame. The two supplementary Seal groups use
  absolute shares for 104 eligible members on 78 monster templates. Residual shares
  yield nothing. Five Vicious Shadows bosses roll a 10% gate then 0–1 Gold Coins.
  18 event, card and rune assignments now pay the credited character directly. A busy or full
  bag delays delivery within the current login. Pending bundles expire on disconnect.
  Of the remaining 27 paths, 14 lack matching codes, eight would replace the primary Temple
  economy and five use ambiguous premium pet equipment. Raw RareEquip, online time,
  Overlap and magic group semantics still need server-side evidence.
- Equipment and tablets repeat level 101–110 chances, stones repeat 111–120.
  Gold repeats the observed 20-level deltas through the highest enabled monster (190).
  These are local estimates. Verify the effective mix of available gear in high-level zones.

## Official 1.696 checklist (pending)

1. Start solo with empty bag space and no loot pet. Kill Mangnyangs, pick up a gold pile and check the credited amount against 28–59 before bonuses. Look for individual material drops and progression tokens.
2. With ordinary level 39 and 40 monsters, collect many kills with rate 1 and no bonuses. The base gold chance changes from 70% to 90%. Log counts separately by rarity.
3. Kill an ordinary level 111+ monster repeatedly. Pick up a tablet or stone, check its degree, reconnect and check it remains in the bag. No tablet should exceed degree 12.
4. Open a four-star Shipwreck A chest. On a successful talisman roll expect four separate cards. Kill Selkis or Neith and check for five Silver coins on success. Anubis or Isis can leave three Gold coins.
5. At Bone Roc with enough empty slots, pick up the four event scroll types. Each type totals 10–30 with no stack above ten.

6. Kill a scheduled Tiger Girl. With 90–180 minute settings expect 12 equipment rolls, a separate 10% Seal chance, 12 elixirs and 15 gold piles. A summoned copy should have no timer bonus.
7. On a test world with a 24-hour timer override, check 20 regular gear rolls, two extra Seals, 20 elixirs and 21 gold piles. Check that a timer refresh during the fight does not change the tier.
8. With a partner, observe a credited card, event item or rune grant. Only the credited character should receive the item. Verify full-bag retry before logout, then storage refusal, pet refusal, reconnect and normal use. Confirm a previously owned copy keeps its original storage rules.

## Offline verification

52 loot tests and 1,550 default agent tests passed (378 ignored in the default suite).
Six additional offline tests passed against official 1.696 Media, covering Unique drops,
regional equipment, high-level crafting, all timer tiers, marked stack restoration and forced supplementary rolls. The latter
checks both Seal gates and zero/one Gold Coin outcomes without waiting for natural
drops. It verifies the implementation of the local rule only. The audit sampled 35 named encounters.
Of 779 Unique templates, only Fortress Mujigi 140 (22162) lacked a generic plan.
This is a separate fortress type. No fortress reward was added.

Validated all 140 base gold ranges, the non-RareEquip class totals through their
populated levels, the level 1–190 bands, and all 21 Bone Roc scroll totals.
Regeneration was repeatable. No live play, database or server restart.
