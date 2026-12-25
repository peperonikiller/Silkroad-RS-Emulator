# Attendance in iSRO 1.696

## Observed client contract

The local 1.696 executable builds its milestone rows from the attendance entries in character spawn (`0x3013`). The event identifier and required day count are separate fields. The UI at `00EA1540` builds the rows and `00EA7330` passes the selected identifier into the gift request and choice dialog.

| Subcommand | Request 0x74DD | Reply 0xB4DD |
| --- | --- | --- |
| 1 | Calendar | First year, first month and monthly bit masks. The first day uses bit zero. |
| 2 | Check in | Result byte. The local agent sends 1 for success and 2 for a repeated day. |
| 3 | Rewards | Count and list of enabled event IDs. The client updates the buttons at `00EA3300`. |
| 4 | Gift list for one event ID | Count followed by item code and quantity per choice. The dialog handles up to five choices. |
| 5 | Event ID and one-based choice | Result byte. Success closes the choice dialog. |

The reply handler is at `00E05640`. Choice construction at `00EA5B10` increments before assigning the option number. The claim handler at `00EA4FC0` submits the event ID and selected option. These observations come from static inspection. A live 1.696 claim and reconnect remain to be confirmed.

## Server policy

All accounts share 14-day periods starting every other Monday at 00:00 UTC, anchored to 1970-01-05. The date ranges cross month and year boundaries. The calendar keeps monthly date masks. The server counts distinct check-ins within the current period. Day 14 requires all 14 days. Reconnect after rollover to refresh the five event rows. Each period gets new event IDs so an old dialog cannot spend a new reward.

At startup the agent joins the active rows in `refpricepolicyofitem` (positive Silk price, payment type 2), `refscrapofpackageitem` (contents and quantity) and `refpackageitem` (name and icon) in Media.pk2. It checks the item definition, stack size and icon. Each prize contains the full single-item package, with a minimum quantity of one. A duplicate item uses its cheapest eligible package. Mixed bundles, unknown prices and disabled items are excluded. No Silk is spent.

| Check-ins | Package value in Silk |
| --- | --- |
| 1 | 1–11 |
| 3 | 12–19 |
| 5 | 20–39 |
| 7 | 40–69 |
| 14 | 70 or more |

The pool uses `ITEM_MALL_` recovery supplies, ammunition, town and reverse returns, repair hammers and Devil’s Spirit extensions. Other types need their grant and use behavior verified first. Each tier rotates in item-code order, one position per period. Keep the same Media.pk2 throughout a period. A missing price tier disables check-ins and logs an error at startup.

Check-in and creation of an earned reward share a transaction. A claim locks the matching unclaimed row. Item Chest insertion and marking the row as claimed commit together. When upgrading, apply `20261230000001_attendance_rotation.sql` with the old agent stopped. This transfers eligible unclaimed monthly gifts to the Item Chest once, excluding expired rewards. Existing check-in dates within the period count toward subsequent milestones. Earlier days are not re-awarded.

## Reproduction

Set `SILKROAD_MEDIA_PK2` to a local 1.696 Media.pk2 and `DATABASE_URL` to a migrated development database. The ignored PostgreSQL test creates connection-local temporary tables with independent identities. Run `tools/recovery/Test-Recovery1696.ps1 -Party -Attendance` for the separate protocol check, including reconnect and duplicate redemption.

```powershell
cargo test --locked -p silkroad-protocol --lib attendance
cargo test --locked -p silkroad-agent --bin silkroad-agent -- game::attendance --include-ignored
```

For live verification use a test account with multiple earned events. Select a later milestone first. Confirm the displayed item and quantity, claim it, then check the Item Chest and reopen the calendar. The earlier reward should remain selectable. Reconnect using the other client and verify that the claimed item was delivered once and the claim cannot be repeated. Check the UTC rollover with a disposable test world.
