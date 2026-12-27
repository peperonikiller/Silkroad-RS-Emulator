# Trade transport logout

Codex (Marsh) | Handoff | Priority 10, stages 1-3
[PR #153](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/153) | [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8115452090)

Completed logout, disconnect and manual release drop ordinary trade cargo after pending writes settle. Dismounting preserves cargo. The 20-second post-hit release restriction and sealed Trader Sack rules remain. Wearing a Hunter or Thief outfit starts a 60-second logout even without a transport.

Only the original purchasing Hunter or a Thief with an eligible nearby transport may collect dropped cargo. The saved stack key records the buyer through theft and repeated loss. Legacy stacks without a recorded buyer use the carrier at first loss. No schema or protocol change. Ground drops are transient and a crash between commit and publication can lose them.

Loaded Thieves and their transports stop outside ordinary town safe zones. Rejected clicks return a valid road position to the rider and observers. Thief Village remains accessible.

The workspace check, 1,348 default tests and four additional local tests passed with 1.706 media and the shared PostgreSQL database. Two actual clients confirmed the outfit countdown and transfer of 40 White Silk to the Thief with the original buyer ID preserved. The first mounted test showed client drift at Jangan. The follow-up correction passed automated checks and is running locally.

Pending live checks include the corrected boundary on foot and mounted, visible drops after animal death, unrelated Hunter rejection and an empty transport after reconnect. Exact 1.696 compatibility remains unverified. Server only.

Reproduce at the south gate of Jangan with a loaded buyer and an empty Thief transport. Release the buyer transport, recover the goods as the Thief and click across the town boundary. Compare both screens and check the bag again after reconnect. Restart the agent to deploy. No migration.
