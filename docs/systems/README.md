# Systems for the official 1.696 client

Each page here covers one system: its requests and replies, where the layout comes from, the rules the server applies, and what is still unknown. All systems are on by default. Many have been tried in the official client only in part or not at all. Each page says what was tried, and the [gap list](https://github.com/peperonikiller/Silkroad-Rust-Client/blob/main/Notes/ClientGaps/2026-12-23-official-client-gaps.md) has the results of the play tests. To turn one off, write `<name> = false` under `[game.systems]` in `configs/agent_server.toml` and restart the agent. A name that does not exist stops the start.

The agent needs the migrations of all systems, whatever the switches say. If one is missing it names the file and stops. Apply them with `cargo run --locked -p silkroad-migrate`.

Trading between players (`player-exchange`) and riding horses (`riding-horses`) are cargo features and on in a normal build. `--no-default-features` builds an agent without both. Pets and transports work either way. To leave out only one, add `--features` with the name of the other.

## Pages

| Area | Pages |
| --- | --- |
| Pets and trade | [Companions](companions.md), [fellow pets](fellow-pets.md), [jobs](jobs.md) |
| Items | [Cures](cures.md), [item extras](item-extras.md), [stat reset and gender scrolls](remaking-scrolls.md), [energy of life](energy-of-life.md), [item exchange](item-exchange.md), [boxes](item-boxes.md), [avatar clothes](avatars.md), [avatar options](avatar-options.md), [crafting](crafting.md), [item links](item-links.md), [experience and resurrection scrolls](boosters.md), [flowers](flowers.md), [monster summon scrolls](monster-summon-scrolls.md), [gathering with a quest item](gathering.md) |
| Movement | [Walls outdoors](walls-outdoors.md) |
| World | [Weather](weather.md), [news of the server](announcements.md) |
| Health | [Natural recovery](natural-recovery.md), [experience loss on death](death.md) |
| Shops between players | [Stalls and the stall network](stalls.md), [consignment](consignment.md) |
| Guilds | [Guild extras](guild-extras.md), [guild wars](guild-wars.md), [guild roles](guild-roles.md), [guild crests](guild-crests.md), [fortress war](fortress-war.md), [mercenaries](mercenaries.md) |
| Parties and people | [Party basics](party-basics.md), [party extras](party_extras.md), [party guide](party-guide.md), [party proximity](party-proximity.md), [academy](academy.md), [block list](block_list.md), [name changes](renaming.md), [titles](titles.md), [target support](target-support.md), [global chat](global-chat.md) |
| Fights between players | [Free PvP](free-pvp.md), [battle arena](battle-arena.md), [survival arena](survival-arena.md), [capture the flag](capture-the-flag.md), [stealth and detection](stealth.md), [trace mark and transformations](transformations.md) |
| Dungeons | [Caves and dungeons](caves.md), [closed places](closed-places.md), [Dungeon calls](dungeon-calls.md), [Battlefield of Infinity](battlefield-of-infinity.md), [Pharaoh's Tomb](pharaoh-tomb.md), [Jupiter](jupiter.md) and its [temple](jupiter-temple.md), [Arabia](arabia.md) and its [dungeons](arabia-dungeon.md), [Sky Temple](sky-temple.md), [Forgotten World](forgotten-world.md), [Vicious Shadows](vicious-shadows.md), [Test Arena and berserk level](test-arena.md), [Treasure boxes](treasure-boxes.md), [Fights of a party for a quest](quest-fights.md), [the end of the White Viper story](white-viper.md), [Egypt temple](egypt-temple.md) |
| Events | [Overview](events.md) |
| Single requests | [Request identification](request-identification.md), [messages that the server does not send](../official-message-review.md) |
| Item effects | [Set effects](set-effects.md), [Devil's Spirit and its scrolls](../devil-spirit.md) |

## How sure a layout is

- **Read from the client:** the official client's own code writes or reads these fields in this order and size.
- **Inferred:** the size is certain and the meaning comes from nearby code, text or game data.
- **Unknown:** listed as unknown. The server does not send or accept a guess.

A short reply is dangerous. When the official client reads past the end of a message it logs an assertion, keeps the old value of the field and continues (`006D85C0`, `005A4F60`). It then works with wrong data and can crash, for example on a missing object. A reply must contain every field its handler reads. The server skips a request that it cannot decode and logs a warning, so the player gets no answer to it.

## When a character is deleted

The server never removes the row of a character. Deleting only sets the time at which it becomes final. Until then the character can be restored with everything below.

| System | After the time has passed |
| --- | --- |
| Academy | The place is free. An assistant takes over from a guardian, or the academy closes |
| Guild storage | The lease ends when the player leaves the world, or after five minutes. A guild without members disappears, its stored items stay in the database |
| Consignment | Goods can still be bought until their time runs out. Unsold goods and gold stay in the database, but nobody can collect them |
| Titles, arena records, daily event and dungeon counts | They stay in the database and nobody uses them |
| Pets | A dismissed pickup, attack or fellow pet and its bag belong to the account while stored. Deleting the depositor leaves the stored pet intact. Withdrawal transfers ownership to the receiving character |

If somebody removes the row by hand, the listings, pets, academy places, block list entries, titles, records and daily counts go with it. A guild member cannot be removed that way.

## Reading the client

Executable `sro_client.exe`, SHA-256 `52118aaf075877851483d400b6b2905943e47b97b971d85b6cf59c3032c32d34`. Addresses are image virtual addresses.

| Address | Purpose |
| --- | --- |
| `007CC270` | Asks whether the request with this ID may be sent now |
| `006E1510` | Creates a message with this ID |
| `006E4900` | Switches the message to writing (1) or reading (0) |
| `006E62F0` | Writes a number of raw bytes |
| `0087A4E0` | Writes text: a u16 byte length, then the bytes |
| `006D85C0` | Reads a number of raw bytes. Leaves the field unchanged if too few remain |
| `007CC620` | Sends the message |
| `006E1A00` | Destroys the message |
