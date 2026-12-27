# Attendance in iSRO 1.696

## Reading the date

The header shows the selected year, numeric month and abbreviated month. For example, `2026 12 DEC` stays visible throughout December. Check the numbered cells for individual days and the green stamps for completed check-ins.

In Global 1.696, `00DD870E` unpacks the first word of character spawn (`0x3013`). Bits 6–9 hold the month and bits 10–14 hold the day, both starting at one. The client advances that clock with elapsed time at `007CCE40`. The attendance window reads its year and month at `00E376B4` and passes the month to `00E379A0`. It compares the grid day separately at `00E3641F`. The check-in masks below record attendance and do not set the clock.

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

One UTC calendar month per account. Check-ins need not be consecutive. February always has enough days for every milestone. A player can miss up to three days in a 31-day month. Reconnect after the first of the month to refresh the seven event rows. Event IDs change each month so an old dialog cannot redeem a new gift.

| Distinct check-ins | Item Chest reward |
| --- | --- |
| 1 | Five 100% movement speed boosts |
| 3 | Five Reverse Return Scrolls |
| 5 | Ten 100% movement speed boosts |
| 7 | One pick pet summon scroll |
| 14 | One Clock of Reincarnation for a pick pet (28 days) |
| 21 | One attack pet summon scroll |
| 28 | One avatar back attachment, choice of male or female variant |

The server selects the same monthly pets and attachment style for everyone. The catalog uses a curated list of item codes, checks item type, stack limits, the name key and icon against Media.pk2, and pairs matching attachment variants. Missing variants skip that style. The entire calendar stays disabled if a tier is empty. This is a local reward schedule. No Silk is charged. The clock targets a pick pet, not an attack pet or Fellow.

Each new check-in and earned reward share a transaction. The primary item identifies a choice group. Claiming locks that row, validates the selection and records the selected item and Item Chest delivery together. Redeem in any order before the end of the month. Existing check-in dates count toward later milestones. Earlier days are not awarded twice.

## Reproduction

Set `SILKROAD_MEDIA_PK2` to a local 1.696 Media.pk2 and `DATABASE_URL` to a migrated development database. The ignored PostgreSQL test creates connection-local temporary tables with independent identities. Run `tools/recovery/Test-Recovery1696.ps1 -Party -Attendance` for the separate protocol check, including reconnect and duplicate redemption.

```powershell
cargo test --locked -p silkroad-protocol --lib attendance
cargo test --locked -p silkroad-agent --bin silkroad-agent -- game::attendance --include-ignored
```

For live verification use a test account with multiple earned events. Select a later milestone first. Confirm the displayed item and quantity, claim it, then check the Item Chest and reopen the calendar. The earlier reward should remain selectable. Reconnect using the other client and verify that the claimed item was delivered once and the claim cannot be repeated. Check the UTC rollover with a disposable test world.
