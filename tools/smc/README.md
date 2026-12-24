# Silkroad SMC

## Local Windows server

Use Node.js 20 or newer. Run these commands from the server repository. The local mode works without a managed profile or a public deployment receipt.

* Add `& ".\tools\smc\Local-SMC.ps1"` to the host's startup script after starting the services. Repeating it checks and reuses the existing local dashboard. Add `-Stop` on shutdown to stop only that dashboard.
* Open [localhost:17888](http://localhost:17888/) directly to view service health, player counts, regions and rates, edit the eight game settings or send notices. The optional `-Open` switch and the play host shortcut open this same address. Refresh older tabs once after upgrading.
* Use this mode on a trusted server PC. Anyone using the computer can administer the local console, including software running locally. The page requests access automatically from the same origin and holds its temporary key in memory. Keep port 17888 on loopback and outside any proxy. The console does not offer SQL access.
* On first setup, apply migrations through `20261227000001_local_console.sql` and start the dashboard to create the settings file and private `agent.key`. Start the updated agent with `SKRILLAX_SMC_SETTINGS` pointing to `%LOCALAPPDATA%\SilkyRoad\SMC\smc-settings.json`. The agent mounts the additional endpoints only with this setting and a loopback RPC listener. The dashboard reads the key from the same directory. Keep it private.

### Restart after saving

Save settings, then choose **Restart game agent** under Services. The console checks the settings revision, service status, agent executable and listening process. The agent closes admission under the login lock only when there are no sessions, reservations or edits. The console waits for graceful exit and confirms that the replacement owns both game and status ports. It leaves PostgreSQL, the gateway, shard and game server running. If any check fails, inspect the service status and local SMC logs before retrying.

This restart path is for the local Windows layout with `target\debug\silkroad-agent.exe`, TCP 15780 and RPC 127.0.0.1 port 15337. The service inherits the dashboard environment, loads the saved overlay and logs to the SMC directory. Managed profiles have their own controls.

### Player management

Find a character by name or character ID. Sign out of the whole account, including character selection, and search again. Edits exclude pending logins and other edits and reject stale data. Skill points are the new total. A level change clears current level XP and adjusts Strength, Intelligence and free stat points by 1, 1 and 3 per level. Reductions need enough unspent points and cannot leave over-level gear or masteries.

Search the item catalogue by display name, internal code or ID. The first search after agent startup rebuilds the per-server PostgreSQL lookup from active inventory items in the local Media archive. Icons are decoded on demand. Review the ID, recipient and quantity before confirming. Grants use empty backpack slots and split stacks to the game's limit. A full bag rejects the entire change. Trade goods are not in the catalogue because they belong into a transport. A granted pet scroll is new and holds no stored pet. The database records one receipt per confirmed request in `smc_player_actions` in the same transaction. Players see changes at their next login.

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
