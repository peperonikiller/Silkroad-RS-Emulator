# Custom Loot Tables

Loot is defined entirely in versioned `.ron` files shipped with the server or provided by as a custom configuration.
Still, the `Media.pk2` file from an install provides the specifically available items.

## Overview

- Definitions live in `.ron` files inside the directory configured under
  `[game.loot]` (`directory`). Relative paths resolve against the server process working directory, consistent with
  other configuration values.
- All files below that directory are loaded **recursively** and sorted lexically, but file order does not control
  precedence.
- Files are read once at startup and compiled into immutable runtime tables. There is no hot reloading; invalid
  definitions abort startup with source-aware error messages collected from all files.
- Every definition must validate against the Media catalogue: item codes must exist, monsters in assignments must be
  known, and gold/equipment generators must be able to produce output for every applicable monster level.

## Monster level gap

Under `[game.loot]`, `monster-drop-level-gap = 6` permits ordinary loot when the credited
character is at most six levels above the monster. A level 8 player can loot a level 2 monster.
At level 9 the same kill yields no ordinary items or gold. A stronger monster remains eligible.
The comparison uses the current level before the kill's XP, even after a player has lost a level.
For shared loot the winning party's credited killer determines eligibility before distribution.

This check precedes the ordinary, fixed and extra loot rolls, including level tokens.
It also applies to sealed runes, Dimension Holes, Forgotten World talismans and hunting specialty
boxes. Character-only draws keep their original odds for the five `ITEM_EVENT_` rewards above
the cutoff. A blocked rune gives no replacement draw. The check does not
change the existing quest objective, event, XP, battlefield completion or player drop rules.
A quest or event can still have its own eligibility limits.

The July 2025 shard backup contains `_SharedContentConfig` row 4100,
`MONSTER_DROP_LEVEL_GAP`, with value 6. Vanguard separately specifies 9 and enables
`BYPASS_GAP_UNIQUES_DROPS`. The owner selected the shard limit for every rank, including
Giants, Uniques, Unique2 and party variants. The backups establish the settings. The inclusive
comparison and exceptions are local policy pending retail confirmation.

## Ruby and Jade Tablets

The 12 recipe pools in `tablets.ron` remain a fixture for guaranteed pickup tests. The live
`world-alchemy_tablet` pools in `level-tokens.ron` follow the supplied item weights and class rolls.

Run the loot library tests and the ignored agent test `packed_monster_tablets_are_usable_and_survive_pickup` with local 1.696 Media and a migrated disposable database.

## Crafting materials

The pools `crafting-materials` and `crafting-recipes` in `base.ron` are a local rule, not reference data. They give the raw materials and scrolls of the Craft window a source from level 101 on. See [crafting](systems/crafting.md#where-materials-come-from).

## Configuration

```toml
[game.loot]
directory = "configs/loot"
rate = 1.0
```

- `rate` globally multiplies the expected successful pool selections. It must be finite and non-negative. Values above
  `1.0` produce multiple selections per attempt instead of saturating at 100%
  (see [probability semantics](#probability-semantics)).

## File structure

Every file has a versioned root and may contribute any subset of definitions:

```ron
(
    version: 1,
    default_profile: None,
    pools: [],
    profiles: [],
    level_assignments: [],
    monster_assignments: [],
    rarity_modifiers: [],
    party_modifier: None,
)
```

Definitions use vectors of named records rather than maps, which lets the loader detect duplicates reliably:

- **Pools** and **profiles** are referred to by name. Names must be unique across all files; duplicates are an error
  reporting both locations.
- Exactly **one** default profile must be declared across the whole directory.
- A monster may have at most **one exact assignment**.
- **Level assignment** ranges are inclusive and may not overlap.
- At most one modifier may be declared per rarity kind, and at most one **party modifier** overall.

## Probability semantics

A profile contains rolls. Each roll names a pool and has a positive integer `attempts` count and a `chance` in the range
`0..=1`. Rolls are independent, so gold, consumables, and equipment can drop together.

For each configured attempt:

```text
expected selections = chance Ãƒâ€” global rate Ãƒâ€” chance modifiers
```

The expected value is split into `floor(expected)` guaranteed selections plus one extra selection made with probability
equal to the fractional remainder. This results in rates above `1.0` being actually useful. The rarity
`attempts_multiplier` (an integer) multiplies the attempt count before this calculation.

A successful selection picks exactly one entry of the pool using its integer weight; weights do not need to sum to any
fixed value.

Generation is limited to **128 drops per death**. Compilation checks base rolls and existing extra rewards
against the limit. Named encounter groups share the reserved reward space. Their combined maximum with
other rewards must leave room for ordinary drops. In a saturated roll the world pass stops at the remaining
space, so the named rewards can still run. See [encounter assignments](systems/unique-drop-audit.md).

## Assignment resolution

For each dead monster:

1. The base profile comes from the matching inclusive level band (`level_assignments`), or the default profile if no
   band matches.
2. An exact monster assignment modifies this:
    - `Add`: run the base profile, then the assigned profile.
    - `Replace`: run only the assigned profile.
3. Runtime modifiers are applied on top: first the rarity-kind modifier of the actual spawned variant
   (champion/giant/etc.), then the party modifier if the spawn carries the party bit.

Multipliers multiply and upgrade bonuses add.

## Generators

### `Gold`

Samples an amount from the level-appropriate inclusive range of `levelgold.txt`, applies the gold amount multipliers,
and picks the existing small/medium/large gold item based on the final amount. Unless the shipped high-level extension below applies, if a monster's level is absent from
`levelgold.txt`, the generator produces no gold for that monster; malformed ranges still cause an error on startup.

### `Item`

Drops an exact stackable/expendable item by its code name:

```ron
generator: Item((
    code: "ITEM_ETC_HP_POTION_01",
    amount: Uniform(min: 1, max: 3),
))
```

Item codes resolve exclusively through data provided by `Media.pk2`. Supported records are ordinary stackable items
(potions, arrows/bolts, scrolls, etc.). Gold currency, pet/COS items, trade goods, avatars, inactive records, and
non-droppable records are rejected. Amount distributions must stay within the item's maximum stack size.

### `Equipment`

Selects generated equipment from a precompiled candidate set:

```ron
generator: Equipment((
    origins: [Chinese, European],
    kinds: [Weapon, Shield, Clothing, Jewelry],
    item_rarities: [General],
    upgrade: Weighted([
        (weight: 90, value: 0),
        (weight: 9, value: 1),
        (weight: 1, value: 2),
    ]),
))
```

Shared equipment uses the monster level and the pack's item class. The compiler indexes eligible classes
1 through 33 by origin, kind and rarity. The picker uses the occupied buckets in `world_classes`
and samples uniformly within the selected class. Equip requirements play no part in this roll.
Keep the upgrade distribution and any modifier bonuses separate from class selection.
Items with set identifiers, set names or exchange rarities stay out of the shared buckets.

### Independent rewards

See `progression.ron`. Each `extra_rewards` source names monsters or an inclusive level band
and Unique flag. A matching profile runs separately after ordinary loot. Its copy count is an
inclusive range. For example, guaranteed silver with 15â€“25 copies creates separate one-coin
ground items. One 35% roll for 1â€“3 enhancers uses a single copy and a uniform item quantity.
Ordinary loot multipliers do not change these chances or amounts. Named assignments and level
bands may both apply. Test the combined totals whenever adding profiles.

`fellow.ron` gives Enhanced Water of Life for fellow pets the same way, in the eight level tiers of the
items up to 140. The 2% are a local choice.

### Unique loot

See `uniques.ron`. `unique_loot` names one profile and the pools that it replaces. It applies to
Unique and Unique2 monsters, except treasure boxes and `_DROP` proxies. The replaced pools leave the
monster's ordinary profiles and the named profile runs instead. All other rolls and rewards stay.

- The attempt counts are fixed. World rate, party and rarity multipliers do not change them.
- Gold amounts and plus levels keep the rarity bonus. Item stacks do not.
- A monster that another monster summoned (`SpawnedBy::Monster`) never uses this profile.

The owner requested greater rewards for less frequent spawns. The values below are
local tuning. The mean of the configured minimum and maximum respawn times selects
the highest applicable bonus in `respawn_bonuses` (seconds). The remaining countdown,
the 15-second alive poll and the elapsed fight time do not affect rewards.

| Minimum mean interval | Gear rolls | Elixirs | Gold piles | Additional Seal | Mean Seals |
|---|---:|---:|---:|---|---:|
| Base | 10 | 10 | 15 | None | 0.50 |
| 90 minutes | 12 | 12 | 15 | 10% for one | 0.70 |
| 3 hours | 13 | 13 | 17 | 20% for one | 0.85 |
| 4 hours | 15 | 15 | 18 | 35% for one | 1.10 |
| 6 hours | 16 | 16 | 20 | 50% for one | 1.30 |
| 12 hours | 18 | 18 | 20 | One guaranteed | 1.90 |
| 24 hours | 20 | 20 | 21 | Two guaranteed | 3.00 |

Each regular Unique gear roll retains its 5% Seal chance. Counts assume eligible gear.
The bonus only applies to an open-world timer ID with no summoner. Instances and
unscheduled kills retain their normal rules. World overrides feed the same timer
registry. The 29 shipped world timers average 45, 135, 180 or 270 minutes before
overrides. The 24-hour band is available without lengthening any timers. No bonus
multiplies named loot, character rewards or party modifiers. Compilation reserves
room for the largest applicable bonus and encounter rewards within 128 drops.

### Equipment by area

See `areas.ron`. `area_equipment` lists areas whose monsters only drop Chinese or only European
equipment. The place of death decides. It covers ordinary, Seal and Unique equipment from the shared
selector. Named rewards are not filtered.

- Area names come from `refregion.txt` in `Media.pk2`. The server logs a warning for an unknown name.
- `regions` adds single regions which that file does not list.
- Caves and dungeons drop both kinds, even inside a listed area. So does every area without an entry.

Shipped values, which are a local choice: Chinese around Jangan and Donwhang, European around
Constantinople, Asia Minor and Samarkand. The land of a fortress follows the town around it.

## Distributions

Amounts and upgrade levels use one of three distributions:

```ron
Fixed(5)
Uniform(min: 1, max: 3)
Weighted([(weight: 90, value: 0), (weight: 10, value: 1)])
```

All ranges are inclusive; weights must be positive.

## Example

A fuller example demonstrating consumables, equipment, level bands, a monster-specific extra profile, and modifiers:

```ron
(
    version: 1,
    default_profile: Some("world-default"),

    pools: [
        (
            name: "gold",
            entries: [(weight: 1, generator: Gold)],
        ),
        (
            name: "basic-consumables",
            entries: [
                (
                    weight: 3,
                    generator: Item((
                        code: "ITEM_ETC_HP_POTION_01",
                        amount: Uniform(min: 1, max: 3),
                    )),
                ),
                (
                    weight: 2,
                    generator: Item((
                        code: "ITEM_ETC_MP_POTION_01",
                        amount: Uniform(min: 1, max: 2),
                    )),
                ),
            ],
        ),
        (
            name: "level-equipment",
            entries: [
                (
                    weight: 1,
                    generator: Equipment((
                        origins: [Chinese, European],
                        kinds: [Weapon, Shield, Clothing, Jewelry],
                        item_rarities: [General],
                        upgrade: Weighted([
                            (weight: 90, value: 0),
                            (weight: 9, value: 1),
                            (weight: 1, value: 2),
                        ]),
                    )),
                ),
            ],
        ),
    ],

    profiles: [
        (
            name: "world-default",
            rolls: [
                (pool: "gold", attempts: 1, chance: 1.0),
                (pool: "basic-consumables", attempts: 1, chance: 0.08),
                (pool: "level-equipment", attempts: 1, chance: 0.015),
            ],
        ),
        (
            name: "early-game",
            // Level assignments replace the *default* profile for a band.
            rolls: [
                (pool: "gold", attempts: 1, chance: 1.0),
                (pool: "basic-consumables", attempts: 1, chance: 0.15),
            ],
        ),
        (
            // Executed in addition to whatever base profile applies.
            name: "tiger-woman-extra",
            rolls: [
                (pool: "level-equipment", attempts: 2, chance: 0.5),
            ],
        ),
    ],

    // Replace the default base profile for matching (inclusive) level bands.
    // Ranges may not overlap.
    level_assignments: [
        (levels: (min: 1, max: 20), profile: "early-game"),
    ],

    // Each monster may have at most one exact assignment.
    monster_assignments: [
        (
            monster: "MOB_CH_TIGERWOMAN",
            mode: Add,
            profile: "tiger-woman-extra",
        ),
    ],

    rarity_modifiers: [
        (
            rarity: Champion,
            attempts_multiplier: 2,
            chance_multiplier: 1.0,
            gold_amount_multiplier: 1.5,
            stack_amount_multiplier: 1.5,
            equipment_upgrade_bonus: Uniform(min: 0, max: 1),
        ),
        (
            rarity: Giant,
            attempts_multiplier: 3,
            chance_multiplier: 1.0,
            gold_amount_multiplier: 2.0,
            stack_amount_multiplier: 2.0,
            equipment_upgrade_bonus: Uniform(min: 0, max: 2),
        ),
    ],

    party_modifier: Some((
        attempts_multiplier: 1,
        chance_multiplier: 1.5,
        gold_amount_multiplier: 1.5,
        stack_amount_multiplier: 1.5,
        equipment_upgrade_bonus: Fixed(0),
    )),
)
```

## Shipped defaults

The owner's **Rate analysis.zip** raw CSVs take priority. **Drop tables silkroad R.zip**
supplies additional assignments and the Coin class. These are server reference exports.
They do not establish the live iSRO economy. The global server rate, rarity and party multipliers,
Unique base profiles, area rules and local crafting rewards remain in place. No executable
multiplier preset is applied. The base profile is a fallback outside the 1-190 level bands.

### Level rolls

- Gold rolls at 70% for levels 1-39 and 90% thereafter. All 140 inclusive ranges match
  1.696 Media. Only the shipped configuration opts into `extend_gold_to_190`. Missing rows
  141-190 repeat the last twenty levels, adding 70 minimum and 147 maximum per cycle.
  The same deltas hold for every twenty-level pair in the export. A real Media row wins.
- Ordinary equipment uses the Equip group chance with the existing level and area selector.
  RareEquip contains values above one, so retain the existing Seal split. Plus weights use
  differences of cumulative thresholds in millionths through +10 before rarity bonuses.
  The export does not define how to enforce ReqOnlineTime. No online-time gate was added.
- The four B elixirs begin at level 15 (0.0896%) and reach 0.16% at level 70.
  Progression tokens retain the owner-selected 20% for 1-23, 21-43 and 41-70. Overlap means two rolls.
- Use one roll per nonzero class group. Ammo and return scrolls each combine mutually
  exclusive tiers into a single roll with proportional weights, preserving each marginal
  chance and the 128-object budget. Relative times absolute is a local weighting choice
  for recovery potions. Cure 6 falls back to 5 and Recover 7 to 6. Scroll groups 2 and 3
  use matching return scroll tiers in Media. Do not enable disabled catalogue items.
- The trailing empty Equip and tablet tiers after 110 and both stone classes after 120
  are treated as missing progression by owner request. Repeat the last populated ten levels
  in order. Reuse the preceding tier's weights for tradeable codes that exist in the next
  degree, starting with degree 12. Cap tablets at degree 12 and stones at degree 15.
  These extensions and the 181-190 continuation of constant classes are local estimates.

### Named rewards

Direct item rolls are independent, once per kill without world modifiers. The 991 primary
rows and 77 additional R rows cover 422 monster codes. The primary wins 22 conflicting
Envy key rows. A uniform 0-1 quantity halves the positive drop chance. Four Bone Roc scrolls
each use a 3-9 stack plus one to three stacks of seven. This gives every quantity 10-30
with equal probability without exceeding ten per stack. Vicious Shadows copies field
materials only. The field token paths remain separate.

The 97 primary group paths comprise 53 encounter targets, 16 Shipwreck targets and 28
existing Togui and Flame collection paths. Keep Haroeris and Seth proxy rewards on the boss.
Use the existing group draw logic. Overlap and magic group definitions are incomplete.
Reserved custom conditions and pet-specific class behavior require independent verification.

### Partial R groups

Of 206 reviewed assignments, 161 use `partial-groups.ron`, 18 use character checkout and 27 remain excluded.
The R export leaves the final item probability blank for incomplete groups. Locally we
interpret each SelectRatio as an absolute share of one draw. The remainder produces no
item. Multiply DropRatio by the eligible share sum before using the engine's equal-weight
selection. This preserves the chance of every retained item even when another is restricted.
These are modeled chances for eligible kills, with no player or world multipliers.

| Group | Targets | Calculation | Effective chance per kill |
|---|---:|---|---:|
| 107, degree 9 Seal clothing and jewelry | 78 | 0.000005 times 89 shares of 0.0000001 | 0.00000000445% |
| 111, degree 9 Seal weapons and shields | 78 | 0.00000001 times 15 shares of 0.0000001 | 0.0000000000015% |
| GOLD_COIN, Vicious Shadows | 5 | 1 times 0.1, then a uniform zero or one copy | 5% |

Both Seal groups target the same monsters and roll independently. Two restricted event
necklaces in group 107 retain no-drop shares. These exceptional equipment rolls are in
addition to ordinary Seal selection. Event or proxy templates may bypass generic loot.
Treating the shares as relative weights instead would increase the group 107 chance
to one in 200,000 and group 111 to one in 100 million, and raise the coin chance to 50%.
No verified draw logic supports that increase.

### Character-only rewards

The separate `character-rewards.ron` list is opt-in for custom configs. These 18
R assignments grant to the credited character through inventory checkout. The
client receives ordinary gain packets after commit. They never use party loot,
the ground or an account chest. Draw once per copy with unused shares awarding
nothing. This is a local interpretation of the partial groups.

- White Snake rolls one or two draws. Each has 1.4% each for reverse return,
  global chat or a reinforcement catalyst.
- Seven field bosses roll one draw, except Bone Lord (two) and Tahomet (three).
  Each draw has 8.14% regular and 5.14% premium event card chances.
- Five Vicious Shadows bosses roll the two sealed runes separately. Each has
  a 50% gate, 10% item share and uniform zero or one copy, or 2.5% effective.

The seven consumables have no wire variance. A server-only stack marker in the
existing persisted variance field separates them from ordinary copies. Login
restores restrictions on the marked stack only. Block account and pet storage,
sale, public drops and exchange. Keep the original item action and item ID.
A full or busy bag queues the original bundle in memory for that login.
Free space before disconnecting. Unsubmitted rewards do not survive logout.

Keep the following 27 supplement rows disabled.

- Eight Temple assignments replace an economy that zeroes original token rolls in R.
  Retain primary rewards as a set to avoid stacking guaranteed coins on the original rolls.
- Fourteen summon and daily login card assignments lack the exact 1.696 item codes.
  Require a verified equivalent and working item action before substitution.
- Five premium pet gear assignments have 21 shares totaling 210%. The assigned gear
  generator does not support these pre-mall codes. Verify selection and gear handling first.

### Regeneration

Run from the server root using Python 3.10+ and a UTF-8 text export of 1.696 Media.
The importers regenerate the world profiles, gear plus weights and direct rewards.
Encounter and progression mappings are reviewed separately against the group exports.

```text
python tools/import_world_drops.py "Rate analysis.zip" "Drop tables silkroad R.zip" path/to/textdata
python tools/import_direct_drops.py "Rate analysis.zip" "Drop tables silkroad R.zip" --conflicts conflicts.csv
python tools/import_partial_groups.py "Drop tables silkroad R.zip" --report reviewed.csv
cargo test -p silkroad-loot
```

With SILKROAD_MEDIA_PK2 set, run the ignored agent tests `packed_supplementary_drops_keep_unallocated_probability`, `unique_drop_audit`,
`packed_fields_only_drop_the_equipment_of_their_people` and
`monsters_above_level_100_drop_crafting_materials_and_scrolls` before deployment.

### Ground loot restrictions

The server uses Media trade permission (column 16) as a conservative filter for bound items. The three
`ITEM_ETC_LEVEL_TOKEN_01` through `_03` currencies remain eligible by explicit exception. Eight non-tradeable
degree-10 magic stones were removed from the pool. A restricted named stackable in a custom pool fails
startup validation. Equipment candidates must also permit public drops and ordinary player exchange.
Weapons, shields and clothing require repair fees and usable durability. Jewelry has no repair fee.
The blue roll never includes the repair-invalid option.

The ground spawn check also covers events and GM drops. Non-storable quest objectives, carnival rubber
and caravan goods have dedicated pickup rules. Direct prize and purchase grants are unaffected.
Existing bound items remain bound.

A full bag ends the pickup request without claiming the drop. After making space, request it again.
Compatible stacks can still be filled without an empty slot.

## Monster equipment and reinforcement balance

Every shipped level band rolls equipment once per attempt. Inside a successful slot, general and Seal entries have weights 999 and 1. This approximates the [SRO Codex gear-slot reference](https://srocodex.com/mechanics/drops). The [Codex methodology](https://srocodex.com/about) describes IronSro v3.2. No Joymax 1.696 probability was verified. This estimate applies to successful world gear selections, separate from custom R groups and Unique bonuses. Global and rarity multipliers affect the number of selections, not this split. Deploy the loot directory with its matching server build.

Equipment from monsters rolls every white stat uniformly from 0 to 31 and has 75/20/5 percent chances of zero, one or two eligible blue options: STR, INT, HP, MP, attack rate or parry rate. The odds are the same at every level. The item's degree sets the range of a blue. Client data does not establish these weights, so they are a local choice, on by default since 29 December 2026. Set `local-drop-stats = false` under `[game.loot]` to turn them off. Rolled values are generated before spawn and retained on pickup and save. Player discards, quest rewards and purchases are not rerolled.
