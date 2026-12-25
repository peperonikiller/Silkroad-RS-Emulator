# Inventory checks during exchange

Codex · In progress · Priority 2 trading. Reproduce a disconnect after both iSRO 1.696 clients approved a stack transfer.

**Branch** `fix/exchange-consumable-durability`

**Matching client work** None expected.

**Files and packets** Agent exchange settlement and database regression tests. Keep existing trade acknowledgements.

## Changes

Investigating a stored inventory mismatch during final approval.

## Verification

The official clients both disconnected. The full stack stayed with the sender.

## Next

Reproduce the trade with a disposable database and test stale inventory handling and reconnects.
