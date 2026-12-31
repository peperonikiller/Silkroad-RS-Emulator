# Weather

The server tells each player whether it is clear, raining or snowing (`silkroad-agent/src/game/weather.rs`). Switch: `weather = false` under `[game.systems]`.

## Message

`3809`, server to client: one byte for the kind (1 clear, 2 rain, 3 snow) and one byte for the strength. Read from the handler `00DDC5F0`. Any other kind becomes 1. Clear also sets the strength to 0 (`00684E3E`).

## Rules, all local choices

The client data holds no table for the weather.

- The weather of an area can change every 20 minutes. One period in four is wet.
- Everybody in an area sees the same. It follows from the clock, so a restart does not change it.
- Rain: China, Europe, Asia Minor, Central Asia and the green parts of West China, with their fortresses. Snow: Karakoram, Pamir and Mount Roc. Never: deserts, caves, dungeons, arenas and Egypt.
- The message goes out when the weather changes, when the player enters another climate and after every loading screen.

## Unknown

The upper end of the strength. The server stays between 30 and 80.

During Freezing Winter, normal outdoor China, West China, Oasis, Roc and European climates receive snow at local strength 60. Dry regions resume their regular climate after winter. Dungeons, private copies, arenas and fortress areas keep their ordinary rules. The weather switch still takes precedence.
