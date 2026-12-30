# Official client 1.696 combat recovery

GuildTest's session in `logs/agent-hwan.err` on 2026-12-21 UTC showed skill 951 rejected with 1 MP available and 60 required. Target changes continued, but attack requests stopped even after MP potions. The player reported that upgrading an unrelated skill restored combat. Both a bow skill and a basic attack succeeded later in that session, before the patch.

The client handler at 0xDB6800 treats the second byte of B074 as pending action count and releases input for values below two. The previous MP rejection sent B074 with payload `02 04`. The new rejection path sends B070 with `02 04 30` for the insufficient MP message followed by B074 with `02 00` to release input. The Rust client also handles the failure. See the protocol test `rejected_cast_reports_reason_and_releases_action`.

B074 does not end the wait animation of a skill. Only B071 does, see "When a curse lands" in [skill-parity.md](skill-parity.md).

## Live check still needed

1. Sign in through Play Local Silkroad. Select a live monster within range with arrows equipped.
2. Attempt a bow skill with too little MP. Check the failure message and immediately try a basic shot without upgrading a skill.
3. Restore MP, wait for any cooldown and retry the bow skill. Confirm damage, recovery and movement. Repeat in the Rust client.
4. In the current run, look in `logs/agent-action-fix.err` for the rejection and release followed by a new action request.

## Login investigation

The database outage caused gateway timeouts. The local shortcut now checks the database and services before launch. The earlier December 20 22:26 local crash was a null read at 0x72E1B1 during reference data loading. It predates the observed outage and remains unconfirmed on retry. Preserve any new dump and compare its timestamp with the gateway and agent logs before attributing it to a server packet.

## Reuse time of an attack with a wind-up

The client starts the reuse time of its own skill when B070 arrives (00DCF190, 0086BA80, 01030EF0), which is before the wind-up. The server counts from the same moment. It used to count from the release. For the normal attacks of the cleric rod, both staffs and the crossbow the reuse time is exactly wind-up plus recovery (for the rod 801 + 865 = 1666 ms), so the second blow was always refused with a cooldown error. Since December 30, 2026 these attacks bring their hit with B070, see [skill-parity.md](skill-parity.md). The normal attacks of all other weapons have no wind-up.

To verify, attack a strong monster once with each of these weapons and wait. The blows must go on until it is dead. Every blow shows its number, and the health bar falls with it.

## Ghost Walk Phantom and Shadow

All 12 Phantom ranks (Gyeonggong B, group 261) and eight Shadow ranks (D, group 768) use an area target in 7074. Both families have a 500 ms tele parameter. The second operand limits the distance in decimetres. Phantom spans 10 to 21 metres and Shadow spans 21.5 to 25 metres. The wait animation uses ANI_SKILL_7 and the movement trails are lightning_bobeop_move_a and lightning_bobeop_move_b respectively. No separate damage release is required.

The official 1.696 B070 handler at 00DCF190 starts a skill. The result reader at 00A211A0 accepts flag 08, a region and three signed 32-bit coordinates. It installs the movement callback through 00A270C0. That callback (00A297E0) advances the actor over multiple frames. The B023 handler at 00DCFF90 instead applies an absolute transform (00D8B4F0 and 00D8A210). B074 at 00DB6800 clears pending input independently.

The agent commits the validated endpoint and facing at cast time. B070 alone drives the visual travel for both the owner and nearby players. Sending a B023 correction for the same position skips the travel. Ending a previous walk must also avoid the usual B021 stop that places observers at the endpoint. A later genuine correction still takes priority.

Use the height reached by the navigation trace for Ghost Walk and Warrior Charge. A second lookup at the original height can pick the ground underneath a staircase. In Hotan, try dashing from the east road onto the stairs near X 268, Y 53, then run west through X 252, Y 50 to the plaza without snapping back.

To verify, cast both books while stationary and while running. Compare the trail and motion on the caster and another nearby client. Check a sector crossing, an obstacle and a repeated input during cooldown. No MP should be charged for rejected requests.
