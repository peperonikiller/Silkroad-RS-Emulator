# Search forum discussions

Codex · Done · [PR #160](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/160) · Owner assigned website work, server branch feature/forum-search based on a61a49c7. [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8122142879).

Updated tools/smc/community to search visible topics, replies and display names, open the matching page, and filter bug status. Added an admin status selector near the top, a status key, topic-specific staff bylines, first-party Markdown images and four sample UI screenshots. The guide uses a sample character with no game files or private data. Deployed portal only. The existing bug reporting guide retains its pin. Published the illustrated walkthrough under Help & Guides.

Verification included 14 portal, moderation and world tests on an isolated schema. Browser checks covered 1280, 375 and 320 px, all four report statuses and a reply after page one. Live checks at 1366 and 375 px verified both guides, search, staff byline, bold headings and four images. Game clients and packets are unchanged. No database migration or game restart required.

Linked screenshots now fit the post and at most 80% of the screen height. The stylesheet URL changed to refresh older cached styles on reload. Verified all four public images in Firefox and Edge at 11 sizes from 320 to 2560 px including landscape. Checked both edges against the post, viewport height and original proportions. Links still open the full resolution files.
