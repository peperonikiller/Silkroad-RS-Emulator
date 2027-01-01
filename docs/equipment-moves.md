# Equipping items in 1.696

When a player submits a slot move, the agent checks the item entering each equipment slot. This includes the item moving back when the player drags equipped gear into an occupied bag slot. A rejected move keeps both items and produces no live inventory changes. Moves check the current wallet without changing it. A broken piece can be removed or repaired in place.

## Equipment move counts

For a `7034/00` move touching equipment, the agent rejects a count larger than the source stack with `InvalidTarget` before planning any automatic off-hand move. Zero still maps to one for equipment. Bag splits keep their own count rules.

On a disposable character, put one Copper Bow (215) in slot 19. Request a move to slot 6 with count two, reconnect and check that the bow remains in 19. Retry with count one. Repeat with a sword (71) and shield (251) equipped and bag slot 17 free. Only the valid retry should put the shield in 17, the sword in 19 and the bow in 6. Check the gold balance after each reconnect. The excessive count is a server validation test. There is no known way to select two copies of one weapon in the 1.696 UI.

## Native evidence and server policy

REA identified the same 1.696 executable as the [request review](official-request-review.md). A focused read-only Ghidra pass over `00CDE110` mapped the following inventory failure values to the local Media text keys. The full automatic analysis timed out. The focused pass recovered the relevant switch and the text references.

| B034 failure | Meaning |
| --- | --- |
| 180E | Incompatible equipment |
| 1810 | Level or mastery too low |
| 1816 | Gender mismatch |
| 182F | Region mismatch |
| 1832 | Incompatible clothing families, localized by race |
| 1837 | Cannot equip a broken item |

The item table's field 58 is female (0), male (1) or unrestricted (2) for ordinary human equipment. Model matching uses the supplied character identifiers. The packed text also has distinct arrow and bolt restrictions.

### European armor mastery

REA identified the six European mastery labels and the higher-level error in 1.696. In a read-only Ghidra pass, `01064A90` checks four requirement pairs. Flag `20` checks character level for kind 1. Flag `100` checks mastery IDs above 10 through `0105E2D0` and stops at the first qualifying rank. The tooltip at `00C81A90` colors individual alternatives separately. Both use the kind array at offset `C0` and the minimum ranks at `D0`. These offsets and flags are hexadecimal.

The shared reader uses Media columns 32–39 in pairs. An explicit character level must be met independently. One listed mastery at or above its own minimum suffices. The server treats absent mastery rows as rank zero, consistent with the roster sent at login. This allows zero-rank starter armor. The first numeric threshold remains available to the existing loot selector. Job and guild rank rules are separate and remain open.

| European male chest piece | Qualifying mastery at rank 13 |
| --- | --- |
| 11588 Heavy armor | Warrior |
| 11840 Light armor | Warrior, Rogue or Cleric |
| 12092 Robe | Wizard, Warlock, Bard or Cleric |

The packed move test uses a level 110 character with Warrior 12 and Rogue 13. Try both directions of a swap with 11588. The server should reject it with `1810`, keep both slots and queue no writes. Equip 11840 successfully. Try 12092 before and after raising Cleric to 13, with other clothing slots empty. Confirm it works only after the promotion. Native UI, the choice of error on a live server and persistence across reconnect still need a live check. This change validates new moves and leaves existing inventories intact.

A character can wear a shield with an empty main hand. Removing the weapon keeps the shield equipped and its defense active. Sword and blade accept a Chinese shield. One-handed sword, warlock staff and cleric rod accept a European shield. Bow and crossbow take arrows and bolts respectively. Garment and robe currently exclude the other two apparel families in their respective regions. The light and heavy families may mix. Confirm the exact combinations in live play.

### Mixed apparel after breakage

The server counts a broken piece for clothing compatibility until it leaves its slot. It gives no defense while broken. This is a server rule awaiting live comparison.

Use a disposable level 40 Chinese male character with 40 STR and 40 INT. Use +3 items with zero variance.

1. Equip Armor chest 3637. Record both defenses, then equip Protector legs 3641. Both values should increase.
2. At zero leg durability, expect chest-only defense. Try exchanging the chest with Garment 3643 in each direction. Expect `1832` and unchanged items. Restoring full leg durability should restore both defenses.
3. With the legs broken again, move them to an empty bag slot. Equipping them should fail with `1837`. The garment can now replace the chest. Reconnect and check that the garment is worn and the broken legs and original chest are in the bag.

The packed test `broken_protector_loses_defense_but_still_occupies_the_leg_slot` sets durability directly. It does not simulate combat wear, merchant payment or reconnect.

### Changing weapons with a shield or ammunition

REA located the inventory slot assertions near `014A5BC8`. In the read-only 1.696 Ghidra review, `00881020` sends a single `7034/00` request. On success `008780B0` reads the primary source, destination and 16-bit quantity. The reply continues with a one-byte count at `00876120`. Each supplementary inventory move has an operation byte of zero, two absolute slot bytes and a 16-bit quantity. The writer at `00878600` agrees. The receiver at `00D97E60` applies the primary move first, then calls `00D986B0` for the additional rows.

Our server uses this list to put an incompatible shield or ammunition stack in the first free backpack position after a weapon change. It keeps compatible off-hands equipped. Directly equipping an incompatible off-hand still fails with `180E`. No space for the displaced item means `1807` and no changes. This is a server policy. The native packet layout alone does not establish the official server's choice of slot or which drag gestures the live client permits.

Removing a sword needs just one free bag slot. If the bag is now full and the main hand is empty, equipping a bow frees its original slot for the shield. If the sword is still equipped, it takes the bow’s slot and the shield needs another free slot. Without one, the entire swap fails. Removing a bow or crossbow still stows its ammunition.

Whole moves, swaps and capped merges run on a draft. The database transaction checks ownership, wallet and every affected slot, including empty destinations. Only a successful commit updates the live inventory and sends the receipt. Run the `equipment_followups` tests with the 1.696 agent and protocol packages enabled together, `--include-ignored`, local Media and a disposable `SILKROAD_TEST_DATABASE_URL`. They cover both races, complete ammo stacks, explicit refusal, full bags, stale slots, rollback and retry.

### Swapping and unloading ammunition

With a Copper Bow equipped, drag 20 arrows from slot 7 onto ten in bag slot 18. Official iSRO 1.696 displays ten equipped and 20 in the bag. Moving the bag stack back restores 20 equipped and ten in the bag. The local server now saves both complete stacks in one swap, even for overlap count one. The previous merge left 19 equipped and 11 in the bag after the first drag.

Run `offhand_swap_checks_the_return_stack_but_allows_unloading` with local Media and a disposable database. With no bow, start with 20 arrows (62, variance zero) in slot 7, five (variance 27) in 17 and ten (unset variance) in 18. Moves from 7 to either occupied slot must fail with `180E` because the returning arrows require a bow. Moving to an empty bag slot still unloads all 20. Equip the bow and check the swap above, including the saved quantities after reconnecting.

### Weapons, shields and the last shot

In the local 1.696 executable, REA found the ammunition, weapon and HP/MP failure keys in the range starting at `01497F78`. Read-only Ghidra inspection of `00CDD5A0` confirmed `300D` for wrong equipment, `300E` for insufficient ammunition (arrow or bolt text by origin), `300F` for a broken weapon, `3004` for low MP and `3013` for low HP. The server pairs a rejected `B070` with `B074` completion. A previously announced draw also gets the existing `B071` interruption.

`00DB8940` reads the two-byte `3201` count. `00AEF830` sets the quantity in slot 7. `00AE90B0` and `00AEF8D0` clear the exhausted slot and refresh the display. The client sends no reload request, so the server reloads.

When a shot leaves the off-hand empty, or with too few for the same attack, the agent moves the next stack from the bag and sends an ordinary `B034` move to slot 7 after `3201`. The same item comes first, then any other ammunition of that type, each from the lowest slot. A rest that is too small for a skill with several bolts changes places with a stack that is enough. The same happens before a shot if the off-hand is empty. A shield or the wrong ammunition stays. This is a rule of the owner. How the official server chose the stack is unknown.

The agent checks active skill weapon columns 50 and 51, weapon and shield `reqi` parameters, and the `cnsm` ammunition type and quantity from Media. We treat repeated weapons as alternatives and check a required shield separately. Player attacks recheck the hands, ammunition and both vitals at draw and release. A failed check spends nothing and stops retrying the attack. As with support skills, the caster must survive the HP cost. Passive equipment conditions and non-hand requirements are separate.

Run the `attack_ammunition`, `attack_equipment`, `attack_cost`, `ammunition_update` and `rejected_cast` tests with local Media and a disposable test database. The temporary-table test checks the last two three-bolt shots, deletion of only slot 7 and rejection of the third shot.

The live comparison remains open. Equip bow 215 with one arrow and a reserve stack. Fire skill 70, verify a single zero count, the reserve moving to the hand and a second shot. Repeat with crossbow 10733, six bolts and skill 8130. Expect three then zero. Verify the refusal on a short stack, check the reserve and reconnect. Try switching to a sword during preparation and test a broken weapon. Compare the displayed messages, costs, absence of damage on rejection and ability to attack again after re-equipping.

## Passive skills and worn gear

The 1.696 skill reader at `01057B80` records up to five `reqi` pairs. The hand check at `006E2BD0` tests slots 6 and 7 against explicit item types before falling back to the two weapon columns. The tooltip at `010335F0` uses the `reqn` flag to choose Essential Item or Required Item. The local Media descriptions of Faith, Charity and the Cleric defense passives specify a rod together with robes or light armor.

The server reevaluates learned passive ranks when gear changes, breaks or is repaired. Essential pairs require both items. The local rule for armor is at least one unbroken piece of the requested class with no other working armor class mixed in. The exact number of pieces, mixed sets and broken gear behavior need live comparison. Eligibility does not implement every underlying effect, particularly conditional healing, resistances and reflection. No new packet is needed. Existing character totals travel in `303D`.

Run the `passive_equipment` tests with the local Media archive and `--include-ignored`. For the pending live check, equip a Warrior with passive 7315 and a one-handed sword. Compare defense on switch, break, repair and reconnect, accounting for the item's own stats. Check that switching to an axe enables 7890 instead. On a Cleric with 10296 and 10313, compare rod plus light armor with robes, missing rod and a mixed set. The isolated tests measure +9 physical and +25 magical defense above identical gear without the passives at rank one.

## Reproduction

Run `cargo test --locked -p silkroad-agent --bin silkroad-agent -- game::equipment:: --include-ignored` with `SILKROAD_MEDIA_PK2` set to the local Media archive. The test uses real equipment definitions, including separate ring slots and European off-hands. It verifies that rejected moves preserve inventory metadata, combat stats and the pending write list.

For an isolated native protocol check use the [merchant probe](npc-merchants.md) with a disposable level 1 European male at Balbardo, starting from the repaired 99,938 gold fixture. Add these one-unit items to its bag before connecting.

| Slot | Reference | Upgrade | Durability |
| --- | --- | --- | --- |
| 18 | 10738 | 1 | Full |
| 19 | 10739 | 4 | Broken |
| 20 | 11468 | 1 | Full |
| 21 | 10740 | 1 | Full |
| 22 | 71 | 1 | Full |
| 23 | 14537 | 1 | Full |
| 24 | 14573 | 1 | Full |
| 25 and 26 | 14501 | 1 and 2 | Full |

Run `npc_menu_probe` with the isolated agent address and `equip`, then reconnect with `equipped`. The probe checks a dagger swap that stows the shield in slot 18, a rejected shield equip, and a return to the one-handed weapon. It also compares 303D attack values, equips jewelry, swaps the rings and checks all eleven items and the balance on reconnect. Public slots 9 to 12 correspond to persisted positions 8 to 11. Only the persistence layer translates these positions.

For the live comparison, exercise the same moves in the official client and Rust. Check the two different ring upgrades after reconnect, verify the broken item can still be taken off, and compare the failure messages and displayed attack. The automated scenarios do not establish native UI behavior.

## Equipment rolls

The server's character stats and Rust item tooltips consume `RefItemData::bonuses`. The native 1.696 paths below were checked in Ghidra using the shifts before the 64-bit right-shift helper. Each column is five bits, starting with the least significant bits.

| Item | Reader | 0 | 1 | 2 | 3 | 4 | 5 | 6 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Weapon | 00760FB0 | durability | physical reinforce | magical reinforce | hit | physical attack | magical attack | critical |
| Armor | 0075EF20 | durability | physical reinforce | magical reinforce | physical defense | magical defense | parry | |
| Shield | 00760820 | durability | physical reinforce | magical reinforce | block | physical defense | magical defense | |
| Accessory | 0075EAB0 | physical absorption | magical absorption | | | | | |

Weapon attack endpoints share a roll within each damage type. The client truncates each endpoint after adding the normal upgrade increment, and truncates rates before adding them to character totals. Defense and absorption retain fractions. Reinforcement is exposed for display. This inspection did not establish additional character-level scaling from reinforcement or the behavior of advanced elixirs, magic options or set effects.

Run the packed equipment tests with `SILKROAD_MEDIA_PK2` set, including `packed_equipment_bonus_fields_match_1696`. For a manual check, compare shield 251 at variance 1015808 (31 shifted left 15) and at zero. Blocking should rise from 10 to 20 while physical defense remains 2.0. Compare armor 905 with the same variance. Physical defense should rise from 10.4 to 12.7 instead. Check the item tooltip and the character panel separately.

## Splitting a backpack stack

In 1.696, the native inventory writer at `00881020` sends `7034` operation 0 with two absolute slot bytes and a little-endian 16-bit count. A normal drag uses the whole stack. The `B034` handler reaches `00D990E0` for a bag pair. A positive partial count on an empty destination leaves the remainder in the source and creates a second stack. REA confirmed the native overlap count assertion at `014A5BC8`. These are static findings.

The agent accepts a split of a valid consumable stack into an empty unlocked bag cell. Zero, oversize, same-cell and partial moves onto an occupied slot fail. Send the entire source count for normal merges and swaps. Existing equipment and chest rules are separate. The agent queues a guarded database update and insert together behind preceding inventory writes, holds the inventory until completion and acknowledges only a committed split. A changed source quantity, item or variance, or an occupied destination prevents both writes. No schema change is required.

Run the `bag_split` tests in game-base and protocol. Run `stack_split_database_rejects_stale_source_and_occupied_target` with `--include-ignored` and `SILKROAD_TEST_DATABASE_URL` pointing to a disposable Postgres instance. For the outstanding live check, split three of ten potions into an empty slot with the official client, reconnect, verify seven and three, then merge them back and verify ten.

## Dragging onto a full stack

For a backpack pair, the 1.696 handler `00DAC660` passes the source and target into `00D990E0`. REA found the matching-item and maximum-count assertions at `014A5A8C` and `014A5B70`. Ghidra and the instructions at `00D9940E` show the second item's count compared to the maximum. When the destination is full the source count goes to the destination, and the source becomes full. A destination with space takes as many as fit.

The server reports the source count on a swap, the number transferred on a merge and zero if both matching stacks are already full. Both sides of a swap share a database transaction. Run `bag_full_stack` with the disposable database and `--include-ignored` for success, refusal and rollback tests. Live verification is pending. Drag 12 potions onto 50 of the same kind with a limit of 50, confirm 50 and 12, then drag the 50 onto the 12 to get 12 and 50. Check both slots after reconnecting in each client.
