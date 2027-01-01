"use strict";
// Imported as a module by /admin. Keep website forms, IDs, styles and event
// delegation isolated from the server controls in the surrounding document.
const shell=document.getElementById("communityPage");
const root=shell?shell.attachShadow({mode:"open"}):document;
if(shell){
    root.innerHTML='<link rel="stylesheet" href="/community/site.css"><link rel="stylesheet" href="/community/world.css">'+
        '<div id="main"></div><div id="toast" role="status" hidden></div>';
}
const {t:translate,apply:localize,locale}=shell?{t:s=>s,apply:()=>{},locale:"en-US"}:roadLanguage;
const message=(key,...args)=>translate(key).replace(/\{(\d)\}/g,(_,i)=>args[i]);
const $=id=>root.getElementById(id),main=$("main");
const e=v=>String(v??"").replace(/[&<>"']/g,c=>({"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;","'":"&#39;"}[c]));
const num=v=>v==null?"—":/^-?\d+$/.test(v)?BigInt(v).toLocaleString(locale):e(v);
const when=v=>new Date(v).toLocaleString(locale,{month:"short",day:"numeric",year:"numeric",hour:"numeric",minute:"2-digit"});

let user,mail,local,discord,sequence=0,toastTimer;
// Invalidate the other tabs' views without sending account data or tokens.
const sessionEvents=typeof BroadcastChannel==="function"?new BroadcastChannel("rusty-session"):null;
function clearAccountView(){
    ++sequence;
    user=null;
    main.replaceChildren();
    if(!shell)$("access").replaceChildren();
}
if(sessionEvents)sessionEvents.onmessage=()=>{clearAccountView();render()};
function toast(text){
    $("toast").textContent=translate(text);$("toast").hidden=false;clearTimeout(toastTimer);
    toastTimer=setTimeout(()=>$("toast").hidden=true,5200);
}
async function api(path,body){
    const response=await fetch("/community/"+path,{method:body?"POST":"GET",headers:{"Content-Type":"application/json"},
        mode:"same-origin",referrerPolicy:"same-origin",redirect:"error",body:body?JSON.stringify(body):undefined,signal:AbortSignal.timeout(26000)});
    if(response.status===413)throw Error(path==="notices"||path==="cover"?"The image exceeds the upload limit.":"The request is too large. Shorten it and try again.");
    const data=await response.json().catch(()=>{throw Error("The server did not finish the request (HTTP "+response.status+"). Please try again.")});
    if(!response.ok)throw Error(data.error||"Request failed.");
    if(body&&["login","signup","password","passcode","reset","logout"].includes(path)){
        sessionEvents?.postMessage("refresh");
        if(path==="logout")clearAccountView();
    }
    return data;
}
const btn=(title,target,primary=false)=>`<a class="btn ${primary?"":"outline"}" href="${e(target)}">${e(title)}</a>`;
const destination=target=>shell&&/^#(player|guild|security)\b/.test(target)?"/"+target:target;
const link=(title,target)=>`<a class="link" href="${e(destination(target))}">${e(title)}</a>`;
const heading=(name,sub,right="")=>`<section class="page"><div class="eyebrow">${e(sub)}</div><div class="spread"><h1>${e(name)}</h1>${right}</div></section>`;
const form=(action,fields,title,extra="")=>`<form method="post" data-action="${action}">${fields}<div class="error" role="alert"></div><button>${e(title)}</button>${extra}</form>`;
const hidden=(name,value)=>`<input type="hidden" name="${name}" value="${e(value)}">`;
const input=(label,name,type="text",attrs="",hint="")=>`<label>${e(label)}<input type="${type}" name="${name}" required ${attrs}>${hint?`<small>${e(hint)}</small>`:""}</label>`;
const pass=(name="password",current=false)=>input(current?"Current password":"Password",name,"password",current?'autocomplete="current-password" maxlength="72"':'autocomplete="new-password" minlength="8" maxlength="32" pattern="[!-~]{8,32}"',current?"":"8–32 visible letters, numbers or symbols. No spaces.");
const emailBox=input("Email address","email","email",'autocomplete="email" maxlength="254"');
const postBox=`<label>Message<textarea name="body" maxlength="4000" required rows="7"></textarea><small>Markdown supported · **bold**, *italics*, ## headings and - lists</small></label>`;
if(!shell)$("navToggle").onclick=()=>{const toggle=$("navToggle");toggle.setAttribute("aria-expanded",toggle.getAttribute("aria-expanded")!=="true")};
function access(page){
    $("navToggle").setAttribute("aria-expanded","false");
    $("access").innerHTML=user?`${user.admin?btn("Admin portal","/admin"):""}${btn("Account","#account")}<button class="quiet" data-op="logout">Sign out</button>`:
        `<a href="#login" class="btn quiet">Sign in</a>${btn("Join now","#signup",true)}`;
    for(const a of document.querySelectorAll("nav a"))a.classList.toggle("current",a.hash==="#"+(["topic","new"].includes(page)?"forum":page));
}
function badge(s){
    return `<span class="pill ${s.online?"":"down"}"><i class="dot"></i>${s.online?"Online":"Offline"}</span>`;
}
const metrics=s=>`<section class="metrics" id="metrics">
<div><small>Rusty · Game server</small><strong>${badge(s)}</strong></div>
<div><small>Players online</small><strong>${num(s.players)}</strong></div>
<div><small>Characters</small><strong>${num(s.characters)}</strong></div>
<div><small>Level cap</small><strong>${num(s.cap)}</strong></div></section>`;
const boards={general:"General",parties:"Party finder",trading:"Marketplace",help:"Help & guides",bugs:"Bug reports",news:"News",staff:"Staff room"};
const face=v=>v.model?`<img class="face" loading="lazy" alt="" src="/community/portrait?id=${Number(v.model)}">`:"";
const player=v=>user&&v.character?link(v.author||v.name,"#player/"+v.character):e(v.author||v.name);
const crest=v=>[v.union_crest,v.crest].filter(Boolean).map(id=>`<canvas width="16" height="16" aria-hidden="true" data-crest="${Number(id)}"></canvas>`).join("");
const guild=v=>v.guild?`<span class="guild">${crest(v)}${user?link(v.guild,"#guild/"+v.guild_id):e(v.guild)}</span>`:"";
let colors;
function palette(){
    return colors??=api("portrait?id=palette").catch(err=>{colors=null;throw err});
}
function drawBadge(canvas,pixels,table){
    const ctx=canvas.getContext("2d"),im=ctx.createImageData(16,16);
    pixels.forEach((p,i)=>im.data.set([...table.slice(3*p,3*p+3),255],4*(i^240)));
    ctx.putImageData(im,0,0);
}
function badges(){
    const icons=new Map();
    for(const canvas of main.querySelectorAll("canvas[data-crest]")){
        const id=canvas.dataset.crest;
        if(!icons.has(id))icons.set(id,Promise.all([api("badge?id="+id),palette()]));
        icons.get(id).then(([p,c])=>drawBadge(canvas,p,c)).catch(()=>{canvas.hidden=true});
    }
}
const signature=v=>`<div class="byline">${face(v)}<div><strong>${v.guild?'<span class="guildtag">'+crest(v)+' ['+(user?link(v.guild,'#guild/'+v.guild_id):e(v.guild))+(v.grant_name?' * '+e(v.grant_name):'')+']</span> ':''}${player(v)}</strong>${v.level?'<small>Lv. '+num(v.level)+' · '+e(v.build)+'</small>':''}</div></div>`;
const author=v=>`<div class="byline">${face(v)}<div><strong>${player(v)}</strong>${guild(v)}</div></div>`;
function ranked(rows,kind="level"){
    if(kind==="hunters"||kind==="thieves"){
        return rows.map((r,i)=>`<div class="line"><span class="rank ${i<3?"top":""}">${String(i+1).padStart(2,"0")}</span>
            <div class="grow"><strong translate="no">${e(r.alias)}</strong><small>Rank ${num(r.promotion)} · ${num(r.progress)} job XP</small></div>
            <span class="badge">Job Lv. ${num(r.rank_level)}</span></div>`).join("")||'<p class="empty">No listed job aliases yet.</p>';
    }
    return rows.map((r,i)=>`<div class="line"><span class="rank ${i<3?"top":""}">${String(i+1).padStart(2,"0")}</span>
      <div class="grow">${kind==="guilds"?guild(r):author(r)}<small>${kind==="guilds"?num(r.members)+" members · "+num(r.points)+" GP":'<span translate="no">'+e(r.motto||"")+'</span>'}</small></div>
      <span class="badge">${kind==="jobs"?"Job ":""}Lv. ${num(r.rank_level??r.level)}</span></div>`).join("")||'<p class="empty">No entries yet.</p>';
}
const bugStates=new Map([["Open","open"],["In Progress","progress"],["Fixed","fixed"],["Closed","closed"]]);
const bugGuide={
    Open:"The report has been submitted and awaits investigation.",
    "In Progress":"The issue is being investigated or a fix is underway.",
    Fixed:"A fix has been implemented. Please retest when the update is available.",
    Closed:"The report has been resolved, duplicated, determined to be intended behavior or otherwise concluded."
};
function reportGuide(){
    return `<details class="report-key"><summary>What do the statuses mean?</summary>${Array.from(bugStates.keys(),state=>
        `<div>${bugBadge({board:"bugs",bug_status:state})}<span>${bugGuide[state]}</span></div>`).join("")}</details>`;
}
function bugBadge(t){
    if(t.board!=="bugs"||!bugStates.has(t.bug_status))return "";
    return `<span title="${e(translate(bugGuide[t.bug_status]))}" class="bug-state bug-${bugStates.get(t.bug_status)}" translate="no">${e(translate(t.bug_status))}</span>`;
}
function bugControl(t){
    if(!user?.admin||t.board!=="bugs")return "";
    const options=Array.from(bugStates.keys(),state=>`<option value="${state}"${state===t.bug_status?" selected":""}>${state}</option>`).join("");
    return `<div class="bug-control">${form("moderate",hidden("action","status")+hidden("kind","topic")+
        hidden("id",t.id)+hidden("revision",t.revision)+
        `<label>Report status<select name="status">${options}</select></label>`,"Update status")}</div>`;
}
function discussions(rows,search=""){
    return rows.map(t=>`<div class="line">${face(t)}<div class="grow"><div class="thread-title"><strong>${link((t.pinned?"Pinned · ":"")+t.title,"#topic/"+t.id)}</strong>${bugBadge(t)}</div>
       <small>${e(translate(boards[t.board]))} · ${player(t)} · ${when(t.bumped)}</small>${searchExcerpt(t,search)}</div><span class="badge">${t.locked?(t.board==="bugs"?"Locked":"Closed"):num(t.replies)+(" "+translate(t.replies===1?"reply":"replies"))}</span></div>`).join("")||
        '<p class="empty">No discussions here yet.</p>';
}
const excerpt=s=>e(s.replace(/^#{1,6} +|^> +/gm,"").replace(/\*\*|\x60/g,"").replace(/\[([^\]]+)\]\([^)]+\)/g,"$1"));
function newsFeed(news){
    return `<section class="card news"><div class="spread"><h2>News</h2>${user?.publisher?btn("Publish news",user.admin?"/admin#new/news":"#new/news"):""}${link("Archive ↗","#forum/news")}</div>
    ${news.map(t=>`<article><div class="date"><b>${new Date(t.created).getDate()}</b>${new Date(t.created).toLocaleString(locale,{month:"short"})}</div>
        <div class="grow"><h3>${link(t.title,"#topic/"+t.id)}</h3><p class="post">${excerpt(t.excerpt)}${t.excerpt.length===400?"…":""}</p>
        <small>${player(t)} · ${link(translate("Read more")+" · "+num(t.replies)+" "+translate("comments"),"#topic/"+t.id)}</small></div></article>`).join("")||'<p>Server updates will appear here.</p>'}</section>`;
}
async function profilePage(id,page=0){
    page=Number(page)||0;
    const v=await api("player?id="+Number(id)+"&page="+page);
    return `<section class="compact">${heading(v.name,"Player profile",face(v))}<div class="card">${guild(v)}
    <p>Level ${num(v.level)} · ${e(v.race)}</p><p translate="no">${e(v.motto)}</p></div><h2>Post history</h2>
    ${v.history.slice(0,20).map(t=>`<article class="card"><small>${when(t.created)} · ${e(translate(boards[t.board]))}</small><h3>${link((t.reply?"Re · ":"")+t.title,"#topic/"+t.id)}</h3><p class="post">${excerpt(t.excerpt)}</p></article>`).join("")||"<p>No public posts yet.</p>"}
    ${pager("#player/"+v.character,page,v.history.length>20)}</section>`;
}
function crestForm(g,union){
    const n=union?g.union_crest:g.crest,level=union?5:4,item=(union?9270:9268)+(n?1:0);
    const kind=union?"Union":"Guild",title=(n?"Delete ":"Register ")+kind.toLowerCase()+" icon";
    return `<article class="card"><h3>${kind} icon</h3>
       ${!n&&g.level<level?"Requires guild level "+level+".":!g.master.scrolls?.includes(item)?"Requires "+kind.toLowerCase()+" icon "+(n?"deletion":"registration")+" scroll ("+item+") in your inventory.":
       form("crest",hidden("guild",g.guild_id)+hidden("character",g.master.id)+hidden("alliance",union)+hidden("expected",n||0)+
       (n?"":'<label>16 × 16 image<input type="file" required name="image" accept="image/png,image/bmp"><canvas width="16" height="16" class="preview"></canvas></label>')+
       `<p>Log out of the game first. This uses one scroll (${item}).</p>`,title)}</article>`;
}
async function guildPage(id){
    const g=await api("guild?id="+Number(id));
    return `<section class="compact"><div class="eyebrow">Guild · Level ${num(g.level)} · ${num(g.points)} GP</div>
       <h1 translate="no">${crest(g)} ${e(g.guild)}</h1>
       ${g.allies.length?`<article class="card"><h2>Union</h2>${g.allies.map(v=>guild(v)+(v.guild_id===g.leader?" · Leader":"")).join(" &nbsp; ")}</article>`:""}
       ${g.master?crestForm(g,false)+(g.leader===g.guild_id&&g.allies.length>1?crestForm(g,true):""):""}
       <article class="card"><h2>Members</h2>${g.members.map(v=>`<div class="line">${face(v)}<strong class="grow">${player(v)}</strong>${v.grade===3?"Master":e(v.title||"")}<span class="badge">Lv. ${v.level}</span></div>`).join("")}</article></section>`;
}
async function home(){
    const {stats:s,topics,ranks,news}=await api("home");
    return `<section class="hero"><bridge-caravan aria-hidden="true"></bridge-caravan><div><div class="eyebrow"><i></i> Welcome to Rusty</div><h1><img src="/community/wordmark.png" alt="RustyRoad"></h1>
    <p>Gather your party, escort a caravan across the desert, or take your chances in Pharaoh’s Tomb.</p>
    <div class="buttons">${user?btn("My characters","#account",true):btn("Create account","#signup",true)}${btn("Visit the forum","#forum")}</div>
    </div></section>${metrics(s)}
    <section class="quick-world">${Object.entries(worldNames).map(([k,title])=>`<a href="#${k}">${emblem(k)}<strong>${title}</strong><span>↗</span></a>`).join("")}</section>${newsFeed(news)}
    <section class="columns"><article class="card"><div class="spread"><h2>Latest discussions</h2>${link("All topics ↗","#forum")}</div>${discussions(topics)}</article>
    <article class="card"><div class="spread"><h2>Top players</h2>${link("Leaderboards ↗","#rankings")}</div>${ranked(ranks)}</article></section>`;
}
const details=pairs=>`<div class="details">${pairs.map(([k,v])=>`<div><small>${e(k)}</small><strong>${v}</strong></div>`).join("")}</div>`;
const stats=()=>worldPage("stats"),events=()=>worldPage("events"),uniques=()=>worldPage("uniques");
const tabs=(choices,active,path)=>`<div class="tabs">${Object.entries(choices).map(([key,value])=>btn(value,"#"+path+"/"+key,active===key)).join("")}</div>`;
async function rankings(kind="level"){
    if(!["level","guilds","jobs","hunters","thieves"].includes(kind))kind="level";
    return heading("Leaderboards","Rusty · Top 50")+tabs({level:"Characters",jobs:"Job levels",hunters:"Hunters",thieves:"Thieves",guilds:"Guilds"},kind,"rankings")+
        `<section class="card">${ranked(await api("ranks?kind="+kind),kind)}</section>`;
}
const pager=(path,p,next)=>`<div class="spread panelgap">${p?btn("← Previous",path+"/"+(p-1)):""}${next?btn("Next →",path+"/"+(p+1)):""}</div>`;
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
    // Reuse the translated column headers when tables stack on narrow screens.
    for(const table of main.querySelectorAll(".auditTable")){
        const headers=table.tHead.rows[0].cells;
        for(const row of table.tBodies[0].rows){
            for(const cell of row.cells)if(cell.colSpan===1)cell.dataset.label=headers[cell.cellIndex].textContent;
        }
    }
    for(const field of main.querySelectorAll("#forumFilter select,#forumFilter [type=checkbox]"))
        field.onchange=()=>forumSubmit(field.form);
    $("forumFilter")?.addEventListener("submit",event=>{
        event.preventDefault();event.stopPropagation();forumSubmit(event.currentTarget);
    });
    $("clearFilter")?.addEventListener("click",()=>forumSubmit(null));
    if(!shell){
        filterBosses();
        $("findBoss")?.addEventListener("input",filterBosses);
        $("bossState")?.addEventListener("change",filterBosses);
        $("world")?.querySelector(".refresh").addEventListener("click",refreshWorld);
    }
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

async function forum(board="all",page=0,filters=""){
    if(!Object.hasOwn(boards,board)||(!user?.admin&&board==="staff"))board="all";page=Number(page)||0;
    const params=new URLSearchParams(filters);
    const search=(params.get("search")||"").trim().slice(0,80);
    const query=new URLSearchParams({board,page,sort:params.get("sort")||"",search,scope:params.get("scope")||"all"});
    if(board==="bugs"&&bugStates.has(params.get("status")))query.set("status",params.get("status"));
    if(params.has("saved")&&user)query.set("saved",savedTopics().join(","));
    const rows=await api("topics?"+query);
    const url=p=>"#forum/"+board+"/"+p+(filters?"/"+params.toString():"");
    const categories={all:"All topics",...Object.fromEntries(Object.entries(boards).filter(([k])=>k!=="staff"||user?.admin))};
    const next=new URLSearchParams(params);
    next.delete("status");
    const switcher=`<div class="tabs">${Object.entries(categories).map(([key,label])=>
        btn(label,"#forum/"+key+(next.size?"/0/"+next.toString():""),key===board)).join("")}</div>`;
    const filtering=search||query.has("status")||query.has("saved")||params.get("sort")==="unanswered";
    const summary=search?`<p role="status" class="match-summary"><strong>Search results</strong> · <bdi>${e(search)}</bdi> · <span>${categories[board]}</span></p>`:"";
    return heading(board==="staff"&&shell?"Staff forum":board==="bugs"?"Bug reports":"Community forum",shell?"Community":"RustyRoad",(!user?.publisher&&board==="news"?"":btn(user?(board==="bugs"?"Report a bug":"New topic"):"Sign in to post",user||board==="bugs"?"#new/"+(board==="all"?"general":board):"#login",true)))+
        moderationBar()+forumFilter(params,board)+switcher+(board==="bugs"?reportGuide():"")+summary+
        `<div class="card">${filtering&&!rows.length?'<p class="empty">No matching discussions. Try another search or reset the filters.</p>':discussions(rows.slice(0,20),search)}</div>
        <div class="spread panelgap">${page?btn("← Previous",url(page-1)):""}${rows.length>20?btn("Next →",url(page+1)):""}</div>`;
}
function editor(board="general"){
    return heading(board==="news"?"Publish news":board==="bugs"?"Report a bug":"New topic","Community forum",link("← Forum","#forum"))+`<section class="card compact">${form("thread",
        `<label>Board<select name="board">${Object.entries(boards).filter(([k])=>k==="news"?user?.publisher:k!=="staff"||user?.admin).map(([k,t])=>`<option value="${k}" ${board===k?"selected":""}>${t}</option>`).join("")}</select></label>`+
        (board==="bugs"?"<p>Include the location, steps, expected result and what happened. Reports are public. Leave out private details.</p>":"")+input("Topic title","title","text",'minlength="3" maxlength="96"')+postBox,"Publish topic")}</section>`;
}
function moderationBar(active=""){
    if(!user?.admin)return "";
    return `<div class="mod-bar" role="group" aria-label="${e(translate("Moderation"))}"><strong>Moderation</strong>
        ${btn("Archive","#moderation/archive",active==="archive")}
        ${btn("Trash","#moderation/trash",active==="trash")}
        ${btn("History",shell?"#history":"/admin#history")}</div>`;
}
function modButton(post,kind,action,label){
    return `<button type="button" class="outline" data-op="moderate" data-action="${action}" data-kind="${kind}"
        data-id="${post.id}" data-revision="${post.revision}">${label}</button>`;
}
async function moderation(bin="archive",page=0){
    if(!user?.admin)throw Error("Administrator required.");
    const trash=bin==="trash";
    bin=trash?"trash":"archive";
    page=Number(page)||0;
    const rows=await api("moderation?bin="+bin+"&page="+page);
    return heading(trash?"Trash":"Archive","Moderation",link("← Forum","#forum"))+moderationBar(bin)+
        `<section class="card"><p>${trash?"Trash is permanently deleted after 72 hours. Restoring an archived post returns it to the archive.":"Archived posts are visible only to admins and kept until restored or moved to trash."}</p>
        ${rows.slice(0,20).map(v=>`<article class="mod-row">
            <small>${e(translate(boards[v.board]))} · ${e(translate(v.kind==="reply"?"Reply":"Topic"))} #${v.id} · ${e(v.author)} · ${when(v.created)}</small>
            <h3 translate="no">${e(v.title)}</h3>
            <details><summary>View content</summary><div class="mod-copy" translate="no">${e(v.body)}</div></details>
            <div class="spread"><small>${trash?e(message("Deletes {0}",when(v.expires))):e(message("Archived {0}",when(v.archived_at)))}
            ${v.kind==="topic"?" · "+num(v.replies)+" "+translate(v.replies===1?"reply":"replies"):""}</small>
            <div class="mod-tools">${v.replies?btn("View discussion","#review/"+v.id):""}${modButton(v,v.kind,"restore",trash&&v.archived_at?"Return to archive":"Restore")}
            ${trash?"":modButton(v,v.kind,"trash","Move to trash")}</div></div>
            ${v.parent_hidden?"<small>The parent topic is archived.</small>":""}</article>`).join("")||'<p class="empty">Nothing here yet.</p>'}</section>`+
        pager("#moderation/"+bin,page,rows.length>20);
}
function modTools(v,kind){
    if(!user?.admin)return "";
    const topic=kind==="topic",op=(action,label)=>modButton(v,kind,action,label);
    const editable=!topic||v.board!=="news"||user.publisher;
    return `<div class="mod-tools">
        ${editable?'<button type="button" class="outline" data-op="editPost" aria-expanded="false">Edit</button>':""}
        ${topic?(v.pinned?op("unpin","Unpin"):op("pin","Pin"))+(v.locked?op("unlock","Unlock"):op("lock","Lock")):""}
        ${op("archive","Archive")}${op("trash","Move to trash")}</div>`+
        (editable?`<div class="mod-editor" hidden>${form("moderate",hidden("action","edit")+hidden("id",v.id)+hidden("kind",kind)+hidden("revision",v.revision)+
        (topic?input("Topic title","title","text",`minlength="3" maxlength="96" value="${e(v.title)}"`):"")+
        `<label>Message<textarea name="body" maxlength="4000" required rows="7">${e(v.body)}</textarea></label>`,"Save changes")}</div>`:"");
}
async function topic(id,page=0,review=false){
    page=Number(page)||0;
    const t=await api("topic?id="+Number(id)+"&page="+page+(review?"&review=1":""));
    const content=(v,kind)=>byAuthor(v,kind,!!user&&!review&&!t.locked)+(review?"":modTools(v,kind));
    const saved=user&&savedTopics().includes(Number(id));
    return `<section class="thread"><div class="spread">${link("← "+boards[t.board],"#forum/"+t.board)}
        ${user&&!review?`<button class="outline" id="saveTopic" data-id="${Number(id)}" aria-pressed="${saved}">${saved?"Unsave topic":"Save topic"}</button>`:""}</div>${moderationBar()}<article class="card panelgap"><h1 class="post">${e(t.title)}${bugBadge(t)}</h1>
        ${!review&&t.board==="bugs"?`<p class="status-help">${bugGuide[t.bug_status||"Open"]}</p>${bugControl(t)}`:""}${content(t,"topic")}
        ${t.replies.slice(0,20).map(r=>`<div class="comment" id="reply-${r.id}">${content(r,"reply")}</div>`).join("")}
        ${pager((review?"#review/":"#topic/")+t.id,page,t.replies.length>20)}
        ${review||t.locked?"This discussion is closed.":user?form("reply",hidden("id",t.id)+postBox,"Add reply"):link("Sign in to reply","#login")}</article></section>`;
}
function auth(page,token){
    const setup=page==="signup",linking=page==="link";
    const options={
        signup:["Create account",emailBox+input("Game login","login","text",'autocomplete="username" pattern="[A-Za-z0-9_]{3,16}"',"3–16 letters, numbers or underscores.")+pass(),"Create account",link("Already playing? Link your game account","#link")],
        link:["Link game account",emailBox+input("Existing game login","login","text",'autocomplete="username"')+pass("password",true),"Link account",link("Sign in with email","#login")],
        login:["Welcome back",emailBox+input("Password","password","password",'autocomplete="current-password"')+'<label class="remember"><input name="remember" type="checkbox"> Remember me for 30 days</label>',"Sign in",`<div class="spread">${link("Create account","#signup")}${mail?link("Forgot password?","#forgot"):""}</div>${link("Link an existing game account","#link")}`],
        forgot:["Recover password",emailBox,"Send reset link",link("Back to sign in","#login")],
        reset:["Reset password",hidden("token",token)+pass(),"Update both passwords",""],
        verify:["Confirm email",hidden("token",token),"Confirm email",""]
    };
    const [title,fields,submit,after]=options[page];
    return `<section class="auth"><aside class="authart"><div><div class="eyebrow">RustyRoad</div><h2>One account. Two ways in.</h2><p>Use your email here and your game login in the client. Both share one password.</p></div></aside>${form(page,
        `<h1>${title}</h1>${setup||linking||page==="reset"?"<p>Your email signs you in here. Your game login and the same password work in the client.</p>":""}${linking?"<p>Use the email on file. If none is set, enter the address you want to link.</p>":""}`+fields,submit,after+(page==="login"&&discord?'<button type="button" class="outline" id="discord-login">Sign in with Discord</button><p>For accounts already linked to Discord. <a href="/community/discord-terms">Terms of Service</a> · <a href="/community/discord-privacy">Discord privacy policy</a></p>':""))}</section>`;
}
function slots(c,ids){
    return ids.map(id=>{const item=c.gear?.find(i=>i.slot===id);
        return item?`<span title="${e(item.name)} +${num(item.plus)}"><img src="/community/item?id=${item.id}" alt="${e(item.name)}">${item.plus?'<b>+'+num(item.plus)+'</b>':''}</span>`:'<span></span>'}).join("");
}
main.addEventListener("error",ev=>{
    if(ev.target.matches(".still")){ev.target.hidden=true;ev.target.nextElementSibling.hidden=false}
},true);
const playerSections=[
    ["account","Characters","M9 4a3.5 3.5 0 1 0 0 7 3.5 3.5 0 1 0 0-7M2 20v-1a6 5 0 0 1 6-5h2a6 5 0 0 1 6 5v1M16 5a3 3 0 0 1 0 6M18 14q4 1 4 6"],
    ["security","Account settings","M12 2 4 5v6q0 7 8 11 8-4 8-11V5zM9 12l2 2 4-5"],
    ["botting","Botting","M12 2v5m0 10v5M2 12h5m10 0h5M4 12a8 8 0 1 0 16 0 8 8 0 1 0-16 0M11 12h2"],
    ["mall","Item Mall","M5 8h14l2 13H3zM9 10V6a3 3 0 0 1 6 0v4"]
];
function playerPage(page,content){
    if(shell||!user||!playerSections.some(([key])=>key===page))return content;
    const links=playerSections.map(([key,label,path])=>
        `<a href="#${key}"${key===page?' aria-current="page"':""}>
        <svg viewBox="0 0 24 24" width="19" height="19" aria-hidden="true"><path d="${path}"/></svg><span>${label}</span></a>`).join("");
    return `<div class="playerWorkspace">
        <aside class="playerSide"><div class="playerIdentity"><small>Account</small><bdi translate="no">${e(user.username)}</bdi></div>
        <div class="playerLinks" role="navigation" aria-label="${e(translate("Account"))}">${links}</div></aside>
        <div class="playerContent">${content}</div></div>`;
}
function characterLinks(chars,route,selected){
    return `<div class="characterLinks">${chars.map(c=>`<a href="#${route}/${Number(c.id)}"${c===selected?' aria-current="true"':""}>
        ${face(c)}<div><bdi translate="no">${e(c.name)}</bdi><small>Lv. ${num(c.level)} · ${e(c.race)}</small></div></a>`).join("")}</div>`;
}
function firstCharacter(){
    return `<div class="card"><h2>Your first character</h2><p>Sign in to Rusty with <strong translate="no">${e(user.username)}</strong> and create a character. Come back here after saving to manage its profile.</p>${btn("Refresh characters",location.hash||"#account")}</div>`;
}
function character(c){
    return `<article class="card character"><div class="spread characterHeading">
    <div><h2 translate="no">${e(c.name)}</h2><span class="badge">Lv. ${num(c.level)}</span></div>${btn("Botting","#botting/"+c.id,true)}</div>
    <p>${e(c.race)} · ${guild(c)||"No guild"}${c.job_level?" · Job Lv. "+num(c.job_level):""}</p>
    <div class="characterSheet"><div class="stage"><div class="equipment">${slots(c,[0,2,1,3,4,5])}</div>
      <div class="figure"><img loading="lazy" class="still" alt="Equipped character" src="/community/look?id=${c.id}"><img class="backup" hidden alt="Portrait" src="/community/portrait?id=${c.model}"></div>
      <div class="equipment">${slots(c,[6,7,9,10,11,12])}</div></div>
    ${details([["Gold",num(c.gold)],["Skill points",num(c.sp)],["HP",num(c.current_hp)],["MP",num(c.current_mp)],["Strength",num(c.strength)],["Intelligence",num(c.intelligence)],["Stat points",num(c.stat_points)],["Experience",num(c.exp)],["Bag slots used",num(c.slots)],["Pets",num(c.pets)]])}
    </div><details><summary>Equipped gear (${c.gear?.length||0})</summary>${(c.gear||[]).map(v=>`<div class="line"><img width="32" height="32" loading="lazy" src="/community/item?id=${v.id}" alt="">${e(v.name)} ${v.plus?"+"+num(v.plus):""}</div>`).join("")||"Nothing equipped."}</details>
    <details><summary>Public profile</summary><p>Your highest-level listed character represents you on the forum. Select a guild name to view its members or manage its icons.</p>${form("profile",hidden("id",c.id)+`<label>Leaderboard motto<input name="motto" value="${e(c.motto)}" maxlength="100" placeholder="Optional public message"></label>
    <label><input name="listed" type="checkbox" ${c.listed?"checked":""}>Show on leaderboards</label>
`,"Save profile")}</details></article>`;
}
async function account(id){
    const chars=await api("characters");
    const selected=chars.find(c=>Number(c.id)===Number(id))||chars[0];
    return heading("My characters","RustyRoad",btn("Saved topics","#forum/all/0/saved=1"))+
        (mail&&!user.verified?`<div class="card spread"><span>Confirm your email to enable recovery.</span><button data-op="resend">Send confirmation</button></div>`:"")+
        (selected?(chars.length>1?characterLinks(chars,"account",selected):"")+character(selected):firstCharacter());
}
async function botting(id){
    if(id)return roadBot.view(Number(id),{api,e,num,btn,translate});
    const chars=await api("characters");
    return heading("Botting","RustyRoad")+(chars.length?
        '<p>Choose a character</p>'+characterLinks(chars,"botting"):firstCharacter());
}
function loginCode(){
    const digits=(label,name,min=6)=>input(label,name,"password",
        `data-digits inputmode="numeric" pattern="[0-9]{${min},8}" minlength="${min}" maxlength="8" autocomplete="off"`);
    const action=user.hasPasscode?
        '<label>Login code<select name="action"><option value="change">Change code</option><option value="disable">Disable code</option></select></label>':
        hidden("action","enable");
    return form("passcode",action+pass("current",true)+(user.hasPasscode?digits("Current code","previous",1):"")+
        '<div data-new-code>'+digits("New code","code")+digits("Confirm new code","confirm")+'</div>',
        user.hasPasscode?"Change code":"Enable code");
}
root.addEventListener("change",ev=>{
    if(!ev.target.matches('form[data-action="passcode"] select'))return;
    const f=ev.target.form,off=ev.target.value==="disable";
    f.querySelector("[data-new-code]").hidden=off;
    for(const field of f.querySelectorAll("[data-new-code] input")){field.disabled=off;field.value=""}
    f.querySelector("button").textContent=translate(off?"Disable code":"Change code");
    f.querySelector(".error").textContent="";
});
function security(){
    return heading("Account settings","RustyRoad")+`<section class="card accountInfo">
    ${details([["Email",e(user.email)],["Game login",e(user.username)],["Email status",user.verified?"Confirmed":mail?"Unconfirmed":"Delivery off"]])}
    ${mail&&!user.verified?'<button data-op="resend">Send confirmation</button>':""}
    ${user.admin?(local?btn("Email delivery","#sender"):'<p>Manage email delivery on the server computer.</p>'):""}
    </section>${preferences()}
    <div class="accountSettings"><div>
    ${discord?`<section class="card"><h2>Discord</h2><p>${discord.linked?"Linked to Discord ID ending in "+e(discord.suffix)+". Use /help in Discord to find the channel for private /stats, /silk and /characters replies.":"Link one Discord account for website sign-in and private game stats. Your game login stays the same."} <a href="/community/discord-terms">Terms of Service</a> · <a href="/community/discord-privacy">Discord privacy policy</a></p>
    ${form(discord.linked?"discord/unlink":"discord/start",hidden("intent","link")+pass("current",true),discord.linked?"Unlink Discord":"Link Discord")}</section>`:""}
    <section class="card"><h2>Change password</h2><p>This changes both logins and signs you out of other browser sessions.</p>
    ${form("password",pass("current",true)+pass(),"Change password")}</section></div>
    <section class="card"><h2>Secondary login code</h2>
    <p><strong>${user.hasPasscode?"Enabled":"Disabled"}</strong> · The official game client asks for this code after your password. Use 6–8 digits. Keep it safe. You need it to change or disable the code.</p>
    ${loginCode()}</section></div>`;
}
async function sender(){
    const s=await api("sender");
    return `<div class="compact">${heading("Email delivery","Local administrator",link("← Account","#security"))}<article class="card">
    <div class="spread"><h2>Brevo Free</h2><span class="badge">${s.enabled?"Enabled":"Off"}</span></div>
    <p>${s.enabled?"Sending as "+e(s.sender)+".":"Email confirmation and recovery stay off until you complete this check."}</p>
    <ol><li><a class="link" target="_blank" rel="noreferrer" href="https://onboarding.brevo.com/account/register">Create a free Brevo account ↗</a> or sign in.</li>
    <li><a class="link" target="_blank" rel="noreferrer" href="https://app.brevo.com/senders">Verify your sender address ↗</a>. Choose a mailbox you’re comfortable showing players.</li>
    <li><a class="link" target="_blank" rel="noreferrer" href="https://app.brevo.com/settings/keys/api">Create a dedicated API key ↗</a>. Paste it only here. Disable link tracking for account messages in Brevo.</li></ol>
    ${form("testSender",input("Verified sender","sender","email",'autocomplete="off"')+input("Brevo API key","key","password",'autocomplete="new-password"',"Stored with Windows protection after confirmation. The key is never displayed again."),"Send test to my account")}
    <p>Enter the code delivered to ${e(user.email)} within 10 minutes.</p>
    ${form("enableSender",input("Setup code","code","text",'maxlength="10" autocomplete="one-time-code"'),"Enable delivery")}
    ${s.enabled?'<button data-op="disable" class="outline">Turn off and remove key</button>':""}</article></div>`;
}
async function render(){
    const n=++sequence;
    let identified=false;
    let [page,a,b,filters]=(location.hash.slice(1)||"home").split("/");
    if(shell){
        main.replaceChildren();
        if(shell.hidden)return;
        main.innerHTML='<p role="status">Loading…</p>';
    }
    try{
        const identity=await api("me");
        if(n!==sequence)return;
        ({user,mail,local,discord}=identity);
        identified=true;
        if(shell){
            if(!user?.admin)throw Error("Administrator sign-in required.");
            document.getElementById("publishNews").hidden=!user.publisher;
            if(page==="new"&&a==="news"&&!user.publisher)throw Error("News publishing permission required.");
        }
        if(!user&&["moderation","review","history","account","botting","security","new","silk","supporters","mall","notices","sender","verify","player","guild"].includes(page))page="login";
        if(user&&["login","signup","link"].includes(page))page="account";
        if(!shell){appearance();access(page);localize($("access"))}
        const tools={moderation,review:(id,page)=>topic(id,page,true),history:activity,silk,supporters,notices,forum,new:editor,topic:(id,page)=>topic(id,page),sender};
        if(shell){
            tools.discord=discordIntegration;
            tools.downloads=downloadSettings;
            tools.drops=async()=>{
                dropAdmin??=await import("/community/drops.js");
                return dropAdmin.page(heading);
            };
        }
        if(shell&&!Object.hasOwn(tools,page))return;
        const handlers=shell?tools:{...tools,botting,mall,downloads,player:profilePage,guild:guildPage,home,stats,events,uniques,rankings,account,security};
        const view=Object.hasOwn(handlers,page)?await handlers[page](a,b,filters):["login","signup","link","forgot","reset","verify"].includes(page)?auth(page,a):await home();
        if(n!==sequence)return;
        main.innerHTML=playerPage(page,view);
        if(shell&&page==="discord")discordAdmin.mount(root);
        if(shell&&page==="drops")dropAdmin.mount(main,{api,e,num,toast});
        if(page==="botting"&&a)roadBot.mount(main);
        if(page==="player")main.querySelector("h1")?.setAttribute("translate","no");
        localize(main);badges();mountCommunity();
        const hit=page==="topic"&&/^reply-[0-9]+$/.test(filters)?$(filters):null;
        if(hit){hit.classList.add("matched-reply");hit.scrollIntoView({block:"center"})}
        else window.scrollTo(0,0);
        if(!shell)document.title=(main.querySelector("h1")?.textContent||"RustyRoad")+" · Rusty";
    }catch(err){
        if(n!==sequence)return;
        const back=shell?link("Back to dashboard","#overview"):page==="botting"&&a?link("Choose a character","#botting"):link("Return home","#home");
        main.innerHTML=playerPage(identified?page:null,`<section class="card"><h2>Couldn’t open this page</h2><p>${e(err.message)}</p>${back}</section>`);
        localize(main);
    }
}
function go(hash){if(location.hash===hash)render();else location.hash=hash}
root.addEventListener("click",async ev=>{
    if(ev.target.id!=="discord-login")return;
    ev.target.disabled=true;
    try{location.assign((await api("discord/start",{intent:"login"})).url)}
    catch(err){toast(err.message);ev.target.disabled=false}
});
root.addEventListener("submit",async ev=>{
    ev.preventDefault();
    const f=ev.target,action=f.dataset.action,b=Object.fromEntries(new FormData(f)),button=f.querySelector("button"),error=f.querySelector(".error");
    if(button.disabled)return;
    button.disabled=true;error.textContent="";
    try{
        if(shell&&action==="download-upload"){
            const saved=await sendRelease(b,button);
            if(f.isConnected){
                await render();
                const row=$("download-"+saved.product);
                if(row){row.open=true;row.scrollIntoView({block:"nearest"})}
            }
            toast(saved.uploaded+" uploaded.");
            return;
        }
        if(shell&&action==="download-settings"){
            const saved=await api(action,{...b,hidden:b.hidden==="true"});
            toast("Download settings saved.");
            if(f.isConnected){
                await render();
                const row=$("download-"+saved.product);
                row?.querySelector("summary")?.focus({preventScroll:true});
                row?.scrollIntoView({block:"nearest"});
            }
            return;
        }
        if(shell&&action==="discord-settings"){
            await discordAdmin.submit(ev.submitter?.value||"check",b,f,{api,toast,render});
            return;
        }
        if(action==="moderate"){
            await api(action,{...b,id:Number(b.id),revision:Number(b.revision)});
            toast("Changes saved.");await render();return;
        }
        if(action==="convert"){
            const units=Number(b.units);
            if(!confirm("Convert "+num(units)+" Premium Silk to "+num(units)+" Normal Silk? This cannot be reversed."))return;
            await api("mall",{op:"convert",request:b.request,units,premium:true});
            toast("Converted "+num(units)+" Premium Silk into Normal Silk.");
            await render();return;
        }
        if(action==="silk"||action==="mall"){
            const premium=b.currency==="premium",amount=Number(b.units),cost=num(amount)+" "+translate(premium?"Premium Silk":"Normal Silk");
            const prompt=b.op==="supporter_rate"?(b.listing&&amount?"Award "+cost+" per UTC month to linked members of "+f.elements.listing.selectedOptions[0].text+" starting with the next sync?":"Save "+cost+" per month with payouts paused?"):
                b.op==="rate"?"Set the hourly reward to "+cost+(Number(b.afk_minutes)?" with a "+b.afk_minutes+" minute AFK timeout?":" with AFK detection off?"):b.op==="grant"?"Give "+cost+" to the account of "+b.target+"?":
                message("Spend {0} on {1} for {2}?",cost,f.closest("article").querySelector("h2").textContent,user.username);
            if(!confirm(prompt))return;
            if(b.op==="rate")b.afk_minutes=Number(b.afk_minutes);
            await api(action,{...b,units:amount,premium,id:Number(b.id),ref:Number(b.ref)});
            toast(action==="mall"?"Purchased. Open the Item Chest in game.":"Silk settings saved.");
            await render();return;
        }
        if(action==="login")b.remember=b.remember==="on";
        if(action==="cover"){
            const canvas=f.querySelector("canvas");
            if(!canvas.dataset.loaded)throw Error("Choose a launcher image first.");
            await api("cover",{crop:cropPixels(canvas)});toast("Launcher image saved.");return render();
        }
        if(action==="notices"){
            const canvas=f.querySelector("canvas");delete b.cover;b.id=Number(b.id);b.clear=!!b.clear;b.visible=!!b.visible;
            if(canvas.dataset.loaded)b.crop=cropPixels(canvas);
            await api(action,b);toast("Notice saved.");go("#notices");return;
        }
        if(action==="profile"){b.id=Number(b.id);b.listed=!!b.listed}
        if(action==="crest"){
            const {guild,character,alliance,expected}=b;
            const pixels=Number(expected)>0?null:await convertIcon(b.image);
            if(!confirm("Use one scroll to "+(pixels?"register":"delete")+" this icon?"))return;
            await api("crest",{guild:Number(guild),character:Number(character),alliance:alliance==="true",expected:Number(expected),pixels});
            toast("Icon updated. One scroll was consumed.");render();return;
        }
        if(action==="reply")b.id=Number(b.id);
        if(action==="link")b.link=true;
        if(action==="testSender"||action==="enableSender"){
            b.action=action==="testSender"?"test":"enable";
            await api("sender",b);toast(b.action==="test"?"Check your inbox for a setup code.":"Delivery enabled. Confirm your own email from Account.");render();return;
        }
        const data=await api(action==="link"?"signup":action,b);
        if(action==="discord/start"){location.assign(data.url);return}
        if(action==="discord/unlink"){toast("Discord unlinked.");await render();return}
        if(action==="passcode"){toast("Login code settings saved.");await render();return}
        if(action==="profile"){toast("Changes saved.");await render();return}
        if(action==="login" && (playerSections.some(([key])=>location.hash.split("/")[0]==="#"+key) || location.hash==="#new/bugs" || location.hash==="#silk" || location.hash==="#supporters" || location.hash==="#sender" || location.hash.startsWith("#verify/")))render();
        else if(action==="thread")go("#topic/"+data.id);
        else if(action==="reply"){toast("Reply posted.");render()}
        else if(action==="forgot"){toast("If this email is confirmed, a reset link will arrive shortly.");go("#login")}
        else if(action==="reset"){toast("Password updated. Sign in again.");location.replace("#login")}
        else if(action==="verify"){toast("Email confirmed.");location.replace("#account")}
        else{if(action!=="login")toast("Changes saved.");go("#account")}
    }catch(err){error.textContent=translate(err.message)}
    finally{
        button.disabled=false;
        for(const node of f.querySelectorAll('input[type="password"]'))
            if(action!=="discord-settings"||node.name==="current")node.value="";
    }
});
root.addEventListener("click",async ev=>{
    const a=ev.target.closest("a");
    if(a?.hash && a.hash===location.hash && a.pathname===location.pathname){ev.preventDefault();render();return}
    const b=ev.target.closest("button[data-op]");if(!b)return;
    const action=b.dataset.op;b.disabled=true;
    try{
        if(action==="clearCover"){
            if(confirm("Remove the standalone image and use notice artwork or news again?")){await api("cover",{remove:true});await render()}
            return;
        }
        if(action==="removeNotice"){if(confirm("Delete this launcher notice and its artwork?")){await api("notices",{id:Number(b.dataset.id),remove:true});go("#notices")}return}
        if(action==="logout"){await api("logout",{});go("#home")}
        else if(action==="resend"){await api("resend",{});toast("Check your inbox. Allow a minute before requesting another message.")}
        else if(action==="disable"){if(confirm("Disable email delivery and remove the Brevo key?")){await api("sender",{action});render()}}
        else if(action==="editPost"){
            const panel=b.parentElement.nextElementSibling;
            panel.hidden=!panel.hidden;
            b.setAttribute("aria-expanded",String(!panel.hidden));
            b.textContent=translate(panel.hidden?"Edit":"Cancel");
            if(!panel.hidden)panel.querySelector("textarea").focus();
        }
        else if(action==="moderate"){
            const {kind,action:op,id,revision}=b.dataset;
            const prompt=op==="trash"?(kind==="topic"?"Move this topic and all replies to trash? They will be permanently deleted in 72 hours.":"Move this reply to trash? It will be permanently deleted in 72 hours."):
                op==="archive"?"Archive this post? Only admins will be able to see it.":op==="restore"?"Restore this post?":"Apply this moderation action?";
            if(!confirm(translate(prompt)))return;
            await api("moderate",{id:Number(id),revision:Number(revision),kind,action:op});
            toast("Changes saved.");
            if(kind==="topic"&&["archive","trash"].includes(op)&&location.hash.startsWith("#topic/"))go("#forum");
            else await render();
        }
    }catch(err){toast(err.message)}finally{b.disabled=false}
});
if(!shell)setInterval(async()=>{
    const current=$("metrics");if(document.hidden||$("world")||!current)return;
    const data=await api("stats").catch(()=>({online:false}));
    if(!current.isConnected)return;
    current.outerHTML=metrics(data);
    localize($("metrics"));
},30000);
if(shell)shell.addEventListener("community-route",render);
else addEventListener("hashchange",render);
addEventListener("pageshow",ev=>{if(ev.persisted){clearAccountView();render()}});
if(!shell)render();

async function convertIcon(file){
    if(!file||!file.size||file.size>65536||!/^image\/(bmp|png|x-ms-bmp)$/.test(file.type))throw Error("Select a 16 × 16 BMP or PNG up to 64 KB.");
    const buf=new DataView(await file.arrayBuffer());
    const bmp=buf.getUint16(0)===0x424d;
    if(buf.byteLength<26 || (bmp?buf.getInt32(18,true)!==16||Math.abs(buf.getInt32(22,true))!==16:
       buf.getUint32(0)!==0x89504e47||buf.getUint32(16)!==16||buf.getUint32(20)!==16))throw Error("Select a 16 × 16 image.");
    const image=await createImageBitmap(file),canvas=document.createElement("canvas");
    const ctx=canvas.getContext("2d");
    ctx.fillStyle="#000";ctx.fillRect(0,0,16,16);ctx.drawImage(image,0,0);image.close();
    const table=await palette(),rgba=ctx.getImageData(0,0,16,16).data;
    return Array.from({length:256},(_,i)=>{
        const j=4*(i^240);let best=Infinity,index=0;
        for(let k=0;k<768;k+=3){
            const d=Math.abs(table[k]-rgba[j])+Math.abs(table[k+1]-rgba[j+1])+Math.abs(table[k+2]-rgba[j+2]);
            if(d<=best){best=d;index=k/3}
        }
        return index;
    });
}
root.addEventListener("change",async ev=>{
    const f=ev.target;
    if(f.name!=="image")return;
    const preview=f.form.querySelector("canvas.preview");
    try{drawBadge(preview,await convertIcon(f.files[0]),await palette())}
    catch(err){preview.width=16;f.value="";toast(err.message)}
});

function downloadProducts(){return {
        RustyRoadBot:["RustyRoadBot","RustyRoad’s official bot for the iSRO client. Extract the ZIP into its own folder and run RustyRoadBot.exe."],
        "RustyRoad-Global":["RustyRoad Global 1.696","Full Windows client with Silkroad.exe and the RustyRoad icon. Extract into a new folder, open Silkroad.exe, let it update and press Start. No separate launcher download needed."],
        "RustyRoad-Launcher":["RustyRoad Launcher","Launcher only for an existing Global 1.696 installation. RustyRoad and localhost share all five game archives."],
        "Rusty-Development-Bridge":["Development Bridge · Admin only","Windows MCP tools for a dedicated local test client. Read START-HERE.txt before pairing. Requires Python and a loopback server."],
        "RustyRoad-Press-Kit":["RustyRoad Press Kit","72 loading screens, ultrawide wallpapers, launcher artwork, icons and the RustyRoad wordmark."],
        "RustyRoad-Launcher-Patcher":["RustyRoad Launcher Patcher","Give the official Global launcher RustyRoad artwork and icons. Connect to RustyRoad or your own server for updates, notices, website links, game login and the F10 Item Mall."],
        "Rusty-Multi-client":["Rusty Multi-client","Extract the launcher beside sro_client.exe in your game folder. See START-HERE.txt for setup."],
        RustyRoad:["RustyRoad","Extract the archive before starting the launcher."]
    };}
async function sendRelease({product,version,revision,archive},button){
    const original=button.textContent;
    const size=archive.size;
    if(!size||size>128*1024*1024||!archive.name.toLowerCase().endsWith(".zip"))throw Error("Choose a ZIP up to 128 MiB.");
    let token="",offset=0;
    try{
        while(offset<size){
            const end=Math.min(size,offset+224*1024);
            button.textContent="Uploading "+Math.floor(offset*100/size)+"%";
            const params=new URLSearchParams({product,version,revision,token,offset,size});
            const response=await fetch("/community/download-upload?"+params,{
                method:"POST",mode:"same-origin",redirect:"error",referrerPolicy:"same-origin",
                body:archive.slice(offset,end,"application/zip"),signal:AbortSignal.timeout(120000)
            });
            const result=await response.json().catch(()=>({}));
            if(!response.ok)throw Error(result.error||"Upload interrupted. Refresh Downloads and try again.");
            if(result.uploaded)return result;
            if(result.next!==end||!result.token)throw Error("Unexpected response. Refresh Downloads.");
            token=result.token;offset=end;
        }
        throw Error("Upload incomplete. Refresh Downloads.");
    }finally{button.textContent=original}
}
async function downloadSettings(){
    const {revision,rows}=await api("download-settings");
    const products=downloadProducts();
    const count=rows.filter(r=>r.active&&r.product!=="Rusty-Development-Bridge").length;
    const row=r=>{
        const [title,description]=products[r.product];
        const admin=r.product==="Rusty-Development-Bridge";
        const version=r.pin||r.choices[0];
        const missing=r.pin&&!r.choices.includes(r.pin);
        const status=r.hidden?"Hidden":r.replaced?"Superseded":missing?"Version missing":!version?"No file":admin?"Admin only":"Published";
        return `<details id="download-${e(r.product)}" class="downloadRow" name="release">
            <summary><span><strong>${e(r.title||title)}</strong><small>${e(version||r.product+"-VERSION.zip")}</small></span>
            <span class="badge ${r.active?"available":""}">${status}</span></summary>
            ${r.replaced?"":`<form data-action="download-upload">
                <strong>Upload a new version</strong>
                <input type="hidden" name="revision" value="${e(revision)}">
                ${r.product==="RustyRoadBot"?`<label>Package<select name="product"><option>RustyRoadBot</option><option>RustyRoadBot-Source</option></select></label>`:
                `<input type="hidden" name="product" value="${e(r.product)}">`}
                <div class="columns"><label>New version<input name="version" required pattern="[0-9]{1,8}([.][0-9]{1,8}){1,3}" placeholder="1.0.2" maxlength="35"></label>
                <label>ZIP archive<input type="file" name="archive" required accept=".zip,application/zip"></label></div>
                <small>Use a new version number and a reviewed ZIP up to 128 MiB. The new release replaces the current selection immediately. Visibility stays the same. Earlier versions remain available for rollback.</small>
                ${r.product==="RustyRoadBot"?"<small>Upload matching source first with the same version number. Source alone does not switch the bot release.</small>":""}
                <div class="spread"><button>Upload ZIP and save</button><span class="error" role="alert"></span></div>
            </form>`}
            <form data-action="download-settings">
                <input type="hidden" name="product" value="${e(r.product)}">
                <input type="hidden" name="revision" value="${e(revision)}">
                ${r.replaced?"<p>The standalone launcher replaces this tool. This entry stays unavailable while a launcher ZIP exists.</p>":""}
                ${admin?"<p>Only signed-in administrators can see or download this tool.</p>":""}
                ${r.product==="RustyRoadBot"?`<p>Matching source for the saved selection · ${e(r.pairedSource||"No matching ZIP found")}. The source follows the bot version automatically.</p>`:""}
                <div class="columns">
                <label>Visibility<select name="hidden">
                    <option value="false">${admin?"Administrators only":"Show when available"}</option>
                    <option value="true" ${r.hidden?"selected":""}>Hidden · block direct downloads</option>
                </select></label>
                <label>Release<select name="pin">
                    <option value="">Latest available automatically</option>
                    ${missing?`<option selected value="${e(r.pin)}">Missing · ${e(r.pin)}</option>`:""}
                    ${r.choices.map(name=>`<option ${r.pin===name?"selected":""} value="${e(name)}">${e(name)}</option>`).join("")}
                </select></label></div>
                <label>Display title<input name="title" maxlength="80" value="${e(r.title)}" placeholder="${e(title)}"></label>
                <label>Description<textarea name="description" rows="3" maxlength="800" placeholder="${e(description)}">${e(r.description)}</textarea></label>
                <small>Leave text blank to use the defaults. Installation notes, credits and checksums stay in place.</small>
                <div class="spread"><button>Save changes</button><span class="error" role="alert"></span></div>
            </form>
        </details>`;
    };
    const open='<a class="btn outline" target="_blank" rel="noopener" href="/#downloads">View public page ↗</a>';
    return heading("Downloads","Community",open)+`<section class="card downloadManager">
        <div class="spread"><h2>Release library</h2><span class="badge">${count} public</span></div>
        <p>Choose a product to change its listing or roll back to an earlier ZIP. Saving updates the website immediately.</p>
        <details class="auditGuide"><summary>How to stage a release</summary>
        <p>Place the reviewed ZIP in the protected server profile’s downloads folder, then refresh this page. Use the product prefix and a numeric version, for example RustyRoad-Launcher-3.1.0.zip. To review before publication, hide the product or pin its current version first.</p>
        <p>Keep the matching RustyRoadBot-Source ZIP alongside each bot release. Hiding a listing leaves the files on disk.</p></details>
        ${rows.map(row).join("")}</section>`;
}
async function downloads(){
    const files=await api("downloads");
    const botSource=files.find(f=>f.product==="RustyRoadBot-Source");
    const products=downloadProducts();
    function size(bytes){
        const scale=Math.min(3,Math.floor(Math.log2(Math.max(1,bytes))/10));
        return (bytes/1024**scale).toLocaleString(locale,{maximumFractionDigits:1})+" "+["B","KiB","MiB","GiB"][scale];
    }
    function release(f){
        const full=f.product==="RustyRoad-Global";
        const patcher=f.product==="RustyRoad-Launcher-Patcher";
        const version=/^(?:RustyRoad-Launcher(?:-Patcher)?|Rusty-Development-Bridge|RustyRoadBot)-(\d+\.\d+\.\d+)\.zip$/i.exec(f.name)?.[1];
        return `<article class="card release${full?" fullClient":""}"><div class="spread">
        <div>${full?'<div class="eyebrow">Full client</div>':""}<h2>${e(f.title||products[f.product][0])}${version?" "+e(version):""}</h2><small><bdi>${e(f.name)}</bdi> · <bdi>${size(f.size)}</bdi></small></div>
        <a class="btn" href="/community/download?file=${encodeURIComponent(f.name)}" download>${patcher?"Download patcher":"Download ZIP"} ↓</a></div>
        <p>${e(f.description||products[f.product][1])}</p>
        ${f.product==="RustyRoadBot"?`<p><span>RustyRoadBot is a fork of</span> <a class="link" href="https://github.com/Silkroad-Developer-Community/OasisBot" target="_blank" rel="noopener noreferrer">OasisBot ↗</a>. <span>Originally developed by Niklas Gödde (ngoedde) and Mahmut YILDIRIM (SDClowen).</span> <span>The Silkroad Developer Community maintains OasisBot.</span></p>
        <p><small>AGPL-3.0 · <a class="link" href="https://github.com/Coldsac/RustyRoadBot" target="_blank" rel="noopener noreferrer">RustyRoadBot source on GitHub ↗</a>${botSource?` · <a class="link" href="/community/download?file=${encodeURIComponent(botSource.name)}" download>Download matching source ZIP ↓</a>`:""}</small></p>`:""}
        ${f.product==="RustyRoad-Launcher"&&Number(version?.split(".")[0])>=3?`<ol>
            <li>Start with a clean install of SilkroadOnlineGlobal_Official_v1_657.exe.</li>
            <li>Update to Global 1.696 with the original Silkroad.exe and close it. If unavailable, use the full client ZIP above.</li>
            <li>Rename the updated original Silkroad.exe to RustyRoad-StockLauncher.bak. If you already have this backup, keep it and save the current launcher separately.</li>
            <li>Extract beside sro_client.exe. Open Silkroad.exe, wait for RustyRoad to update and press Start.</li>
            <li>Use Start another client for extra windows. Localhost applies to the next window only and shares your graphics settings.</li>
        </ol><p><small>Unsigned Windows launcher. It updates the files in this folder. Keep a separate original if you play elsewhere.</small></p>`:""}
        ${f.product==="RustyRoad-Global"?`<p>Use Start another client for extra windows. Localhost applies to the next window only and shares your graphics settings.</p><p><small>Unsigned Windows launcher. It updates the files in this folder. Keep a separate original if you play elsewhere.</small></p>`:""}
        ${patcher&&version==="1.4.0"?`<p>F10 signs you in with your current game character. No website code is needed.</p>`:""}
        ${patcher&&version==="1.3.0"?`<p>The button below the minimap now opens Bug reports instead of Facebook. External links open in your default browser. Reapply once to upgrade.</p>`:""}
        ${patcher&&version==="1.2.1"?`<p><strong>Upgrading from 1.2.0?</strong> This release fixes the “Please Execute the Silkroad.exe” error when you press Start. Replace the old patcher and apply once. You can skip Restore and keep your server address.</p>`:""}
        ${patcher?`<p>Close the game and launcher. Extract the ZIP beside <strong>Silkroad.exe</strong>, run the patcher and select <strong>Apply patch</strong>. For RustyRoad, keep the default settings. Open <strong>Silkroad.exe</strong> to update and play.</p>
        <p><small>${["1.3.0","1.4.0"].includes(version)?"Keep the backups for Restore. The patcher is unsigned. Applying it invalidates the publisher signatures on Silkroad.exe and sro_client.exe.":"Keep the backups for Restore. The patcher and patched launcher are unsigned."}</small></p>`:""}
        <details><summary>SHA-256</summary><small>${num(f.size)} bytes</small><code dir="ltr">${e(f.hash)}</code></details></article>`;
    }
    const group=(label,items)=>items.length?`<section class="releases"><h2>${e(label)}</h2><div>${items.map(release).join("")}</div></section>`:"";
    const launchers=["RustyRoad-Launcher","RustyRoad-Launcher-Patcher"];
    const visible=files.filter(f=>Object.hasOwn(products,f.product));
    return heading("Downloads","RustyRoad · Windows")+
        visible.filter(f=>f.product==="RustyRoad-Global").map(release).join("")+
        group("Existing installations",visible.filter(f=>launchers.includes(f.product)))+
        group("Tools and artwork",visible.filter(f=>!launchers.includes(f.product)&&f.product!=="RustyRoad-Global"&&f.product!=="RustyRoad"))+
        visible.filter(f=>f.product==="RustyRoad").map(release).join("")+
        (visible.length?"":'<p class="card">No downloads are available right now. Please check back later.</p>');
}

function loadCrop(canvas,image){
    let x=(400-image.width)/2,y=(300-image.height)/2,drag;
    const ctx=canvas.getContext("2d");
    function draw(){
        x=Math.min(0,Math.max(400-image.width,x));y=Math.min(0,Math.max(300-image.height,y));
        ctx.fillStyle="black";ctx.fillRect(0,0,400,300);
        ctx.drawImage(image,Math.round(x),Math.round(y));canvas.dataset.loaded="yes";
    }
    draw();
    canvas.onpointerdown=ev=>{canvas.setPointerCapture(ev.pointerId);drag={x:ev.clientX,y:ev.clientY}};
    canvas.onlostpointercapture=()=>drag=null;
    canvas.onpointermove=ev=>{
        if(!drag)return;
        x+=(ev.clientX-drag.x)*400/canvas.clientWidth;y+=(ev.clientY-drag.y)*300/canvas.clientHeight;
        drag={x:ev.clientX,y:ev.clientY};draw();
    };
    canvas.onkeydown=ev=>{
        const d={ArrowUp:[0,-1],ArrowDown:[0,1],ArrowLeft:[-1,0],ArrowRight:[1,0]}[ev.key];
        if(d){ev.preventDefault();x+=d[0]*(ev.shiftKey?10:1);y+=d[1]*(ev.shiftKey?10:1);draw()}
    };
}
function cropPixels(canvas){
    const data=canvas.getContext("2d").getImageData(0,0,400,300).data;
    let s="";for(let i=0;i<data.length;i+=8192)s+=String.fromCharCode(...data.subarray(i,i+8192));
    return btoa(s);
}
async function notices(id){
    const cover=await api("cover");
    const list=await api("notices"),a=list.find(v=>v.id===Number(id))||{id:0,visible:true};
    return heading("Launcher notices","Administration",shell?"":btn("Admin portal","/admin"))+`
      <article class="card"><div class="spread"><h2>Launcher image</h2>${link("Preview panel","/community/launcher")}</div>
      <p>Publish an image without posting a notice. This image takes priority over notice artwork until you remove it.</p>
      <div class="columns"><div>${form("cover",'<label>PNG or JPEG · minimum 400 × 300<input name="cover" type="file" required accept="image/png,image/jpeg"></label><small>Drag or use the arrow keys to crop.</small><canvas hidden class="crop" width="400" height="300" tabindex="0" aria-label="Crop launcher image"></canvas>',"Save launcher image")}</div>
      <div>${cover.active?'<img class="crop" alt="Current launcher image" src="/community/launcher-image?v='+Date.now()+'"><button class="quiet" data-op="clearCover">Remove image</button>':'<small>Using notice artwork or the latest news.</small>'}</div></div></article>
      <div class="columns"><article class="card">
      <h2>${a.id?"Edit notice":"New notice"}</h2>
      ${form("notices",hidden("id",a.id)+
      '<label>Category<select name="category">'+["Notice","Updates","Event"].map(k=>'<option '+(a.category===k?"selected":"")+'>'+k+'</option>').join("")+'</select></label>'+
      '<label>Title<input name="title" required maxlength="90" value="'+e(a.title)+'"></label>'+
      '<label>Message<textarea name="body" rows="6" required maxlength="2000">'+e(a.body)+'</textarea></label>'+
      '<label><input type="checkbox" name="visible" '+(a.visible?"checked":"")+'> Show in launcher notices</label>'+
      '<label>Panel art · optional PNG or JPEG<input type="file" accept="image/jpeg,image/png" name="cover"></label>'+
      '<small>Minimum 400 × 300 pixels. Drag the image or use the arrow keys to crop. Used when there is no standalone image.</small>'+
      (a.art?'<img class="crop" alt="Current panel" src="/community/notice-art?id='+a.id+'"><label><input type="checkbox" name="clear"> Remove current image</label>':'')+
      '<canvas hidden class="crop" width="400" height="300" tabindex="0" aria-label="Drag artwork to crop"></canvas>',"Save notice")}
      </article><article class="card"><div class="spread"><h2>Notices</h2>${btn("New notice","#notices")}</div>
      ${list.map(n=>`<div class="line"><div class="grow">${link(n.title,"#notices/"+n.id)}<small>${n.visible?"Visible":"Hidden"} · ${when(n.date)}</small></div>
      <button class="outline" data-op="removeNotice" data-id="${n.id}">Delete</button></div>`).join("")}
      <p class="panelgap">${link("Preview image panel","/community/launcher")}</p></article></div>`;
}
root.addEventListener("change",async ev=>{
    const f=ev.target;
    if(f.name!=="cover")return;
    const canvas=f.form.querySelector("canvas"),file=f.files[0],save=f.form.querySelector("button");
    canvas.hidden=true;delete canvas.dataset.loaded;
    if(!file)return;
    save.disabled=true;
    try{
        if(file.size>12*1024*1024||!["image/png","image/jpeg"].includes(file.type))throw Error("Select a PNG or JPEG up to 12 MB.");
        const img=await createImageBitmap(file);
        if(f.files[0]!==file){img.close();return}
        if(img.width<400||img.height<300){img.close();throw Error("Image must be at least 400 × 300 pixels.")}
        canvas.hidden=false;loadCrop(canvas,img);
    }catch(err){f.value="";toast(err.message)}finally{save.disabled=false}
});

let discordAdmin,dropAdmin;
async function discordIntegration(tab){
    discordAdmin??=await import("/community/discord-admin.js");
    return discordAdmin.page(tab,{api,heading,btn,e,hidden,pass,rewards:()=>membership(true)});
}
function supporters(){return membership(false)}
async function membership(edit){
    const w=await api("supporters");
    const tier=id=>w.tiers.find(t=>t.id===id);
    const selected=tier(w.listing);
    const status=!w.observed?"Discord sync is unavailable. Rewards wait for a fresh member list.":
        !w.tiers.length?"No Discord subscription tiers found. Once Discord approves a Supporter tier, refresh this page and select the tier here.":
        w.listing&&!selected?"The saved tier is unavailable. Rewards are paused.":
        selected&&w.units?"Active · "+num(w.units)+" Premium Silk per month for "+e(selected.name):"Rewards paused";
    const choice=(id,label)=>`<option value="${e(id)}"${id===w.listing?" selected":""}>${e(label)}</option>`;
    const settings=edit?form("silk",hidden("op","supporter_rate")+hidden("request",crypto.randomUUID())+hidden("currency","premium")+
        '<label>Discord subscription tier<select name="listing">'+choice("","None · Pause rewards")+
        (w.listing&&!selected?choice(w.listing,"Unavailable · "+w.listing):"")+
        w.tiers.map(t=>choice(t.id,t.name+" · "+t.id)).join("")+'</select></label>'+
        input("Premium Silk per month","units","number",'min="0" max="1000000" step="1" value="'+w.units+'"'),
        "Save monthly reward"):"";
    const row=m=>{
        const result=m.credited_at?(m.current_account?num(m.units)+" Premium Silk · "+when(m.credited_at):"Already credited before relinking"):
            !m.subscriptions.includes(w.listing)?"No reward for this tier":!w.units?"Paused":!m.username?"Link required":"Awaiting credit";
        return `<tr><td><bdi translate="no">@${e(m.name)}</bdi><br><small>${e(m.id)}</small></td>
            <td>${m.subscriptions.map(id=>e(tier(id)?.name??id)).join(", ")}</td>
            <td><bdi translate="no">${e(m.username||"Unlinked")}</bdi></td><td>${result}</td></tr>`;
    };
    if(edit)return `
        <div class="columns"><article class="card"><h2>Monthly reward</h2>${settings}</article>
        <article class="card"><h2>Discord membership</h2><p><strong>${status}</strong></p>
        <p>Only Discord subscription roles count. Choose the paid Supporter tier. Discord handles billing.</p>
        <p>Linked accounts receive one credit per UTC calendar month on the next successful sync. Changing the amount leaves existing credits alone. Set zero to pause.</p>
        ${btn("Setup guide","#discord/guide")}
        </article></div>`;
    return heading("Supporters","Administration",shell?btn("View history","#history"):btn("Admin portal","/admin"))+`
        <article class="card"><div class="spread"><strong>${status}</strong>
        ${btn("Manage monthly reward",shell?"#discord/rewards":"/admin#discord/rewards")}</div></article>
        <article class="card panelgap"><div class="spread"><h2>Current subscribers${w.observed?" · "+num(w.members.length):""}</h2>${btn("Refresh","#supporters")}</div>
        <p>${w.observed?"Discord checked "+when(w.observed)+" · Syncs every minute.":"Waiting for Discord."}</p>
        <div class="auditScroll"><table class="auditTable"><thead><tr><th>Discord</th><th>Tier</th><th>Game account</th><th>This month</th></tr></thead>
        <tbody>${w.members.map(row).join("")||'<tr><td colspan="4">'+(w.observed?"No current subscribers.":"Subscriber list unavailable.")+'</td></tr>'}</tbody></table></div></article>`;
}
function silkCurrency(premium){
    return '<label>Currency<select name="currency"><option value="normal">Normal Silk</option><option value="premium"'+
        (premium?" selected":"")+'>Premium Silk</option></select></label>';
}
async function silk(){
    const w=await api("silk");
    const amt=(label,min,init="")=>input(label,"units","number",'min="'+min+'" max="1000000" step="1" value="'+init+'"');
    return heading("Silk management","Administration",shell?btn("View history","#history"):btn("Admin portal","/admin"))+`<div class="columns">
    <article class="card"><h2>Grant Silk</h2><p>The balance belongs to every character on this account.</p>
    ${form("silk",hidden("op","grant")+hidden("request",crypto.randomUUID())+
    input("Exact character name","target","text",'maxlength="40" autocomplete="off"')+
    silkCurrency(false)+
    amt("Amount",1),"Review grant")}</article>
    <article class="card"><h2>Online rewards</h2><p>Accounts earn Silk every 60 active minutes.</p>
    ${form("silk",hidden("op","rate")+hidden("request",crypto.randomUUID())+silkCurrency(w.hourly_premium)+amt("Silk per hour",0,w.hourly)+
    input("AFK timeout (minutes)","afk_minutes","number",'required min="0" max="1440" step="1" value="'+w.afk_minutes+'"'),"Save hourly rate")}
    <p><small>Set the hourly rate to zero to pause hourly rewards. Inactivity pauses progress without disconnecting players or closing stalls. A timeout of zero disables AFK detection.</small></p>
    <p>${link("Manage monthly Supporter rewards",shell?"#discord/rewards":"/admin#discord/rewards")}</p></article></div>`;
}
function silkExchange(w){
    const max=Math.min(w.premium,2147483647-w.normal);
    return `<details class="silkExchange"><summary>Convert Premium Silk → Normal Silk</summary>
        <p>1 Premium Silk gives you 1 Normal Silk on this account. This exchange is permanent.</p>
        ${max>0?form("convert",hidden("request",crypto.randomUUID())+
            input("Premium Silk to convert","units","number",`id="convertUnits" min="1" max="${max}" step="1" value="1" data-normal="${w.normal}" data-premium="${w.premium}"`)+
            `<output id="convertPreview" for="convertUnits">${exchangePreview(w,1)}</output>`,"Review exchange"):
            `<p>${w.premium?"Normal Silk balance limit reached.":"You have no Premium Silk to convert."}</p>`}</details>`;
}
function exchangePreview(w,units){
    return "After exchange · "+num(Number(w.premium)-units)+" Premium Silk · "+num(Number(w.normal)+units)+" Normal Silk";
}
async function mall(currency="normal",category="all"){
    const w=await api("mall");
    const premium=currency==="premium",kind=premium?"Premium":"Normal";
    const offers=w.offers.filter(o=>o.premium===premium);
    const categories=[...new Set(offers.map(o=>o.tab))];
    const label=key=>offers.find(o=>o.tab===key)?.category||key;
    const href="#mall/"+(premium?"premium":"normal")+"/";
    const tab=categories.includes(category)?category:"all";
    return heading("Item Mall","Account shop",user.admin?btn("Manage Silk","/admin#silk"):"")+`
    <section class="card mallSummary"><div class="spread"><div class="buttons">
    ${btn(num(w.normal)+" "+translate("Normal Silk"),"#mall/normal",!premium)}${btn(num(w.premium)+" "+translate("Premium Silk"),"#mall/premium",premium)}</div>
    <small>${w.hourly?num(w.hourly)+" "+translate(w.hourly_premium?"Premium Silk / hour":"Normal Silk / hour")+" · "+Math.floor(w.seconds/60)+" "+translate("of 60 minutes")+(w.afk_minutes?" · AFK after "+w.afk_minutes+" min":""):"Hourly rewards paused"}</small></div>
    <div class="buttons">${btn("Magic Lamp · Buy a Cleaner for 10 Premium Silk","/genie")}<small>Each wish costs one Cleaner.</small></div>
    ${silkExchange(w)}
    <details><summary>How to collect purchases</summary>
    <p>Purchases go to your account’s Item Chest in game. Reopen the chest to collect them.</p>
    <p>F10 signs you in with your current game character. No website code is needed.</p></details>
    <div class="spread"><label class="grow">Browse ${kind} Silk<select id="shopTab"><option value="${href}all">All categories</option>
    ${categories.map(t=>'<option value="'+e(href+t)+'" '+(tab===t?'selected':'')+'>'+e(label(t))+'</option>').join("")}</select></label>
    <label class="grow">Search within category<input id="shopFilter" type="search" placeholder="Item name or code"></label></div></section>
    <div class="shopGrid">${offers.filter(o=>tab==="all"||o.tab===tab).map(o=>`<article class="card" data-product="${e(o.title+" "+o.code)}">
    <small>${e(o.category)}</small><h2>${o.icon?'<img loading="lazy" alt="" width="32" height="32" src="/community/mall-icon?id='+o.id+'"> ':""}${e(o.title)}${o.amount>1?" × "+num(o.amount):""}</h2>
    <small>${e(o.tooltip)}</small>
    ${form("mall",hidden("op","purchase")+hidden("request",crypto.randomUUID())+hidden("id",o.id)+hidden("ref",o.ref)+
      hidden("currency",premium?"premium":"normal")+hidden("units",o.price),num(o.price)+" "+translate(kind+" Silk"))}</article>`).join("")||'<p>No active offers.</p>'}</div>
    <p id="shopEmpty" role="status" hidden>No matching items.</p>`;
}
root.addEventListener("change",ev=>{if(ev.target.id==="shopTab")go(ev.target.value)});
root.addEventListener("input",ev=>{
    if(ev.target.matches("input[data-digits]"))ev.target.value=ev.target.value.replace(/[^0-9]/g,"");
    if(ev.target.id==="convertUnits"){
        $("convertPreview").textContent=ev.target.validity.valid?exchangePreview(ev.target.dataset,ev.target.valueAsNumber):"Enter a whole amount from 1 to "+num(ev.target.max)+".";
    }
    if(ev.target.id!=="shopFilter")return;
    const term=ev.target.value.trim().toLowerCase();
    const cards=main.querySelectorAll("[data-product]");
    for(const card of cards)card.hidden=!card.dataset.product.toLowerCase().includes(term);
    $("shopEmpty").hidden=!cards.length||!!main.querySelector("[data-product]:not([hidden])");
});

async function activity(filter="all",number="1"){
    const large=filter==="large",gm=filter==="gm",page=Math.max(1,Number(number)||1);
    const {entries,more}=await api("history?large="+Number(large)+"&gm="+Number(gm)+"&page="+page);
    const row=r=>{
        const changes=[];
        function delta(label,a,b){
            if(a==null||b==null||a===b)return;
            const diff=BigInt(b)-BigInt(a);
            changes.push(`<span>${label}</span> <bdi>${num(a)} → ${num(b)} (${diff>0?"+":""}${num(diff)})</bdi>`);
        }
        delta("Gold",r.old_gold,r.new_gold);
        delta("Level",r.old_level,r.new_level);
        delta("Skill points",r.old_sp,r.new_sp);
        if(r.item_id!=null)changes.push("+"+num(r.quantity)+" × "+e(Number(r.item_id)===35024?"Specialty Goods Box · Trader pouch":r.item)+" (#"+num(r.item_id)+")");
        if(r.silk!=null)changes.push((["Hourly Silk rate","Supporter Silk rate"].includes(r.kind)?"":"+")+num(r.silk));
        return `<tr${r.flagged?' class="review"':""}><td>${r.flagged?'<strong>Review</strong><br>':""}${when(r.at_time)}</td>
          <td><bdi>${e(r.operator_name||translate("Not recorded"))}</bdi></td><td><bdi>${e(r.subject||"—")}</bdi></td>
          <td><strong>${e(r.kind)}</strong><div>${changes.join("<br>")}</div></td></tr>`;
    };
    const go=n=>"#history/"+(large?"large":gm?"gm":"all")+"/"+n;
    return heading("Admin history","Administration",shell?"":btn("Admin portal","/admin"))+
      tabs({all:"All activity",gm:"GM commands",large:"Flagged changes"},large?"large":gm?"gm":"all","history")+
      `<article class="card"><details class="auditGuide"><summary>What gets flagged?</summary><p>Review changes of 10 million gold, 10,000 SP, 10 levels, 100 items or 1,000 Silk and above. Every hourly or monthly rate change is flagged.</p>
      <p>GM commands show the account and character. Queued means the game accepted the request. Delivery is not confirmed. Rejected grants, spawns of 10 or more monsters, equipment at +10 or above and grants of 100 or more stat points are also flagged.</p>
      </details><small>Older character receipts may have no recorded operator. Times are local.</small>
      <div class="auditScroll"><table class="auditTable"><thead><tr><th>Time</th><th>Operator</th><th>Target or details</th><th>Action and result</th></tr></thead>
      <tbody>${entries.map(row).join("")||'<tr><td colspan="4">No activity yet.</td></tr>'}</tbody></table></div>
      <div class="buttons"><small><span>Page</span> ${num(page)}</small>${page>1?btn("Previous",go(page-1)):""}${more?btn("Next",go(page+1)):""}</div></article>`;
}
