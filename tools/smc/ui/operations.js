// Loaded after local.js. API calls reuse the authenticated console session.
(()=>{
    const node=(tag,content,cls)=>{
        const el=document.createElement(tag);
        if(content!=null)el.textContent=content;
        if(cls)el.className=cls;
        return el;
    };
    const format=(value,precision=0)=>Number.isFinite(value)?value.toLocaleString("en-US",{maximumFractionDigits:precision}):"—";
    const percent=n=>Number.isFinite(n)?format(n,1)+"%":"—";
    function bytes(n){
        if(!Number.isFinite(n))return "—";
        let i=0;
        while(n>=1024&&i<4){n/=1024;i++}
        return format(n,1)+" "+["B","KiB","MiB","GiB","TiB"][i];
    }
    const rate=n=>Number.isFinite(n)?bytes(n)+"/s":"Sampling…";
    const age=s=>!Number.isFinite(s)?"—":s<60?"<1m":(s>=86400?Math.floor(s/86400)+"d ":"")+Math.floor(s%86400/3600)+"h "+Math.floor(s%3600/60)+"m";
    let samples=[];
    function meter(label,value,detail,key,scale){
        const box=node("div"),svg=document.createElementNS("http://www.w3.org/2000/svg","svg");
        svg.setAttribute("viewBox","0 0 240 52");
        svg.setAttribute("preserveAspectRatio","none");
        svg.setAttribute("aria-hidden","true");
        const values=samples.map(s=>s[key]),max=scale||Math.max(1,...values.filter(Number.isFinite));
        let path="",gap=true;
        values.forEach((v,i)=>{
            if(!Number.isFinite(v)){gap=true;return}
            const x=240-(values.length-1-i)*4;
            path+=(gap?"M":"L")+x+" "+(49-46*Math.min(1,v/max)).toFixed(2);
            gap=false;
        });
        const stroke=document.createElementNS(svg.namespaceURI,"path");
        stroke.setAttribute("d",path);
        svg.append(stroke);
        box.append(node("span",label),node("strong",value),node("span",detail),svg);
        return box;
    }
    function currency(data){
        const graph=$("currencyTrend");
        if(!graph)return;
        const ctx=graph.getContext("2d");
        ctx.clearRect(0,0,960,112);
        const rows=data?.series, last=rows?.at(-1);
        if(!last){
            text("currencyValue","Awaiting community portal samples");
            text("currencyStatus",data?.failed?"Could not read the local gold history.":"");
            return;
        }
        const values=rows.map(p=>Number(p.total)), low=Math.min(...values), high=Math.max(...values);
        const span=Math.max(1,last.at-rows[0].at);
        ctx.lineWidth=3;
        ctx.strokeStyle="#ffca58";
        ctx.beginPath();
        rows.forEach((p,i)=>{
            const x=3+954*(p.at-rows[0].at)/span;
            const y=high===low?56:106-100*(values[i]-low)/(high-low);
            if(!i||p.at-rows[i-1].at>1200000)ctx.moveTo(x,y);
            else ctx.lineTo(x,y);
        });
        ctx.stroke();
        text("currencyValue",BigInt(last.total).toLocaleString()+" gold · "+last.count+" characters · "+
            (data.change==null?"Waiting for one hour of data":data.change+"% in the last hour"));
        text("currencyStatus",(data.stale?"Sample overdue. ":data.review?"Review recommended. Gold rose at least 5% with no net change in character count. ":"")+
            new Date(rows[0].at).toLocaleString()+" – "+new Date(last.at).toLocaleString());
    }
    function health(data){
        currency(data.economy);
        if(samples.at(-1)?.at!==data.at){
            if(data.at-samples.at(-1)?.at>20000)samples=[];
            samples.push({...data,memory:100*data.used/data.ram,storage:data.disk?100*(1-data.disk.free/data.disk.total):null});
            samples=samples.slice(-61);
        }
        const last=samples.at(-1);
        const alerts=[];
        if(!data.accepting)alerts.push("Check login readiness");
        if(data.cpu>=90)alerts.push("High CPU");
        if(last.memory>=90)alerts.push("High RAM use");
        if(last.storage>=90)alerts.push("Low disk space");
        if(data.services.some(s=>["Unknown","Degraded","Offline"].includes(s.state)))alerts.push("Check services");
        const state=$("healthState");
        state.className=alerts.length?"error":"live";
        state.textContent=(alerts.join(" · ")||"Accepting logins")+" · "+new Date(data.at).toLocaleTimeString();
        $("healthMetrics").replaceChildren(
            meter("Processor",data.cpu==null?"Sampling…":percent(data.cpu),"Host CPU · last 5 min","cpu",100),
            meter("Memory",percent(last.memory),bytes(data.used)+" of "+bytes(data.ram),"memory",100),
            meter("Inbound",rate(data.rx),"Host network","rx"),
            meter("Outbound",rate(data.tx),"Host network","tx"),
            meter("Server drive",data.disk?bytes(data.disk.free):"—","Free of "+bytes(data.disk?.total),"storage",100)
        );
        text("hostUptime","Host uptime · "+age(data.uptime));
        text("healthPresence",format(data.sessions)+" sessions   ·   "+format(data.offline)+" offline hunters   ·   "+format(data.pending)+" pending logins   ·   "+format(data.regions)+" regions");
        $("serviceList").replaceChildren(...data.services.map(s=>{
            const tr=node("tr");
            const ok=["Listening","Healthy","Accepting logins"].includes(s.state);
            tr.append(node("th",s.name),node("td",s.state,ok?"live":"error"),node("td",percent(s.cpu)),node("td",bytes(s.mem)),node("td",age(s.age)));
            return tr;
        }));
    }

    let plan,selected=0,report,modified=false,saving=false;
    const days=["Mon","Tue","Wed","Thu","Fri","Sat","Sun"];
    const clock=n=>[Math.floor(n/60),n%60].map(v=>String(v).padStart(2,"0")).join(":");
    function nextOpening(p){
        const parts=new Intl.DateTimeFormat("en-US",{timeZone:"America/Chicago",weekday:"short",hour:"2-digit",minute:"2-digit",hourCycle:"h23"}).formatToParts();
        const {weekday,hour,minute}=Object.fromEntries(parts.map(({type,value})=>[type,value]));
        const today=days.indexOf(weekday);
        for(let d=0;d<=7;d++){
            const day=(today+d)%7;
            if(!(p.days&(1<<day)))continue;
            for(let r=0;r<p.runs;r++){
                const time=p.start+p.every*r;
                if(d>0||time>=Number(hour)*60+Number(minute))
                    return "Next · "+days[day]+" "+clock(time);
            }
        }
        return "No scheduled window";
    }
    function status(){
        if(!plan)return;
        const pending=report?.revision!==plan.revision;
        text("arenaState",!report?"Agent report unavailable":report.invalid?"Schedule rejected by game agent":pending?"Waiting for agent":"Agent synced · "+new Date(report.at).toLocaleTimeString());
        text("fortressWindow",!report?"Awaiting server status":report.fortress||"No upcoming war reported");
        const history=$("arenaHistory");
        if(history){
            const entries=(report?.recent||[]).filter(m=>m.mode===plan.modes[selected].id);
            history.replaceChildren(...entries.map(({at,level,totals:[won,drew,lost]})=>{
                const row=document.createElement("div");
                const result=won+drew+lost===0?"Abandoned · no finishers":won+" won · "+drew+" drew · "+lost+" lost";
                row.textContent=new Date(at).toLocaleString()+" · Avg. Lv "+level+" · "+result;
                return row;
            }));
            if(!entries.length)history.textContent=report?"No recent results for this event.":"Awaiting server report.";
        }
        const r=report?.rows[selected];
        text("queueReport",r?(r.enabled?format(r.waiting)+" queued · "+format(r.active)+" in matches"+(r.closes?" · Registration closes "+r.closes:""):"Unavailable · check server switches and maps"):"Live counts unavailable");
        plan.modes.forEach(({id},i)=>{
            const live=report?.rows[i],p=plan.events[i];
            text("row-"+id,live?.closes?"Open until "+live.closes:live?.active?live.active+" playing":
                p.source==="off"?"Off":p.source==="custom"?nextOpening(p):live?.server||(live?"No scheduled window":"Server settings"));
        });
    }
    function select(i){
        if(saving||modified&&!confirm("Discard unsaved changes to this event?"))return;
        selected=i;
        editor();
    }
    function editor(){
        modified=false;
        const i=selected,mode=plan.modes[i],draft={...plan.events[i]},form=$("arenaForm");
        const fields=$("arenaSettings"),custom=node("div",null,"arenaFields");
        fields.replaceChildren();
        text("arenaTitle",mode.name);
        text("arenaDesk",["Arena Manager","Event So-Ok","Survival Manager"][mode.desk]);
        text("arenaResult","");
        $("arenaSave").disabled=true;
        $("arenaNav").replaceChildren(...plan.modes.map(({name,id},k)=>{
            const button=node("button");
            button.type="button";
            button.setAttribute("aria-pressed",String(k===i));
            button.append(node("strong",name),node("span"));
            button.lastChild.id="row-"+id;
            button.onclick=()=>select(k);
            return button;
        }));
        function preview(){
            const p=draft;
            custom.hidden=p.source!=="custom";
            custom.querySelectorAll("input,select").forEach(el=>el.disabled=custom.hidden);
            const times=Array.from({length:Math.min(Math.max(p.runs,0),48)},(_,k)=>p.start+k*p.every);
            const desc=times.at(-1)>=1440?"Last start must fall before midnight.":
                days.filter((_,n)=>p.days&(1<<n)).join(" ")+" · "+times.map(clock).join(", ");
            const stock=report?.rows[i]?.server;
            text("arenaPreview",p.source==="custom"?desc:p.source==="off"?"New registrations disabled. Current matches finish normally.":
                stock?"Server window · "+stock+(i===5||i===4?"":" · Teams rotate within this window."):"Uses the server configuration. No upcoming window reported.");
        }
        function change(){
            modified=true;
            $("arenaSave").disabled=saving;
            text("arenaResult","Unsaved changes");
            preview();
        }
        function input(key,title,min,max,options){
            const label=node("label",title),el=node(options?"select":"input");
            if(options){
                for(const [value,caption] of options)el.add(new Option(caption,value));
            } else if(key==="start")el.type="time";
            else Object.assign(el,{type:"number",min,max,step:1});
            el.name=key;
            el.value=key==="start"?clock(draft[key]):draft[key];
            el.required=true;
            el.oninput=()=>{
                draft[key]=key==="source"?el.value:key==="start"?el.valueAsNumber/60000:Number(el.value);
                change();
            };
            label.append(el);
            (key==="source"?fields:custom).append(label);
        }
        input("source","Registration",0,0,[["server","Use server settings"],["custom","Custom schedule"],["off","Off"]]);
        const group=node("fieldset");
        group.append(node("legend","Registration days"));
        for(let d=0;d<7;d++){
            const l=node("label"),el=node("input");
            el.type="checkbox";el.checked=Boolean(draft.days&(1<<d));
            el.onchange=()=>{draft.days^=1<<d;change()};
            l.append(el,node("span",days[d]));
            group.append(l);
        }
        custom.append(group);
        input("start","First opening");
        input("runs","Openings per day",1,48);
        input("every","Repeat every (min)",1,1440);
        input("signup",i>=6?"Queue window (min)":"Registration (min)",1,180);
        input("minutes",i>=6?"Round length (min)":"Match length (min)",1,i===5?20:i>=6?30:60);
        input("level","Minimum level",i===4?70:1,140);
        const unit=i===6?" players":" per side";
        input("min","Minimum"+unit,i===6?2:1,mode.cap);
        input("max","Maximum"+unit,1,mode.cap);
        if([1,2,7].includes(i))input("group",i===2?"Guild minimum":"Party minimum",1,i===2?16:8);
        if(i>=6)input("wait","Wait for full queue (sec)",0,1800);
        if(i<4)input("rules","Battle rules",0,0,[[3,"Score and flag"],[1,"Score only"],[2,"Flag only"]]);
        fields.append(custom);
        const help=node("p",i>=6?"Survival uses the selected map’s capacity and survivor target. A full queue starts immediately.":
            "Custom slots take priority over the rotation. Allow two extra minutes per match for entry and results.","opsNote");
        custom.append(help);
        preview();status();
        form.onsubmit=async event=>{
            event.preventDefault();
            if(saving||!modified)return;
            if(draft.source==="custom"&&!draft.days)return text("arenaResult","Choose a registration day.");
            const events=plan.events.slice();
            events[i]=draft.source==="custom"?draft:{...events[i],source:draft.source};
            saving=true;
            form.querySelectorAll("input,button,select").forEach(n=>n.disabled=true);
            try{
                const saved=await api("pvp","PUT",{revision:plan.revision,events});
                plan={...plan,...saved};
                editor();
                text("arenaResult","Saved. Open registrations and matches retain their settings.");
            }catch(err){text("arenaResult",err.message)}
            finally{
                saving=false;
                form.querySelectorAll("input,button,select").forEach(n=>n.disabled=Boolean(n.closest(".arenaFields[hidden]")));
                $("arenaSave").disabled=!modified;
            }
        };
    }

    let page,loading=false;
    async function refreshOps(reset=false){
        if(!admin||document.hidden||!["health","swarm","parity","pvp"].includes(page))return;
        if(page==="swarm"){window.loadSwarm();return}
        if(page==="parity"){window.loadParity();return}
        if(loading)return;
        loading=true;
        const p=page;
        try{
            const data=await api(p==="health"?"server-health":"pvp");
            if(p!==page||!admin)return;
            if(p==="health")health(data);
            else{
                report=data.report;
                if(!plan||reset||(!modified&&!saving&&data.revision!==plan.revision)){
                    plan=data;
                    editor();
                    $("pvpLayout").hidden=false;
                }
                status();
            }
        }catch(e){
            text(p==="health"?"healthState":"arenaState","Update failed · "+e.message);
        }finally{
            loading=false;
            if(p!==page)refreshOps();
        }
    }
    const links=[...document.querySelectorAll(".opsLinks a:not(#tradeLink):not(#discordAdmin)")];
    const tools=[...$("communityTools").querySelectorAll("a"),$("mailSettings"),$("discordAdmin")];
    const community=$("communityPage");
    // Only the website admin shell has a community session. Keep operator mode separate.
    function communityTool(){
        if(location.pathname!=="/admin")return;
        const key=location.hash.split("/")[0];
        if(key==="#sender" && location.protocol!=="http:")return;
        if(["#forum","#topic","#moderation","#review","#new"].includes(key))
            return location.hash==="#new/news"?$("publishNews"):$("staffForum");
        return tools.find(link=>link.hash===key);
    }
    let lastRoute=0;
    async function showCommunity(active){
        const id=++lastRoute;
        community.hidden=!active;
        if(!active){
            if(community.shadowRoot)community.dispatchEvent(new Event("community-route"));
            return;
        }
        try{
            if(!community.shadowRoot){
                community.textContent="Opening community tools…";
                await import("/community/site.js");
            }
            if(id===lastRoute)community.dispatchEvent(new Event("community-route"));
        }catch{
            community.textContent="Could not load community tools. Reload the dashboard to try again.";
        }
    }
    const search=$("findTool"),menu=$("menuToggle");
    const keywords={
        "#overview":"broadcast announcement notices services",
        "#players":"character gold skill points inventory item pouch",
        "#settings":"rates xp exp sp loot level slots spawns unique",
        "#consignment":"caravans boxes",
        "#seasons":"balloon carnival winter snowflake lucky boxes event letters",
        "#discord":"bot oauth roles channels subscriptions supporter rewards setup guide",
        "#health":"scheduled restart cpu memory",
        "#drops":"monster loot simulator items equipment gold probability",
        "#supporters":"discord subscribers monthly rewards",
        "#downloads":"downloads launcher releases client zip patcher versions bot press kit",
        "#silk":"grant online hourly rewards timeout",
        "#history":"audit flagged changes gm commands",
        "#forum/staff":"moderation archive trash",
        "#pvp":"fortress war arena"
    };
    function expand(open){
        menu.setAttribute("aria-expanded",String(open));
        if(open)search.focus();
    }
    function filter(){
        const term=search.value.trim().toLowerCase();
        $("tradeLink").hidden=!term;
        let matches=0;
        for(const group of document.querySelectorAll(".opsLinks>div,#communityTools")){
            let found=false;
            for(const a of group.querySelectorAll("a")){
                const match=(a.textContent+" "+(keywords[a.hash]||"")).toLowerCase().includes(term);
                // Keep the server-provided permissions independent of search.
                a.classList.toggle("filtered",!match);
                if(match && !a.hidden && !group.hidden){found=true;matches++}
            }
            group.classList.toggle("filtered",!!term&&!found);
        }
        $("noTools").hidden=matches>0;
    }
    menu.onclick=()=>expand(menu.getAttribute("aria-expanded")!=="true");
    search.oninput=filter;
    new MutationObserver(filter).observe($("publishNews"),{attributes:true,attributeFilter:["hidden"]});
    search.onkeydown=e=>{
        if(e.key==="Enter")document.querySelector("#navigation nav:not([hidden]) a:not(.filtered,[hidden])")?.click();
    };
    document.addEventListener("keydown",e=>{
        if(e.key==="Escape" && $("side").contains(e.target)){
            search.value="";filter();expand(false);
            if(menu.offsetWidth)menu.focus();else search.blur();
        }
        if(e.key!=="/"||e.metaKey||e.ctrlKey||e.altKey||$("dashboard").hidden||
            e.composedPath()[0].closest("input,select,textarea,dialog,[contenteditable]"))return;
        e.preventDefault();expand(true);
    });
    function settingsGroup(trade){
        $("settings").classList.toggle("trading",trade);
        for(const link of $("settings").querySelectorAll(".segments a")){
            if((link.hash==="#consignment")===trade)link.setAttribute("aria-current","page");
            else link.removeAttribute("aria-current");
        }
    }
    $("tuning").addEventListener("invalid",e=>{
        if(e.target!==$("tuning").querySelector("input:invalid,select:invalid"))return;
        const trade=!!e.target.closest("#consignment,#tradeRates");
        history.replaceState(null,"",trade?"#consignment":"#settings");
        settingsGroup(trade);
    },true);
    function route(){
        const tool=communityTool();
        page=tool?"community":location.hash==="#consignment"?"settings":
            links.some(a=>a.hash===location.hash)?location.hash.slice(1):"overview";
        settingsGroup(location.hash==="#consignment");
        showCommunity(tool);
        for(const link of links)$(link.hash.slice(1)+"Page").hidden=link.hash.slice(1)!==page;
        for(const link of [...links,...tools]){
            if(tool?link===tool:link.hash==="#"+page){
                link.setAttribute("aria-current","page");
                menu.textContent=link.textContent;
                document.title=link.textContent+" · RustyRoad Admin";
            }
            else link.removeAttribute("aria-current");
        }
        expand(false);
        search.value="";
        filter();
        window.scrollTo(0,0);
        refreshOps();
    }
    for(const link of [...links,...tools,$("tradeLink")])link.onclick=e=>{
        if(link.hash===location.hash){e.preventDefault();route();}
    };
    $("arenaReload").onclick=()=>{
        if(!saving&&(!modified||confirm("Discard unsaved settings?")))refreshOps(true);
    };
    addEventListener("hashchange",route);
    document.addEventListener("visibilitychange",()=>refreshOps());
    new MutationObserver(()=>refreshOps()).observe($("dashboard"),{attributes:true,attributeFilter:["hidden"]});
    setInterval(()=>refreshOps(),5000);
    new MutationObserver(()=>{if(admin)refreshOps()}).observe($("tuning"),{attributes:true,attributeFilter:["hidden"]});
    route();
})();
