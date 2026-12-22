# Official client 1.696 combat recovery

GuildTest's session in `logs/agent-hwan.err` on 2026-12-21 UTC showed skill 951 rejected with 1 MP available and 60 required. Target changes continued, but attack requests stopped even after MP potions. The player reported that upgrading an unrelated skill restored combat. Both a bow skill and a basic attack succeeded later in that session, before the patch.

The client handler at 0xDB6800 treats the second byte of B074 as pending action count and releases input for values below two. The previous MP rejection sent B074 with payload `02 04`. The new rejection path sends B070 with `02 04 30` for the insufficient MP message followed by B074 with `02 00` to release input. The Rust client also handles the failure. See the protocol test `rejected_cast_reports_reason_and_releases_action`.

## Live check still needed

1. Sign in through Play Local Silkroad. Select a live monster within range with arrows equipped.
2. Attempt a bow skill with too little MP. Check the failure message and immediately try a basic shot without upgrading a skill.
3. Restore MP, wait for any cooldown and retry the bow skill. Confirm damage, recovery and movement. Repeat in the Rust client.
4. In the current run, look in `logs/agent-action-fix.err` for the rejection and release followed by a new action request.

## Login investigation

The database outage caused gateway timeouts. The local shortcut now checks the database and services before launch. The earlier December 20 22:26 local crash was a null read at 0x72E1B1 during reference data loading. It predates the observed outage and remains unconfirmed on retry. Preserve any new dump and compare its timestamp with the gateway and agent logs before attributing it to a server packet.
