"use strict";
// Icons are drawn at their final size. Only the gold details pulse.
function emblem(kind){
    const marks={
        stats:'<path d="M7 37 22 22l6 6 19-19m-12 1 12-1-1 12M10 46h38M18 42V32m10 10v-7m10 7V25"/>',
        uniques:'<path d="M27 48 14 36l-2-15L5 6l12 11 10-6 10 6L49 6l-7 15-2 15ZM14 18l13 9 13-9M17 27l6 4m14-4-6 4m-11 8 7-3 7 3M27 12v9"/>',
        events:'<path d="M24 41C15 33 10 27 10 18a17 15 0 0 1 34 0c0 9-6 16-14 23ZM10 19q9 9 17 0 8 9 17 0M27 3Q11 17 25 41m2-38q16 14 2 38m-6 4h8l-1 6h-6z"/>'
    };
    return `<svg class="insignia" viewBox="0 0 54 54" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" aria-hidden="true">${marks[kind]}<path stroke="#ffca58" stroke-width="2.4" d="M4 48Q21 37 51 40"/></svg>`;
}
const worldNames={stats:"Server statistics",uniques:"Unique tracker",events:"Events"};
async function worldPage(kind){
    const data=await api("world");
    const tools=kind==="uniques"?`<div class="tracker-tools"><input id="findBoss" type="search" maxlength="60" placeholder="Find a Unique" aria-label="Find a Unique">
        <select id="bossState" aria-label="Spawn status"><option value="all">All Uniques</option><option value="alive">Alive</option><option value="waiting">Respawning</option></select></div>`:"";
    return `<section id="world" data-kind="${kind}"><div class="world-title">${emblem(kind)}<div><div class="eyebrow">RustyRoad · World</div><h1>${worldNames[kind]}</h1></div>
        <button class="outline refresh" type="button">↻ Refresh</button></div>${tools}
        <div id="worldBody">${worldBody(kind,data)}</div></section>`;
}
const pct=n=>(n*100).toLocaleString(locale,{maximumFractionDigits:2})+"%";
function distribution(pairs,total){
    return pairs.map(([name,count])=>`<div class="meter"><div class="spread"><span>${name}</span><b>${num(count)} <small>${total?pct(count/total):""}</small></b></div>
        <progress aria-label="${e(name)}" value="${Number(count)||0}" max="${Number(total)||1}"></progress></div>`).join("");
}
function population(samples=[]){
    const counts=samples.map(v=>v.count).filter(Number.isFinite);
    if(!counts.length)return "";
    const max=Math.max(...counts,1);
    const time=t=>new Date(t).toLocaleTimeString(locale,{hour:"2-digit",minute:"2-digit"});
    return `<article class="card wide"><div class="spread"><h2>Players online</h2><small>Peak · ${num(Math.max(...counts))}</small></div>
      <div class="population">${samples.map(pt=>`<div tabindex="0" aria-label="${time(pt.time)} · ${pt.count==null?"—":num(pt.count)}">
        <svg viewBox="0 0 12 100" preserveAspectRatio="none" aria-hidden="true"><path fill="currentColor" d="M0 100V${pt.count==null?100:98-95*pt.count/max}l12 -2V100Z"/></svg>
        <span>${time(pt.time)} · ${pt.count==null?"—":num(pt.count)}</span></div>`).join("")}</div>
      <div class="spread"><small>${time(samples[0].time)}</small><small>One sample per minute · Up to 1 hour</small><small>${time(samples.at(-1).time)}</small></div></article>`;
}
function statistics(s,r,samples){
    const jobs=[1,2].map(job=>r?.jobs?.find(row=>row.job===job)||{accounts:0,characters:0,average:0,highest:0});
    const [h,t]=jobs,total=h.accounts+t.accounts;
    const job=(title,j)=>`<div class="job"><h3>${title}</h3><strong>${num(j.accounts)}</strong> <small>${j.accounts===1?"account":"accounts"}</small>
        ${details([["Characters",num(j.characters)],["Average job level",j.characters?j.average.toFixed(1):"—"],["Top job level",j.highest||"—"]])}</div>`;
    const share=total?h.accounts/total:0;
    return metrics(s)+`<div class="world-grid"><article class="card wide"><div class="spread"><h2>Hunters &amp; Thieves</h2>${link("Job rankings ↗","#rankings/jobs")}</div>
        ${!r?.jobs?"<p>Waiting for the game server.</p>":`<section class="versus">${job("Hunters",h)}
        <div class="compass"><svg viewBox="0 0 120 120" aria-hidden="true"><circle cx="60" cy="60" r="54" stroke="#564124" stroke-dasharray="1 3"/>
        <circle cx="60" cy="60" r="46" stroke="${total?"#ede8d8":"#342e24"}" stroke-width="8"/>
        <circle cx="60" cy="60" r="46" pathLength="100" stroke-dasharray="${100*share} 100" stroke="#ffca58" stroke-width="8" transform="rotate(-90 60 60)"/></svg>
        <div><b>${total?pct(share):"—"}</b><small>Hunters</small></div></div>${job("Thieves",t)}</section>`}</article>
        ${population(samples)}
        <article class="card"><h2>Character levels</h2>${distribution([["1–29",s.starting],["30–59",s.growing],["60–89",s.advanced],["90+",s.veteran]],s.characters)}
        ${details([["Average level",num(s.average)],["Highest level",num(s.highest)]])}</article>
        <article class="card"><h2>Origins</h2>${distribution([["Chinese",s.chinese],["European",s.european]],s.characters)}
        ${details([["Guilds",num(s.guilds)],["Guild members",num(s.members)],["Logged out in 7 days",num(s.recent)]])}</article>
        <article class="card wide"><div class="spread"><h2>World details</h2>${link("Unique tracker ↗","#uniques")}</div>
        ${details([["Loaded regions",num(s.regions)],["Normal quests",num(s.quests)],["Uniques alive",r?num(r.uniques.filter(x=>x.alive).length):"—"],["XP rate",num(s.xp)+"×"],["SP rate",num(s.sp)+"×"],["Loot rate",num(s.loot)+"×"]])}</article></div>`;
}
function clock(ms){
    if(ms<=0)return translate("Due now");
    const seconds=Math.ceil(ms/1000);
    return [Math.floor(seconds/3600),Math.floor(seconds/60)%60,seconds%60].map(v=>String(v).padStart(2,"0")).join(":");
}
function bossList(r,now){
    const rows=r.uniques.slice().sort((a,b)=>Number(!!b.alive)-Number(!!a.alive)||a.remaining-b.remaining||a.level-b.level);
    const alive=rows.filter(x=>x.alive).length;
    return `<article class="card"><div class="spread"><h2>${num(alive)} / ${num(rows.length)} <span>alive</span></h2><small>Public spawns · Refreshes every 15 seconds</small></div>
        <div class="boss-row boss-head"><span>Unique</span><span>Status</span><span>Last kill</span><span>Respawn in</span></div>
        ${rows.map(b=>{
            const left=b.remaining===null?null:b.remaining-(now-r.sampled);
            const name=b.name.startsWith("MOB_")?b.name.slice(4).replaceAll("_"," "):b.name;
            return `<div class="boss-row" data-boss="${e(name)}" data-state="${b.alive?"alive":"waiting"}">
                <div><b translate="no">${e(name)}</b><small>Lv. ${num(b.level)}</small></div>
                <span class="signal ${b.alive?"lit":""}">${b.alive?"Alive":"Respawning"}</span>
                <div><small class="mobile-only">Last kill</small>${b.defeated?`<span translate="no">${e(b.killer||"—")}</span><small>${when(b.defeated)}</small>`:"No record yet"}</div>
                <div><small class="mobile-only">Respawn in</small>${left==null?"—":`<time data-end="${Date.now()+left}">${clock(left)}</time>`}</div></div>`;
        }).join("")}<p id="noBoss" hidden>No matching Uniques.</p></article>`;
}
function giftName(g){
    if(g.gold)return num(g.gold)+" gold";
    let item=g.item||"";
    const m=/^ITEM_ETC_(HP|MP)_POTION_0([345])$/.exec(item);
    if(m)item=m[1]+" potion ("+({"3":"medium","4":"large","5":"X-large"})[m[2]]+")";
    else if(item==="ITEM_ETC_SCROLL_RETURN_01")item="Return Scroll";
    return num(g.amount)+" × "+e(item.replaceAll("_"," "));
}
function seasonalEvents(r,now){
    const s=r.seasonal;
    if(!s?.events?.length)return "";
    const date=ms=>e(new Date(ms).toLocaleString(locale,{timeZone:"America/Chicago",timeZoneName:"short"}));
    return '<div class="world-grid">'+s.events.map(row=>{
        const end=row.active?row.end:row.start;
        const winter=row.key==="winter";
        const target=winter?"10 Snowflakes from Snow Slaves":row.key==="lucky"?num(s.boxes)+" Lucky Box(es) from monsters":"the letters in "+e(s.word)+" from monsters";
        return `<article class="card ${winter?"wide":""}"><div class="eyebrow">${row.active?"Active":"Upcoming"} · ${row.active?"Ends":"Starts"} in <time data-end="${end}">${clock(end-now)}</time></div>
        <h2>${e(row.name)}</h2><p>Collect ${target}. Exchange at Event So-Ok with one open inventory slot. ${row.key==="lucky"?"Unspent boxes expire when the event ends.":""}</p>
        <p>${date(row.start)} – ${date(row.end)} · ${pct(row.chance/100)} drop chance ${row.gap?"· Level gap ±"+num(row.gap):""}</p>
        ${winter?`<p>The shared goal is ${s.snowflakeGoal?num(s.snowflakeGoal)+" Snowflakes for the whole server":num(s.goalPerCharacter ?? 1_000)+" Snowflakes per character on the server"} each round. Trade at So-Ok to unlock +${num(s.percent)}% EXP and skill EXP for ${num(s.minutes)} minutes. After five Knight clears, the Princess joins the Knights immediately. Boss level ${num(s.level)}. Each boss winner earns a cleaning credit. Bring a Dirty Lamp to So-Ok and choose “Hand the lamp” for a Genie’s Lamp.</p>
        ${row.active?`<progress max="${s.goal||1}" value="${Math.min(s.goal,s.flakes)}"></progress> ${num(s.flakes)} / ${num(s.goal)} flakes · ${num(s.clears)} clears · ${num(s.bosses)} bosses remaining
        ${s.until>now?`<p>Boost ends in <time data-end="${s.until}">${clock(s.until-now)}</time></p>`:""}`:""}`:""}</article>`
    }).join("")+"</div>";
}
function festival(r,now){
    const special=seasonalEvents(r,now);
    const c=r.carnival;
    if(!c)return special || '<article class="card"><h2>Active events</h2><p>No active events.</p><h2>Upcoming events</h2><p>No events scheduled.</p></article>';
    const stamp=value=>e(value.slice(0,16));
    const upcoming=c.windows.slice(c.active?1:0);
    const giveaway=r.clock.slice(14,16)>="50"&&c.active;
    return special+`<div class="world-grid"><article class="card wide carnival"><div class="eyebrow">${c.active?"Active events":"Upcoming events"}</div>
        <h2>Balloon Carnival</h2><p class="signal">${c.active?"Ends":"Starts"} ${stamp(c.windows[0][c.active?"end":"start"])} · Central Time (Chicago)</p><p>Visit Carnival Manager Jooa in Jangan. Summon a balloon in town with your pet dismissed. Pump to advance, or choose Tack to take the current prize. A burst ends the attempt.</p>
        ${details([["Season",num(c.season)],["Daily attempts",c.daily===2147483647?"Unlimited":num(c.daily)],["Rainbow points",num(c.points)],["Central Time",stamp(r.clock)]])}</article>
        <article class="card"><h2>Balloon giveaway</h2><p class="signal ${giveaway?"lit":""}">${giveaway?"Open now":":50 – :59"}</p>
        <p>During the last ten minutes of each active hour, claim two random balloons once from Jooa. The stock resets hourly.</p>
        ${details([["Claims per hour",num(c.claims)],["Rubber drop",pct(c.rubber)],["Level gap","±"+num(c.gap)]])}
        <p>Pick up Rubber Pieces by hand from monsters within the level gap. Jooa trades every ten pieces for one Unicorn balloon.</p></article>
        <article class="card"><h2>Upcoming events</h2><p>${upcoming.length?"Balloon Carnival · "+stamp(upcoming[0].start):"No further Carnival dates."}</p>
        <h3>Event schedule</h3><small>Central Time · America/Chicago</small>${c.windows.map(win=>`<div class="event-slot"><time>${stamp(win.start)}</time> → <time>${stamp(win.end)}</time></div>`).join("")}</article>
        <article class="card wide"><h2>Pump chances &amp; prizes</h2>
        <p>Each attempt counts toward the daily limit, including bursts. Level 6 settles automatically.</p>
        ${c.gifts.map((tier,i)=>`<div class="prize"><b>Lv. ${i+1}</b><span>${i<c.chances.length?"Pump ↑ "+pct(c.chances[i]):"Max level"}</span><div>${tier.map(g=>giftName(g)+" · "+pct(g.chance)).join("<br>")}</div></div>`).join("")}</article></div>`;
}
function worldBody(kind,{stats:s,now,samples,report:r}){
    if(kind==="stats")return statistics(s,r,samples);
    return r?(kind==="uniques"?bossList(r,now):festival(r,now)):'<p class="card">Waiting for the game server.</p>';
}
function filterBosses(){
    if(!$("findBoss"))return;
    const text=$("findBoss").value.toLowerCase(),state=$("bossState").value;
    let count=0;
    for(const row of main.querySelectorAll("[data-boss]")){
        row.hidden=!row.dataset.boss.toLowerCase().includes(text)||(state!=="all"&&row.dataset.state!==state);
        if(!row.hidden)count++;
    }
    if($("noBoss"))$("noBoss").hidden=!!count;
}
async function refreshWorld(){
    const el=$("worldBody");
    if(!el||el.dataset.busy||el.contains(document.activeElement))return;
    el.dataset.busy="1";
    try{
        const kind=$("world").dataset.kind,data=await api("world");
        if(el.isConnected){el.innerHTML=worldBody(kind,data);localize(el);filterBosses()}
    }catch{el.textContent=translate("Waiting for the game server.")}
    finally{delete el.dataset.busy}
}
setInterval(()=>{if(!document.hidden&&document.getElementById("world"))refreshWorld()},15000);
setInterval(()=>{if(!document.hidden)for(const t of document.querySelectorAll("time[data-end]"))t.textContent=clock(t.dataset.end-Date.now())},1000);

// Preferences and topic IDs stay on this browser. Every read still goes through board access checks.
function readPref(key,fallback){
    try{return JSON.parse(localStorage.getItem("rr:"+user.username+":"+key))??fallback}catch{return fallback}
}
function savePref(key,value){
    try{localStorage.setItem("rr:"+user.username+":"+key,JSON.stringify(value));return true}
    catch{toast("Browser storage is unavailable.");return false}
}
function appearance(){
    for(const k of ["compactRows","noMotion","largeText"])
        document.documentElement.classList.toggle(k,!!user&&readPref(k,false)===true);
}
function preferences(){
    return `<details class="card settings"><summary>Display preferences</summary><p>Saved for this account on this browser.</p>
    <div class="buttons">${[["compactRows","Compact discussions"],["noMotion","Reduce motion"],["largeText","Larger text"]].map(([key,name])=>
      `<label><input type="checkbox" data-pref="${key}" ${readPref(key,false)?"checked":""}>${name}</label>`).join("")}</div></details>`;
}
function savedTopics(){
    const value=readPref("topics",[]);
    return Array.isArray(value)?value.filter(Number.isSafeInteger).slice(0,80):[];
}
function forumFilter(query,board){
    const options=(name,list)=>list.map(([key,label])=>
        `<option value="${key}" ${query.get(name)===key?"selected":""}>${label}</option>`).join("");
    const bugs=board==="bugs";
    return `<form role="search" class="board-tools" id="forumFilter">
      <div class="forum-query">
        <label for="forumSearch"><svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><circle cx="10" cy="10" r="7"/><path d="M15 15l6 6"/></svg>Search forums</label>
        <input id="forumSearch" name="search" placeholder="Search titles, posts, replies or authors" maxlength="80" type="search" value="${e(query.get("search"))}">
        <button>Search</button>
      </div>
      <div class="forum-options">
        <select name="scope" aria-label="${e(translate("Search in"))}">${options("scope",[["all","All fields"],["title","Titles only"],["posts","Posts and replies"],["author","Author"]])}</select>
        ${bugs?`<select name="status" aria-label="${e(translate("Report status"))}">${options("status",[["","All statuses"],...Array.from(bugStates.keys(),v=>[v,v])])}</select>`:""}
        <select name="sort" aria-label="Sort discussions">${options("sort",[["active","Last activity"],["new","Newest first"],["popular","Most replies"],["unanswered","Unanswered"]])}</select>
        ${user?`<label><input type="checkbox" name="saved" value="1" ${query.has("saved")?"checked":""}>Saved only</label>`:""}
        <button type="button" class="quiet" id="clearFilter">Reset</button>
      </div></form>`;
}
function searchExcerpt(t,search){
    if(!search)return "";
    let value="";
    if(t.match_text){
        const raw=t.match_text,at=raw.toLowerCase().indexOf(search.toLowerCase());
        value=at<0?e(raw):e(raw.slice(0,at))+"<mark>"+e(raw.slice(at,at+search.length))+"</mark>"+e(raw.slice(at+search.length));
    }
    const reply=t.match_reply?`<a class="link" href="#topic/${t.id}/${t.match_page}/reply-${t.match_reply}">${e(translate("Matching reply ↗"))}</a>${t.match_author?` · <bdi>${e(t.match_author)}</bdi>`:""}`:"";
    return reply||value?`<div class="search-hit">${reply}<div translate="no">${value}</div></div>`:"";
}
function forumSubmit(f){
    const selected=location.hash.split("/")[1],board=Object.hasOwn(boards,selected)?selected:"all";
    const params=f?new URLSearchParams(new FormData(f)).toString():"";
    go("#forum/"+board+"/0"+(params?"/"+params:""));
}
function byAuthor(v,kind,reply){
    return `<div class="entry"><aside>${signature(v)}
        ${v.race?`<small>${e(v.race)}</small>`:""}
        ${v.motto?`<p translate="no">${e(v.motto)}</p>`:""}
        ${user&&v.character?link("View profile","#player/"+v.character):""}</aside>
        <div class="entry-body"><div class="spread"><small>${when(v.created)}${v.edited_at?" · "+e(message("Edited by staff {0}",when(v.edited_at))):""}</small>
        ${reply?'<button type="button" class="quiet quote">Quote</button>':""}</div>
        <div class="prose">${v.html}</div></div></div>`;
}
function mountCommunity(){
    filterBosses();
    for(const field of main.querySelectorAll("#forumFilter select,#forumFilter [type=checkbox]"))
        field.onchange=()=>forumSubmit(field.form);
    $("forumFilter")?.addEventListener("submit",event=>{
        event.preventDefault();event.stopPropagation();forumSubmit(event.currentTarget);
    });
    $("clearFilter")?.addEventListener("click",()=>forumSubmit(null));
    $("findBoss")?.addEventListener("input",filterBosses);
    $("bossState")?.addEventListener("change",filterBosses);
    $("world")?.querySelector(".refresh").addEventListener("click",refreshWorld);
    for(const field of main.querySelectorAll("[data-pref]"))field.onchange=()=>{
        if(savePref(field.dataset.pref,field.checked))appearance();
    };
    for(const b of main.querySelectorAll(".quote"))b.onclick=()=>{
        const area=main.querySelector("form[data-action=reply] textarea");
        if(!area)return;
        const quote=b.closest(".entry").querySelector(".prose").innerText.trim().slice(0,900);
        const text=quote.split("\n").map(line=>"> "+line).join("\n")+"\n\n";
        if(text.length+area.value.length>area.maxLength)return toast("Not enough room for a quote.");
        area.value+=area.value?"\n"+text:text;
        area.focus();area.setSelectionRange(area.value.length,area.value.length);
    };
    const save=$("saveTopic");
    if(save)save.onclick=()=>{
        const id=Number(save.dataset.id),list=savedTopics(),exists=list.includes(id);
        if(!exists&&list.length>=80)return toast("Remove a saved topic first.");
        if(savePref("topics",exists?list.filter(n=>n!==id):[id,...list])){
            save.textContent=translate(exists?"Save topic":"Unsave topic");
            save.setAttribute("aria-pressed",String(!exists));
        }
    };
}
