// Stable keys identify saved reviews. A path points to the surface to inspect,
// including the closest implemented service for a missing action.
export const milestone = "Level 140";
export const phases = [
    "Core gameplay and stability", "Economy and items", "World and quests",
    "Multiplayer and competition", "Events and services", "Full progression"
];
export const statuses = ["Missing", "Partial", "Implemented", "Tested", "Verified", "Custom"];
export const baseline = "19f933ff4142e3dab7583a804b0d16a640e4fa42";
export const rows = [];
function phase(number, checks) {
    for (const [id, name, status, source, guide, next, info = {}] of checks) {
        const path = source.includes(".") ? source : "silkroad-agent/src/game/" + source + ".rs";
        const ref = guide.includes(".") ? guide : "docs/" + (guide.startsWith("/") ? guide.slice(1) : "systems/" + guide) + ".md";
        rows.push({id, phase:number, name, status, path, ref, next,
            scope:status === "Custom" ? "Custom" : milestone, ...info});
    }
}
const observed = "Live international server, Dec 30, 2026. Client build unconfirmed. ";
phase(1, [
    ["patch","Launcher updates","Implemented","silkroad-gateway/src/patch.rs","launcher-updates","Start with a fresh 1.696 copy. Compare each offered version, interrupted download and final login."],
    ["entry","Login and character selection","Implemented","silkroad-agent/src/login/charselect.rs","/official-login-and-movement","Create both origins. Check roster, rejected names and world entry after reconnect."],
    ["movement","Movement and region crossings","Implemented","movement","/official-login-and-movement","Compare positions from two windows at the Jangan gate, Hotan stairs and a region seam."],
    ["visibility","Spawns and visibility","Implemented","visibility","/official-message-review","Record a moving monster entering view and turning. Compare with the other observer."],
    ["return","Return scrolls and travel","Implemented","reverse","/inventory-travel-1696","Compare interrupted returns, Devil Spirit on arrival and the saved reverse destination."],
    ["disconnect","Logout and lost connections","Partial","logout","jobs","Test town and field disconnects, delayed reconnect and planned shutdown with a loaded transport. Check cargo and death independently."],
    ["inventory","Inventory and storage","Implemented","storage_checkout_tests","/equipment-moves","Fill page one. Check auto-deposit, stack merges, full storage refusal and slots after reconnect."],
    ["equipment","Equipment restrictions","Implemented","equipment","/equipment-moves","Check both rings, off-hand, European mastery boundaries and broken gear bonuses."],
    ["repair","Repair and buyback","Tested","merchant","/npc-merchants","Compare the iSRO quote with gold charged, intact gear, six sales and the buyback list after login.",{pr:27,revision:"aa372c5b",test:"Isolated sale, duplicate refusal, single repair, Repair All and reconnect passed. See the repair review and issue 1.",note:"Notes/2026-12-24-0008-codex-repair-review.md"}],
    ["trade","Two-player exchange","Implemented","exchange","/player-trading","Exchange a bow and gold, cancel once and disconnect during confirmation. Check both inventories."],
    ["mounts","Mounts and riding","Implemented","mounts","/riding-horses","Observe a second rider across a region boundary and after dismissing or reconnecting."],
    ["pets","Pet pickup, feeding and revival","Implemented","companions/manage","companions","Check pet bag capacity, hunger and revival. Compare follow spacing with two pets."],
    ["aggro","Pet threat and monster targeting","Implemented","hostility","companions","Alternate owner and pet damage, taunt and use stealth. Measure target handoffs and the attacker cap."],
    ["damage","Damage and critical hits","Implemented","damage","/skill-parity","Compare physical and magical hits against the same armor with controlled buffs and criticals."],
    ["skills","Skill timing and effects","Implemented","attack","/skill-parity","Check range after cast start, impact timing, interruptions and status stacking on both screens.",{pr:213}],
    ["mastery","Skills and mastery points","Implemented","mastery","/skill-parity","Compare level caps, rejected upgrades, point costs and skill recall after login."],
    ["recovery","Potion timing and natural recovery","Implemented","potion","/auto-potion","Compare recovery ticks, grain swaps and shared cooldowns on both origins."],
    ["death","Death and resurrection","Implemented","death","death","Measure EXP loss, resurrection choices and buffs after a town return."],
    ["party","Party EXP and skill EXP","Implemented","exp","party-proximity","Compare equal and individual sharing near the range boundary, including an absent member."],
    ["progress","Levels and stat points","Implemented","stats","/leveling-estimate","Check a level-up, STR and INT allocation and saved HP, MP and points."],
    ["persistence","Saving and recovery","Implemented","progress_checkout","/player-trading","Interrupt an isolated save and confirm rollback, reconnect and a single grant on retry."]
]);
phase(2, [
    ["drops","World drops and rarity","Partial","loot","/loot-tables","Compare drop groups by monster and degree. Keep sampled rates separate from confirmed assignments."],
    ["bossloot","Boss rewards","Partial","loot_audit","unique-drop-audit","Check Roc, Medusa, Forgotten World and Temple exceptions separately from world drops."],
    ["ownership","Loot protection","Implemented","public_drop","/monster-rewards","Time when a second character can pick up protected gold and an item.",{pr:252}],
    ["shops","NPC prices and purchases","Implemented","silkroad-agent/src/world/shop.rs","/npc-merchants","Compare purchase price, currency, stack limits and full-bag rejection."],
    ["alchemy","Reinforcement and failure","Implemented","alchemy/reinforce","/alchemy","Time the progress bar and record success and failure costs, plus level and protection effects."],
    ["stones","Magic stones and attributes","Implemented","alchemy/stones","/alchemy","Compare changed options, unchanged options and reagent consumption."],
    ["sockets","Socket alchemy","Implemented","alchemy/sockets","/alchemy","Compare slot limits, matching stones, removal and saved socket effects."],
    ["processing","Dismantling and processing","Implemented","alchemy/processing","/alchemy","Check output types, counts and inventory space when processing a stack."],
    ["craft","Crafting and recipes","Implemented","crafting/mod","crafting","Check recipes, overflow refusal, job requirements and material consumption."],
    ["stalls","Stalls and search","Implemented","stall/mod","stalls","Compare listing, purchase, stale listings and seller disconnect with two accounts."],
    ["market","Consignment market","Implemented","consignment/mod","consignment","Compare fees, listing expiry and proceeds after reconnecting."],
    ["gori","Gori and job exchanges","Partial","jobs/tickets","jobs","Compare both sealed rune and four ticket choices at Gori. Confirm other towns before changing storage keepers.",{pr:224,evidence:observed+"Hotan Gori showed six job options. Auisan showed no rune options. Rusty routes these to commerce and storage NPCs."}],
    ["jobgear","Job gear and rune odds","Partial","alchemy/reinforce","jobs","Check failure at +0 and +1. Current equal exchange weights need independent evidence.",{pr:231}],
    ["gem","Gemstone appraisal","Missing","item_exchange/mod","item-exchange","Identify the NPC and accepted stone, then verify the gold quote and payout before enabling."],
    ["coupons","Equipment and coupon exchanges","Implemented","item_exchange/mod","item-exchange","Compare Exchange All, choice of equipment type and inventory refusal."]
]);
phase(3, [
    ["npcs","Town NPCs and menus","Partial","silkroad-agent/src/world/data.rs","/jangan-menus","Walk each town and compare NPC positions, headings, available services and option order."],
    ["spawns","Monster populations","Implemented","silkroad-agent/src/world/spawning.rs","/monster-rewards","Compare spawn groups, roaming radius and repopulation after a field empties."],
    ["uniques","Unique fights and kill credit","Implemented","unique","unique-drop-audit","Compare spawn notices and party damage credit through death, return and a full reset."],
    ["quests","Quest chains and prerequisites","Partial","quest","/npc-quests","Replay eligible chains for both origins through hand-in. Distinguish level gates and missing objectives."],
    ["daily","Daily quests and resets","Implemented","lamp_quests","genie","Compare hunt brackets, reset time, quest items and duplicate hand-ins."],
    ["cave","Jangan Cave and floor changes","Implemented","caves","caves","Check gates, stairs, floor identity and relogging below ground."],
    ["forgotten","Forgotten World","Implemented","instance/forgotten","forgotten-world","Check entry restrictions, treasure drops, talismans, timers and re-entry."],
    ["egypt","Job Temple and standings","Partial","egypt_temple/mod","egypt-temple","Compare job restrictions, standings refresh, six bosses and coin payouts on deployed main."],
    ["tomb","Pharaoh’s Tomb","Implemented","instance/tomb","pharaoh-tomb","Replay each difficulty. Check gates, boss order and independent party rewards."],
    ["shadows","Dungeon of Vicious Shadows","Implemented","instance/shadows","vicious-shadows","Check the minimum party, ticket consumption and expiry during a fight."],
    ["viper","White Viper finale","Implemented","white_viper_tests","white-viper","Replay the final encounter and check quest completion after reconnect."],
    ["jupiter","Jupiter Temple","Partial","instance/temple","jupiter-temple","Check hall and hideout doors, portal notices, extra tickets and drops at levels 111–120."],
    ["arabia","Arabia and Baghdad","Partial","instance/arabia","arabia-dungeon","Check field access, instance gates and Kalia progression through levels 121–130."],
    ["sky","Sky Temple","Implemented","late_areas","sky-temple","Check the Ice Temple gate at 125, the other gates at 131 and quest progression through 140."]
]);
phase(4, [
    ["matching","Party matching","Implemented","party","party-basics","Check level filters, invite expiry and leader disconnect with two clients."],
    ["chat","Chat and whispers","Implemented","silkroad-agent/src/chat/guild.rs","global-chat","Check channels, recipients, blocked users and global scroll consumption."],
    ["mail","Mail and attachments","Implemented","silkroad-agent/src/chat/mail.rs","/personal-mail-1696","Compare send, expiry and double collection from two characters.",{pr:221}],
    ["guild","Guild roles and storage","Implemented","guild_storage_tests","guild-roles","Compare rank changes, permission loss during withdrawal and saved balances."],
    ["union","Unions and guild wars","Implemented","union/mod","guild-wars","Check invitations, voting, war timers and both sides after surrender."],
    ["academy","Academy and Honor","Implemented","academy/mod","academy","Check graduation, ranking refresh, points and Honor shop purchases."],
    ["jobs","Hunter and Thief careers","Implemented","jobs/progress","jobs","Compare aliases, EXP, promotion requirements and career changes."],
    ["cargo","Specialty goods and target trade","Implemented","jobs/sack","jobs","Check bag capacity, registration, ferry crossings and restricted gates with cargo."],
    ["caravan","Consignment caravans","Partial","jobs/caravans","jobs","Check convoy visibility, shield changes and attack effects from both factions."],
    ["pvp","PvP and death penalties","Implemented","free_pvp","free-pvp","Check capes, kill penalties, safe zones and return after death."],
    ["fortress","Fortress War","Partial","fortress/war","fortress-war","Replay registration to settlement. Verify contribution scrolls and heart and command post skills."],
    ["tower","Fortress tower climbing","Missing","fortress/towers","fortress-war","Record entering and exiting an upgraded tower and what other players see."],
    ["battle","Battle Arena","Partial","arena/field","battle-arena","Check ghost rules, monster waves and coins by mode, team size and outcome.",{pr:252}],
    ["survival","Survival Arena","Partial","arena/desk","survival-arena","Check solo and party windows, previous results and the title shop.",{pr:251}],
    ["ctf","Capture the Flag match","Partial","arena/flag","capture-the-flag","Record start delay, key drop, flag reset, resurrection and where the reward arrives."],
    ["ctf-gift","Capture the Flag presents","Missing","events/talk","capture-the-flag","Identify award conditions and actual prize. Distinguish trophy 23353 from registration ticket 23354.",{evidence:observed+"So-Ok asked for 10 tickets separately from match registration. No reward was collected."}],
    ["styria","Styria Clash","Implemented","arena/styria","styria","Check faction minimums, protected areas, interrupted channels, comeback buffs and rewards."]
]);
phase(5, [
    ["winter","Snow Flake exchange","Partial","events/seasonal","seasonal-events","Confirm the missing-item reply, reward distribution and which actions advance the goal.",{evidence:observed+"So-Ok requested ten Snow Flakes. The missing-item response referenced the Christmas party."}],
    ["gauge","Snow Flake counter","Missing","events/seasonal","seasonal-events","Compare initial progress, threshold, refresh and reset. The local portal already counts contributions.",{evidence:observed+"The counter went from 48,382 to 49,072 of 54,082 and persisted from Hotan to Donwhang. The goal formula is unknown."}],
    ["snow","Winter weather","Partial","weather","weather","Check seasonal snow separately from regional weather and time its start and end.",{evidence:observed+"Snow was visible in both Hotan and Donwhang."}],
    ["gift-gm","GM’s Gift Box","Missing","events/talk","events","Identify the eligible box variant, refusal and payout.",{evidence:observed+"So-Ok listed a separate GM’s Gift Box option."}],
    ["gift-special","Special Gift Box","Missing","events/talk","events","Verify item 43784 eligibility and reward before enabling.",{evidence:observed+"So-Ok listed Special Gift Box separately from the GM box."}],
    ["balloons","Balloon Carnival","Implemented","events/balloon","balloon-event","Verify hourly claims, rubber drops, failures and exchange expiry."],
    ["genie","Homeless Genie","Implemented","events/genie","genie","Compare the no-lamp dialogue, multiple lamp types and level restrictions."],
    ["titles","Achievements and titles","Implemented","titles/mod","titles","Check selected title on a second client and after reconnect. Verify non-title achievements separately.",{evidence:observed+"Four available achievements, one equippable title. Big Spender required 100 million gold spent."}],
    ["attendance","Attendance rewards","Implemented","attendance","/attendance","Compare daily reset, missed days and a second character on the same account."],
    ["pop","Magic POP draws","Implemented","magic_pop","item-exchange","Check prize and consolation coupon persistence and inventory refusal."],
    ["premium","Premium benefits","Partial","boosters","boosters","Compare activation, conflicting tickets and expiration across logout."],
    ["mall","F10 Item Mall","Partial","mall_expansion","silk-mall","Deferred until the owner provides the final walkthrough. Preserve current behavior.",{scope:"Deferred"}],
    ["bot","Web and offline hunts","Custom","tools/smc/community/botting.mjs","/web-hunting","Keep portal controls independent of baseline progression. Check session stop reasons."],
    ["rat","Rusty the Rat","Custom","tools/rusty_rat.py","/rusty-rat","Keep custom NPC content separate from official town comparisons."],
    ["admin","Administration and scheduling","Custom","tools/smc/server.mjs","admin-operations","Verify operator access, audit logs and restart safety in isolation."]
]);
phase(6, [
    ["china-140","Chinese progression to 140","Partial","starter_gear","/leveling-estimate","Play from creation through level 140 at reference rates. Record blocked quests and gear gaps without GM help."],
    ["europe-140","European progression to 140","Partial","race_quest_tests","/leveling-estimate","Repeat on a European character including group play, class equipment and promotion gates."],
    ["higher-140","Endgame progression and level cap","Partial","late_areas","jupiter","Check the 110→111, 120→121 and 130→131 transitions. Compare the local 255,015,336,983,235 XP requirement at 139→140 with live iSRO. Test XP, SP and stat points after a kill and quest hand-in at cap. Reconnect and check the saved values."]
]);
