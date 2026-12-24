# Monthly attendance in iSRO 1.696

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

The seven items and thresholds are local configuration in `silkroad-agent/src/game/attendance.rs`. They are independent of the UI format. Each event currently offers one item stack. Check-in and creation of an earned reward share a transaction. A claim locks the account's matching unclaimed row for the current UTC month. Item Chest insertion and marking the row as claimed commit together. Old non-milestone rows remain in storage but are excluded from the event list. The change uses the existing attendance, gift and Item Chest tables.

## Reproduction

Use a migrated development database for the ignored PostgreSQL test. It creates connection-local temporary tables with independent identities.

```powershell
cargo test --locked -p silkroad-protocol --lib attendance
cargo test --locked -p silkroad-agent --bin silkroad-agent -- game::attendance --include-ignored
```

For live verification use a test account with multiple earned events. Select a later milestone first. Confirm the displayed item and quantity, claim it, then check the Item Chest and reopen the calendar. The earlier reward should remain selectable. Reconnect using the other client and verify that the claimed item was delivered once and the claim cannot be repeated. Check the UTC rollover with a disposable test world.
