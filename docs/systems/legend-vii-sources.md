# Legend VII job trading on RustyRoad

## Evidence and limits

These sources describe different editions. They agree more closely on the flow of a trip than on the numbers.

- The [2011 developer interview](https://www.tentonhammer.com/articles/silkroad-online-developer-interview-for-legend-7-update) and [Babel player guide](https://princessjane25.wordpress.com/2011/04/12/silkroad-online-legend-vii-rise-of-the-thief-hunter-some-simple-tutorial-guide/) describe the change to Hunter and Thief careers, personal job skills and NPC traders.
- [Silkroad Latinos](https://silkroadlatinos.blogspot.com/2011/03/guia-hunterthief-legend-7.html) describes roughly 1,000 boxes and a ten-minute warning. A [German GM guide repost](https://www.spieleforum.de/t/gm-strategie-zum-neuen-silkroad-legend-vii-job-system.876497/) also cites 1,000. The [June 2011 walkthrough](https://sro4all.wordpress.com/2011/06/06/guide-new-job-system-guide-legend-7-consignment-trading-how-does-it-work-2/) describes repeat investments, a five to ten minute wait and player raids. The [Japanese community wiki](https://w.atwiki.jp/onlinesilkroad/pages/239.html) provides a regional cross-check.
- [4Gamer’s April 2011 hands-on report](https://www.4gamer.net/games/019/G001953/20110422008/) describes the announcement, changing shield and sword indicators, boxes lost as damage accumulates and recovery by either side. It describes Hotan as the endpoint even for a personal Thief delivery. RustyRoad deliberately uses Thief Village for that one delivery.
- The descriptions of the [job and crafting tutorial](https://www.youtube.com/watch?v=Jhtj9EbbgRs) and [consignment tutorial](https://www.youtube.com/watch?v=QAuK-AuWsOw) provide context for rank 2, proportional rewards and Tickets. Only the descriptions and metadata were accessible during this review. The walkthroughs disagree on Ticket counts.
- [SRO Codex trade runs](https://srocodex.com/guide/tutorials/trade-run) and [job mechanics](https://srocodex.com/mechanics/jobs) were checked. Classic three-job runs and private-server configuration examples cannot establish precise post-update ambush rates.

## RustyRoad decisions

Use the [server settings and test cases](jobs.md#adjustable-estimates) to tune the experience. The current defaults are estimates wherever the sources give no reproducible formula.

| Question | Server decision |
| --- | --- |
| How large is one deposit? | One box through one learned pouch. The installed client defines 8, 12, 20 and 24 slots of five boxes. Contributions accumulate across pouch loads until departure. |
| What triggers a departure? | 1,000 pooled boxes per faction, then ten minutes. Four road origins lead to Hotan. A late deposit does not reroll the town or reset the timer. |
| How does a raid work? | Three real animals with independent health. Server notices announce alternating 60-second protection and 120-second exposure. No new shield or sword artwork. Cargo falls at HP thresholds and settlement uses surviving whole boxes. |
| Where do NPC attacks happen? | Personal Bugle trades and Danger Mode Pipe deliveries only. No reliable official formula was found for frequency, party scaling, rushes or attacker composition. The server chooses level-matched variants and alternates initial targets. It does not guarantee a particular weapon mix. |
| How does a Thief enter the Den? | The native route runs from Soldier Kartino to the Den. The server also accepts the same destination at Yumi. The scroll requires the Thief outfit. A sealed pouch can go through on foot. A summoned transport cannot. This permits a short trip from a gate town. |
| What still needs an official client walkthrough? | Check that Yumi offers the destination, the Den buyer exposes settlement, and the cart halts and rider continues smoothly. Check shield transitions with two opposing players and collect a damaged shipment. |

The original 1.696 menu data contains no native Yumi link or Den scroll shop listing. Confirm the menu before deciding whether a client data update is needed. Do not redirect a normal return scroll or change a saved home point.
