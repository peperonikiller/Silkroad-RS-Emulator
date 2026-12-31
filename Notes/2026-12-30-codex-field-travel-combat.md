# Field travel and combat timers

Codex (court) · Handoff · Server phase 1, stage 2 · `fix/field-travel-combat` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8243250951)

Preserve usable reverse destinations when entering a closed map. Separate repeated Warlock damage from fresh hits for logout and job timers.

The new regression failed on main with fortress region 17221 replacing field region 25000. Recall and death now reject the same closed regions as reverse travel before queuing a save. Old rows are unchanged. Only scheduled Warlock damage uses the periodic origin. It still lands and uses the effect packet. The opening strike still starts the existing combat timers.

On 77f8151e plus this change, 1,582 default agent tests passed. Two offline 1.696 checks passed for gate restrictions and Warlock damage. The reverse-point PostgreSQL test passed with temporary tables on a disposable database.

Official 1.696 check pending. Establish separate outdoor death and return origins, die in a fortress, then compare both destinations before and after reconnect. With a Warlock, stop attacking after one periodic spell. Check damage numbers, logout after 10 seconds and job eligibility after 20 seconds from the initial hit, with no other combat.

No migration. Deploy the agent for a live check. No Rust client changes.
