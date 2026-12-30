# Silkroad SMC

## Local Windows server

[Swarm multiplayer testing](SWARM.md) covers installation, starting and stopping test players, event registration, live consequences and limits.

Use Node.js 20 or newer. Run these commands from the server repository. The local mode works without a managed profile or a public deployment receipt.

* Add `& ".\tools\smc\Local-SMC.ps1"` to the host's startup script after starting the services. Repeating it checks and reuses the existing local dashboard. Add `-Stop` on shutdown to stop only that dashboard.
* Open [localhost:17888](http://localhost:17888/) directly to view service health, player counts, regions and rates, edit the eight game settings or send notices. The optional `-Open` switch and the play host shortcut open this same address. Refresh older tabs once after upgrading.
* Run `node .\tools\smc\configure-login.mjs` on the server PC under the same Windows account that runs the dashboard. Enter and confirm a password of 12 to 256 characters at the hidden prompts. The default username is `Administrator`. You can supply a different username as the command's only argument. Running this command again resets the login and invalidates existing sessions.
* Sign in on each new tab or refresh. The page keeps the session in memory for up to eight hours. Use **Sign out** when done. After five failed attempts, wait one minute before retrying. Only the static page, its assets and the startup health check remain readable before authentication.
* The console stores a salted scrypt verifier in `%LOCALAPPDATA%\SilkyRoad\SMC\portal-login.json` and stays locked if it is missing or unreadable. Keep the profile and agent keys private. Anyone with write access to that Windows profile can reset the login. Keep port 17888 on loopback and outside any proxy.
* On first setup, apply migrations through `20261227000001_local_console.sql` and start the dashboard to create the settings file and private `agent.key`. Start the updated agent with `SKRILLAX_SMC_SETTINGS` pointing to `%LOCALAPPDATA%\SilkyRoad\SMC\smc-settings.json`. The agent mounts the additional endpoints only with this setting and a loopback RPC listener. The dashboard reads the key from the same directory. Keep it private.

### Restart after saving

Save settings, then choose **Restart game agent** under Services. The console checks the settings revision, service status, agent executable and listening process. The agent closes admission under the login lock only when all remaining sessions are detached hunters and there are no reservations or edits. Players and offline stalls still block this action. Hunters exit through the ordinary character save process. The console waits for graceful exit and confirms that the replacement owns both game and status ports. It leaves PostgreSQL, the gateway, shard and game server running. If any check fails, inspect the service status and local SMC logs before retrying.

This restart path is for the local Windows layout with `target\debug\silkroad-agent.exe`, TCP 15780 and RPC 127.0.0.1 port 15337. The service inherits the dashboard environment, loads the saved overlay and logs to the SMC directory. Managed profiles have their own controls.

### Scheduled restarts

Open **Scheduled restarts**, choose the server time and weekdays, select **Automatic restarts** and save. Check the next run before leaving the page. To cancel future runs, clear the checkbox and save. A restart already underway will finish. The schedule starts off and runs in the local dashboard service, even with the browser closed.

* Times follow the server PC clock. The console skips times less than a minute away when setting a new schedule. A spring daylight saving gap skips that occurrence. A repeated hour runs once.
* The shard sends notices 15, 5 and 1 minute before the scheduled time when those milestones are reached. The final notice must be accepted for both nodes. Missed or unconfirmed final notices and starts more than 15 seconds late skip that run. Shard acceptance does not guarantee that every player saw the warning.
* At the scheduled time the server begins graceful shutdown, including its own player countdown (normally 30 and 10 seconds), logout and save handling. This applies with players online. The world starts first, followed by the agent with saved settings. The console checks the replacement processes, ports, cluster registration and agent health. It never force-kills either process. The gateway, shard and database stay online.
* This is for the local Windows layout with one loopback agent and one game server registered with the shard. The agent may advertise its configured external IPv4 address on port 15780. Process ownership and health checks still use loopback. The server root defaults to the repository. If hosting the console separately, pass the server folder with `-ServerRoot` to `Local-SMC.ps1` at startup. Keep just one console for the server.
* Look under `%LOCALAPPDATA%\SilkyRoad\SMC` for the saved schedule (restart-17888.json on the default port), audit history and replacement service logs. If a restart is unconfirmed, check the services and logs. The scheduler never retries a shutdown for that occurrence.

### Player management

Find a character by name or character ID. Sign out of the whole account, including character selection, and search again. Edits exclude pending logins and other edits and reject stale data. Skill points are the new total. A level change clears current level XP and adjusts Strength, Intelligence and free stat points by 1, 1 and 3 per level. Reductions need enough unspent points and cannot leave over-level gear or masteries.

Search the item catalogue by display name, internal code or ID. The first search after agent startup rebuilds the per-server PostgreSQL lookup from active inventory items in the local Media archive. Icons are decoded on demand. Review the ID, recipient and quantity before confirming. Grants use empty backpack slots and split stacks to the game's limit. A full bag rejects the entire change. Trade goods are not in the catalogue because they belong into a transport. A granted pet scroll is new and holds no stored pet. The database records one receipt per confirmed request in `smc_player_actions` in the same transaction. Players see changes at their next login.

**Specialty Goods Boxes** shows the saved pouch count and capacity from the character's job level and learned sack skill. Choose an amount or **Fill pouch** and confirm. The account must be offline. Active Target Trades, full or unavailable pouches and stale reviews block delivery. Grants go directly to the trader pouch on next login and appear in History as item 35024.

### Server notices

In **Server notices**, type a single line, select **Review notice**, check the preview and choose **Send to everyone**. The console allows 240 UTF-8 bytes and enforces a three-second interval. The message goes to players online at that moment. Shard acceptance does not confirm that a particular player saw it.

The console uses the existing local shard on `127.0.0.1:15900`. It reads the quoted top-level `admin_listen_addr` and `admin_token` fields in `configs/cluster/shard.toml` on the server. Keep this file private and the shard admin port on loopback. The browser never receives the shard credential.

The local audit in `%LOCALAPPDATA%\SilkyRoad\SMC\smc-audit.jsonl` records request IDs and counts. Look for `3026 server notice broadcast` in the agent log for the player count. Check the log before retrying a timed-out send.

Run `node --test tools/smc/*.test.mjs` for isolated dashboard checks. See [the iSRO notice packet](../../docs/server-notices.md) for wire format and live verification.

لوحة إدارة محلية لـ iSRO v1.696 على Windows. تحتاج Node.js 20 أو أحدث.

## مراقبة السيرفر الحالي

من جذر `SR_Project_Skrillax` شغّل:

```powershell
pwsh -File tools/smc/Start-SMC.ps1
```

تفتح اللوحة في المتصفح. عند التشغيل بخيار `-NoBrowser` افتح الرابط المطبوع في الطرفية. الرابط يمنح التحكم في اللوحة الحالية ويظل صالحًا حتى إغلاقها. اللوحة تستمع على `127.0.0.1`. استخدم `-Port` إذا كان منفذ 17888 مستخدمًا.

اللوحة تقرأ عناوين النشر الحالي من `target/public-client-test/runtime-state.json` وتراقب منافذ وعمليات Gateway وAgent وPostgreSQL وتقرأ `/status` من Agent. نسخة Agent القديمة تعرض مستوى إشغال تقريبي. النسخة الجديدة تعرض عدد الجلسات والحجوزات والإعدادات الفعلية عند ربط RPC بالـ loopback.

## تشغيل نسخة تحت إدارة اللوحة

1. ابنِ نسختي Gateway وAgent من هذا الـ checkout باستخدام `cargo build --locked -p silkroad-agent -p silkroad-gateway`.
2. جهّز مجلد تشغيل خاص بالنسخة الجديدة يحتوي على `configs/agent_server.toml` و`configs/gateway_server.toml`. اربطهما بقاعدة PostgreSQL مهيّأة بمهاجرات المشروع وبمسارات الـ PK2 وجداول Loot وStarter Gear. في أول تجربة استخدم قاعدة مستقلة ومنافذ loopback منفصلة.
3. اكتب ملف تعريف JSON. `directory` نسبي إلى مكان ملف التعريف أو مسار مطلق. المنافذ يجب أن تطابق إعدادات السيرفر. اضبط `rpc-listen-address = "127.0.0.1"` و`rpc-address = "127.0.0.1"` للـ Agent.

```json
{
  "name": "Staging",
  "directory": "C:/SRO/staging",
  "listenHost": "127.0.0.1",
  "gatewayPort": 25779,
  "agentPort": 25780,
  "rpcPort": 25337,
  "postgresPort": 25432
}
```

4. شغّل `pwsh -File tools/smc/Start-SMC.ps1 -Profile C:/SRO/staging-profile.json`. اختر البيئة المُدارة واضغط **تشغيل السيرفر**. يمكن تحديد ملفات التنفيذ البديلة من `executables.agent` و`executables.gateway` في الملف. يلزم أن تتضمن الملفات دعم SMC من هذا الـ checkout.

تشغيل المجموعة يبدأ Agent ثم Gateway. الإيقاف يغلق Gateway أولًا ويوقف الحجوزات الجديدة في Agent، ثم ينتظر خروج الجلسات وتنفيذ مهام الحفظ قبل إنهاء العملية. اترك نافذة اللوحة مفتوحة أثناء التشغيل. الضغط على إغلاق أو Ctrl+C يغلق قناة التحكم ويطلب من العمليات المُدارة الإيقاف. شغّل PostgreSQL بالطريقة المعتادة. عرض حالته من اللوحة مبني على منفذ الاستماع المحلي.

## المعدلات وإغلاق المناطق

- **EXP Rate / SP Rate** يضربان مكافأة خبرة قتل الوحوش حسب حساب السيرفر الحالي. **Loot Rate** يضرب فرص الاختيار من جداول Loot. يمكن أن يرفض Agent قيمة Loot إذا تجاوزت سعة نتائج أي جدول عند تحميله.
- **Max Level** يوقف ترقية اللاعب عند السقف. SP من الوحوش يظل متاحًا. الشخصيات ذات المستوى الأعلى تحتفظ بمستواها. قدرة الوصول للسقف تعتمد على بيانات مستويات العميل.
- كل مجموعة مناطق لها اسم وRegion IDs موثقة من بيانات v1.696. يقبل الحقل القيم العشرية أو السداسية المسبوقة بـ `0x`. كل Region في مجموعة مغلقة يبقى مغلقًا حتى لو ظهر في مجموعة مفتوحة أخرى. وجود مجموعات يجعل اللوحة مصدر قائمة المناطق المغلقة. حذف جميع المجموعات يعيد استخدام القائمة الأساسية من TOML. ينطبق الإغلاق على ملفات NVM المخصصة للمناطق وعلى NPCs ونقاط السباون ومسارات الدخول والحركة والانتقال المطبقة في السيرفر. ملفات الأجسام المشتركة تُحمّل عند التشغيل. انقل الشخصيات من المناطق قبل إغلاقها، وأعد فتح المنطقة لو كانت الشخصية محفوظة بداخلها.
- **Scheduled Uniques** يتحكم في مؤقتات الوحوش الفريدة. لوحة الأنظمة تعرض حالة Fortress وEvents والإدارة التفصيلية للأنظمة التي تحتاج دعمًا إضافيًا من السيرفر.
- التعديلات تُحفظ في `smc-settings.json` داخل مجلد التشغيل وتطبّق في تشغيل Agent التالي. حذف قيمة من الحقل يعيد استخدام الإعداد الأساسي. عمليات الحفظ والتشغيل تتسجل في `smc-audit.jsonl`.

نشر النسخة المُدارة مكان السيرفر الموجود يتطلب تبديل تشغيل مقصود باستخدام ملفات التنفيذ المبنية وملف التعريف الموافق. اللوحة لا تتولى إدارة عمليات Gateway وAgent المشغلة قبلها.

## Parity tracker

Sign in as an administrator and open **Parity tracker** at `/admin#parity`. Select a status count for Level 140 checks, or filter all scopes by phase, status, file, contributor or PR. Open a row for source and reference links. Record an owner, the next action and the PR number. Use the [roadmap](../../ROADMAP.md) definitions before marking a comparison verified.

The local console stores reviews in `%LOCALAPPDATA%\SilkyRoad\SMC\parity-reviews.json` under its Windows service account. Include it in private backups. Only one console should write this file. If someone else saves first, copy your draft, reload the list and reconcile the changes. Reviews stay on the host. Use sanitized summaries and keep credentials, player data and recordings out of reviews.

To refresh the [inventory](../../docs/parity-audit.md), update the source commit and checks in `tools/smc/parity-catalog.mjs`. Preserve IDs for the same checks and use new IDs for different behaviors. Run `node tools/parity-audit.mjs` from the repository root, inspect the changes, then run `node tools/parity-audit.mjs --check`. Saved edits override the catalog for the same ID. Reassess any prior verdict affected by a code change.
