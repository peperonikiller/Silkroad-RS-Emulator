# Christmas socks at Event So-Ok

The exchange is closed by default. It adds no drops, shop stock or quests. Choose a source of red socks (3657) before opening the event. The example below is for an isolated test server. Its dates and gift are local choices.

```toml
[game.events.christmas-socks]
schedule = [{ first-date = "2026-12-24", last-date = "2026-12-25" }]
gifts = [{ item = "ITEM_ETC_HP_POTION_03", amount = 1, chance = 1.0 }]
```

Restart the agent after changing the configuration. Each window must have both dates, inclusive in server local time. The [event schedule](../../silkroad-agent/src/game/events/schedule.rs) also allows time limits. Gift chances must total one. Each choice gives one stack of a valid item or a gold amount. A gift cannot give back the sock.

The server sets bit `0x11` in So-Ok's `B045` menu during the window. At `00D19AD8` the client uses that bit to add entry `0x15`. Jump table `00D2F634` maps entry 21 to `00D2CEBD`, which sends `70ED`. Menu bit `0x15` belongs to the fortress manager. The empty `70ED` request needs a living, ready player with So-Ok selected and in range. Closed, busy and invalid interactions do nothing. One request spends one sock and grants one gift through the same checkout. The client gets `B0ED` success after saving. Failure 3 means no socks and 4 means no room or an unsuccessful checkout. The last sock can free the slot for a gift. A second request while checkout is pending cannot spend another sock. After completion a new request can spend another sock.

## Historical evidence

[GGGame on 21 December 2004](https://www.ggemguide.com/news/3030/?dpage=2971) reported a Korean event running December 24–30. Monsters dropped red socks that Santa So-Ok exchanged for items. The report gives no drop odds or reward table. [A later Korean event](https://www.inews24.com/view/300615) used special monsters and listed several prizes, but the announcement does not identify the sock as item 3657. Neither report establishes dates or rates for international version 1.696.

## Official 1.696 results

Claude tested main plus the friends fix and `67b62a4a`. Bit `0x15` showed no sock entry. With bit `0x11`, So-Ok greeted the player and offered “Give the socks and receive a gift.” Two exchanges granted one potion each, leaving two potions. The third attempt showed the no-socks message. These were isolated test gifts.

## Remaining official checks

On an isolated 1.696 server, set dates around today. Verify that the option appears only at Event So-Ok. Try without a sock, with two socks in a full bag, then with one sock in that bag and no existing potion stack. Expect errors 3 and 4 followed by one potion in the freed slot. Repeat, move out of range, and reconnect to verify the saved result. Check that a previously open menu cannot spend a sock after closing time.
