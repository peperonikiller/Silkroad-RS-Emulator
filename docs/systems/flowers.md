# Flowers

A flower scroll plants a flower at the feet of the player for ten minutes. The flower can be attacked and destroyed. The effects are in `silkroad-agent/src/game/flowers.rs`.

| Scroll | Data | Effect |
| --- | --- | --- |
| 1 Evil Scented Flower | `puls 2000`, `tant 1000` | Monsters turn to the planter |
| 2 Illusion Flower | `puls 2000`, `sl 600000 100 10` | Monsters become slow |
| 3 Life Flower | `puls 5000`, `heal 3 3` | The party gets 3% HP and 3% MP every five seconds |
| 4 Energy Flower | `dru 15 15` | The party deals 15% more damage |
| 5 Whirling Snow Flower | `odar` 15% for both kinds | The party takes 15% less damage |

All five have a circle of 20 metres around the flower for at most eight targets (`efr`, origin 3). The numbers, the circle and who profits are in the game data and in the text of the item.

## Rules

| Rule | How sure |
| --- | --- |
| The party of the planter, or the planter alone | Text: "party members who are within 20m range" |
| The effect of flowers 3 to 5 ends when a member leaves the circle or the flower is gone | Text. The exact moment is a local choice |
| Two flowers of one kind do not add up | Local choice |
| A member who cancels the icon gets the effect again only after leaving the circle | Local choice |
| A monster stays slow for up to four seconds after it leaves the circle. The data says ten minutes, the text says "within the range" | Local choice |
| The Evil Scented Flower works only while the planter is in the circle. Monsters turn to the planter and not to the flower | Inferred: the text gives the "aggro buff" to the player |
| Refused in towns, the Temple of Destruction (`TEMPLE_*`) and the Secret Tomb (`SECRET_TOMB_*`) with `187A`, "The item cannot be used at the moment." The scroll is kept | The places are in the text, the code is a local choice |
| Refused inside a fortress while its war goes on, with `18EE`, "Unable to summon during fortress war." (`00CDF51E`). The scroll is kept. The flags of the war are not affected | The rule is in the text of the scroll. The code is the only one of the item table that fits |
| The effect returns after a new sign-in while the flower stands | Follows from the flower keeping the character, not the session |

## Unknown

- Whether towns, the temple and the tomb have an error code of their own.
- Whether the original also refuses the scroll in a fortress without a war. The text names only the war.
- `mc` and `tmc` on these skills. The server ignores them.
