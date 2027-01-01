# Five repairs for a new honor weapon

Claude · Done · Roadmap priority 1 · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8282265527)

**Branch:** `fix/honor-weapon-repairs`

## Found with the official client

Local server at main 3a14c593, iSRO 1.696. A guardian with 2,000 honor points opens the honor shop of Storage-Keeper Sansan in Jangan. The tooltip of the Blaze Blade (19618) promises five repairs. After the purchase the weapon in the bag shows five as well. The server had stored `MATTR_REPAIR` 3, which means two, so three repairs were gone after the next login.

## Change

A new honor weapon stores 6. Weapons that were bought before keep their value.

The Rust client builds the option of a new honor weapon itself and needs the same number.

## Checks

- Official client, local server with this branch: the weapon bought before the change shows two repairs after the next login, the one bought with it shows five (stored 3 and 6).
- New test `a_new_honor_weapon_has_the_five_repairs_of_the_shop`.
- Full server check on 8b2dc05d: 2,095 standard and 405 asset or database tests passed, all 12 scenarios passed. Two tests fail on unchanged main (2097185d) as well: `packed_party_buff_walks_only_for_a_nearby_member_and_pays_once` and `pouch.test.mjs`. Not run: two winter boss tests, one GM test and 13 website test files without their packages.
- Open: spending all five repairs was not played. The charges themselves were checked in server PR 83.
