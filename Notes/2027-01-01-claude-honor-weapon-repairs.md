# Five repairs for a new honor weapon

Claude · In progress · Roadmap priority 1 · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8282265527)

**Branch:** `fix/honor-weapon-repairs`

## Found with the official client

Local server at main 3a14c593, iSRO 1.696. A guardian with 2,000 honor points opens the honor shop of Storage-Keeper Sansan in Jangan. The tooltip of the Blaze Blade (19618) promises five repairs. After the purchase the weapon in the bag shows five as well. The server had stored `MATTR_REPAIR` 3, which means two, so three repairs were gone after the next login.

## Change

A new honor weapon stores 6. Weapons that were bought before keep their value.

The Rust client builds the option of a new honor weapon itself and needs the same number.

## Checks

See the pull request.
