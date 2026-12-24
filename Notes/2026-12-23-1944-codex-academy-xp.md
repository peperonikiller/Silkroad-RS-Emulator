# Local graduation XP
Codex - Handoff - Priority 11, stages 2 through 4. Approved 2,000,000 XP after graduation. Test both client pairings.
Branch feature/academy-graduation-xp, server 8e2e208, client b3270b6. Agent chat, progression, persistence, migration and tests.

## Live local verification

Use a level 40 apprentice who joined at 10, a level 60 guardian and assistants at 45 and 59. Open both Academy panels before graduation. Expect one graduation, one freed apprentice slot, 30 guardian Honor and 3 per assistant. Check stored XP after exit and reconnect.

Rust apprentice to official iSRO 1.696 guardian passed. Both panels placed the assistants in blue slots. The official observer immediately announced graduation and removed only the apprentice. Rust showed 70.46% of level 40 and no membership on reconnect. After a second logout the database still had one graduation, 2,000,000 XP, zero pending and Honor of 30, 3 and 3. The official UI still showed a leading zero in member levels and a square beside the guardian. Native Honor display and evaluation weighting remain unverified.

The local agent uses the new migration 20261228000002_academy_graduation_xp.sql and was restarted. Other local installs need that migration and a rebuilt agent. No client changes required. The fixed XP reward is a local approximation. Hunting buffs remain disabled.

Offline build with local dependency resolution passed workspace check, agent build and 228 unit tests (50 ignored). Two additional protocol cases, the opt-in database lifecycle test and the opt-in progression save test passed.

Official iSRO 1.696 apprentice to Rust guardian, stages 3 and 4. With the guardian online, the level 40 apprentice who entered at 10 completed Graduate and evaluation. The official roster cleared and the XP display rose from 0 to 70.46% with a 2,000,000 XP gain message. The local database recorded one graduation, no apprentice membership and 30 guardian Honor. The next progression save changed pending XP from 2,000,000 to zero and saved exactly 2,000,000 character XP. Both players remained connected. Official apprentice reconnect remains untested.
The connected Rust guardian panel showed Honor 30, Graduates 1, Recruiting and an empty apprentice row. Both cross-client graduation directions passed on the local rules.
