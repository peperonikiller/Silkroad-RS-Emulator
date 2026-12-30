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

## Ruby and Jade Tablets

The 12 unassigned pools in `tablets.ron` each list 14 Ruby and 14 Jade recipes from the 1.696 pack. Item data establishes recipes and ingredients. It does not supply server drop probabilities. No production profile uses these pools. The packed test generates a temporary profile with guaranteed rolls for coverage. Do not enable live rolls without verified rates and level assignments.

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
expected selections = chance Ã— global rate Ã— chance modifiers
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
and picks the existing small/medium/large gold item based on the final amount. If a monster's level is absent from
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
inclusive range. For example, guaranteed silver with 15–25 copies creates separate one-coin
ground items. One 35% roll for 1–3 enhancers uses a single copy and a uniform item quantity.
Ordinary loot multipliers do not change these chances or amounts. Named assignments and level
bands may both apply. Test the combined totals whenever adding profiles.

### Unique loot

See `uniques.ron`. `unique_loot` names one profile and the pools that it replaces. It applies to
Unique and Unique2 monsters, except treasure boxes and `_DROP` proxies. The replaced pools leave the
monster's ordinary profiles and the named profile runs instead. All other rolls and rewards stay.

- The attempt counts are fixed. World rate, party and rarity multipliers do not change them.
- Gold amounts and plus levels keep the rarity bonus. Item stacks do not.
- A monster that another monster summoned (`SpawnedBy::Monster`) never uses this profile.

Shipped values, which are a local choice: 10 pieces of equipment, 10 elixirs and 15 gold drops per
kill. Each piece of equipment has a 5% chance to be a Seal item, against 0.1% elsewhere.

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

The base profile supplies fallback rolls. The shipped level profiles retain the three progression tokens
through level 70 and roll gold at 90% from level 71 through 110. Extra monster profiles can add more rolls.

Each token rolls at 20%, a local choice that replaces the imported 96.67%. Official iSRO 1.696 odds are
unconfirmed. Levels 21 through 23 and 41 through 43 roll two token types separately. Monster rarity, party and
global multipliers still apply.

Reinforcement elixirs roll at 0.3% to 0.45% from monster level 21 through 70, 1.5 times the imported values, and
at 0.5% from level 71. These are local choices too. Uniques use their own fixed count.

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

Every shipped level band rolls equipment once per attempt. Inside a successful slot, general and Seal entries have weights 999 and 1. This approximates the [SRO Codex gear-slot reference](https://srocodex.com/mechanics/drops). The exact iSRO 1.696 server odds are unconfirmed. Global and rarity multipliers affect the number of selections, not this split. The existing level-specific equipment and reinforcement chances and enhancement weights are retained. Deploy base.ron and level-tokens.ron together.

Equipment from monsters rolls every white stat uniformly from 0 to 31 and has 75/20/5 percent chances of zero, one or two eligible blue options: STR, INT, HP, MP, attack rate or parry rate. The odds are the same at every level. The item's degree sets the range of a blue. Client data does not establish these weights, so they are a local choice, on by default since 29 December 2026. Set `local-drop-stats = false` under `[game.loot]` to turn them off. Rolled values are generated before spawn and retained on pickup and save. Player discards, quest rewards and purchases are not rerolled.
