"use strict";
const roadBot=(()=>{
    let context;
    const sections=["Training","Targets","Skills","Loot","Protection","Activity","Presets"];
    const icons=["M12 2v5m0 10v5M2 12h5m10 0h5M4 12a8 8 0 1 0 16 0 8 8 0 1 0-16 0M11 12h2","M4 4h5M4 4v5m16-5h-5m5 0v5M4 20h5m-5 0v-5m16 5h-5m5 0v-5M9 12a3 3 0 1 0 6 0 3 3 0 1 0-6 0","M14 2 4 14h7l-1 8 10-13h-7z","m3 8 9-5 9 5-9 5zM3 8v9l9 5 9-5V8m-9 5v9","M12 2 4 5v6q0 7 8 11 8-4 8-11V5zM9 12l2 2 4-5","M2 13h5l3-9 4 16 3-7h5","M4 4h13l3 3v13H4zM8 4v6h8V4M8 20v-6h8v6"];
    const icon=i=>'<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><path d="'+icons[i]+'"/></svg>';
    async function view(id,helpers){
        if(!Number.isSafeInteger(id)||id<=0)throw Error("Select a character in Account.");
        const {api,e,btn}=helpers;
        const data=await api("botting?id="+id),s=data.settings;
        context={data,...helpers};
        const number=(k,label,min,max,unit)=>`<label>${label}<span class="btNumber"><input type="number" data-n="${k}" value="${s[k]}" min="${min}" max="${max}" required><small>${unit}</small></span></label>`;
        const toggle=(k,label)=>`<label class="btCheck"><input type="checkbox" data-b="${k}" ${s[k]?"checked":""}>${label}</label>`;
        const select=(k,label,options)=>`<label>${label}<select data-s="${k}">${Object.entries(options).map(([v,t])=>`<option value="${v}" ${s[k]===v?"selected":""}>${t}</option>`).join("")}</select></label>`;
        const ids=(k,label,hint)=>`<label class="btWide">${label}<input data-list="${k}" type="text" maxlength="1200" placeholder="${hint}" value="${e(s[k].join(", "))}" autocomplete="off"></label>`;
        const pane=(i,title,desc,inner)=>`<section data-pane="${i}" ${i?"hidden":""}><h2>${title}</h2><p>${desc}</p><div class="btGrid">${inner}</div></section>`;
        return `<div id="bt" data-character="${id}">
        <header class="spread"><div><small>CHARACTER CONTROLS</small><h1>Botting</h1></div>${btn("My characters","#account")}</header>
        <section class="card btHero">
        <div class="btWho"><img src="/community/portrait?id=${Number(data.model)}" alt=""><div><h2 translate="no">${e(data.name)}</h2><small>Level ${e(data.level)} · <b id="btState" role="status">Checking</b></small></div></div>
        <div class="btVitals">${["HP","MP"].map(k=>`<label>${k}<progress id="bt${k}" max="100" value="0"></progress><span id="bt${k}Text">—</span></label>`).join("")}</div>
        <div class="btControls"><button data-do="start" disabled>▷ Start hunt</button><button class="outline" data-do="offline" disabled>Hunt offline</button><button data-do="stop" class="outline" disabled>■ Stop</button></div>
        </section>
        <div class="btHint" id="btHint"></div>
        <div class="btLayout"><nav aria-label="Botting settings">${sections.map((n,i)=>`<button type="button" class="outline" data-tab="${i}" aria-pressed="${i===0}">${icon(i)}${n}</button>`).join("")}</nav>
        <article class="card btMain">
        ${pane(0,"Training area","Start in the field. Your position at Start becomes the center of the hunt. Walking manually ends the session.",
            number("radius","Hunting radius",5,100,"m")+number("minutes","Session limit",1,480,"min")+
            number("pace","Decision interval",700,5000,"ms")+select("priority","Choose targets by",{nearest:"Nearest to me",weak:"Lowest current HP",rare:"Higher rank first",center:"Nearest to center"})+
            toggle("defend","Prioritize monsters attacking me")+toggle("avoidBusy","Skip monsters fighting others")+
            '<small class="btWide">The interval controls how often to look for the next action. Skill cooldowns and attack speed still apply.</small>')}
        ${pane(1,"Monster selection","Choose one or more ranks. Lists use numeric monster IDs separated by commas.",
            '<div class="btRanks btWide">'+Object.entries({0:"Normal",1:"Champion",4:"Giant",5:"Titan",6:"Elite",7:"Strong",3:"Unique",8:"Unique II"}).map(([v,t])=>`<label class="btCheck"><input type="checkbox" data-rank="${v}" ${s.ranks.includes(+v)?"checked":""}>${t}</label>`).join("")+'</div>'+
            toggle("partyMobs","Include party monsters")+ids("monsters","Only target these IDs","All eligible monsters")+ids("exclude","Always skip these IDs","None"))}
        ${pane(2,"Combat rotation","Turn off native Auto-Hunt and Auto-Skills before starting. You can still use the lists saved in the game.",
            select("attack","Attacks",{basic:"Basic attacks",macro:"In-game Auto-Skills",custom:"Custom order"})+
            toggle("buffs","Refresh missing self buffs")+ids("skills","Attack skill IDs in order","Used for Custom order")+
            ids("buffSkills","Self buff IDs","Use saved in-game buffs when empty")+
            '<small class="btWide">Use up to 16 learned skill IDs per list. The server checks your gear, mana and cooldowns. No automatic weapon changes.</small><div class="btWide btPreset" id="btPreset"></div>')}
        ${pane(3,"Item pickup","Collect your own drops within the training area. Trade cargo and other characters’ drops are excluded.",
            select("loot","Pickup rule",{all:"My drops",off:"Leave everything",allow:"Only listed items",except:"Skip listed items"})+
            number("lootRadius","Pickup distance",1,30,"m")+ids("items","Item IDs for the selected rule","Comma-separated IDs")+toggle("fullStop","Stop when the bag is full"))}
        ${pane(4,"Protection","These thresholds stop the hunt. Set 0 to disable a threshold. Offline potion use is optional.",
            number("minHp","Stop below HP",0,95,"%")+number("minMp","Stop below MP",0,95,"%")+
            toggle("alerts","Show a message when hunting stops")+
            toggle("offlinePotions","Use enabled in-game HP and MP potions offline")+
            '<small class="btWide">Offline potion use consumes matching HP and MP stacks from your bag. Enable Auto-Potion in game first. Set its thresholds above your stop limits. Vigor and cash items are excluded.</small>'+
            '<p class="btWide">Online hunting ends on death, logout, entering town, leaving the training area or switching on the native combat macro. It will not resume automatically.</p>')}
        ${pane(5,"Activity","Counts show requested actions. Loot attempts may fail if the item is gone.",
            '<div class="btWide btStats"><span>Elapsed<b id="btElapsed">—</b></span><span>Attack requests<b id="btAttacks">—</b></span><span>Pickup requests<b id="btLoot">—</b></span></div><ol class="btWide" id="btEvents"></ol>')}
        ${pane(6,"Training presets","Keep up to 12 setups for this character in this browser. Only Save settings sends your chosen setup to the server.",
            '<label class="btWide">Preset name<input id="btName" maxlength="36" placeholder="Example · Desert training"></label>'+
            '<div class="btWide"><button type="button" class="outline" data-preset="store">Save local preset</button></div>'+
            '<label class="btWide">Saved presets<select id="btSaved"></select></label>'+
            '<div class="btWide btControls"><button type="button" data-preset="load">Load for review</button><button type="button" class="outline" data-preset="delete">Delete preset</button></div>'+
            '<small class="btWide">Loading a preset never starts a hunt. Presets contain settings only. Anyone using this browser profile can access them.</small>')}
        <footer><span id="btNote" role="status"></span><button class="outline" data-do="reset">Undo edits</button><button data-do="save">Save settings</button></footer>
        </article></div></div>`;
    }
    function mount(main){
        const root=main.querySelector("#bt");
        const {data,api,num,translate}=context;
        if(+root.dataset.character!==data.id)return;
        const q=s=>root.querySelector(s),all=s=>[...root.querySelectorAll(s)];
        const set=(id,v)=>{const node=q("#bt"+id);if(node.textContent!==v)node.textContent=v};
        const button=k=>q('[data-do="'+k+'"]');
        let current=data, original=data.settings, revision=data.revision;
        let dirty=false,busy=false,stale=false,failed=false,epoch=0,wasActive=false,last="";
        const note=v=>set("Note",v);
        const pickers={};
        for(const field of all("[data-list]")){
            const k=field.dataset.list;
            const select=document.createElement("select");
            select.setAttribute("aria-label","Add to "+k);
            select.addEventListener("change",()=>{
                if(!select.value)return;
                const list=field.value.trim().split(/[\s,]+/).filter(Boolean);
                if(!list.includes(select.value))list.push(select.value);
                field.value=list.join(", ");select.value="";
                field.dispatchEvent(new Event("input",{bubbles:true}));
            });
            field.parentNode.after(select);select.className="btWide";
            pickers[k]=select;
        }
        function choices(k,rows,label){
            const select=pickers[k],stamp=JSON.stringify(rows||[]);
            if(select.dataset.last===stamp||document.activeElement===select)return;
            select.dataset.last=stamp;
            select.replaceChildren(new Option(rows?.length?"＋ Add from "+label:"No "+label+" available",""));
            select.disabled=!rows?.length;
            for(const [id,name] of rows||[]){
                const pretty=name.replace(/^(ITEM_|SKILL_|MOB_)/,"").replaceAll("_"," ");
                select.add(new Option(pretty+" · "+id,id));
            }
        }
        function showTab(i){
            for(const t of all("[data-tab]"))t.setAttribute("aria-pressed",String(t.dataset.tab===i));
            for(const p of all("[data-pane]"))p.hidden=p.dataset.pane!==i;
        }
        function collect(){
            const s={};
            for(const n of all("[data-n]")){
                if(!n.checkValidity()){
                    showTab(n.closest("[data-pane]").dataset.pane);n.reportValidity();
                    throw Error("Check the highlighted value.");
                }
                s[n.dataset.n]=n.valueAsNumber;
            }
            for(const n of all("[data-b]"))s[n.dataset.b]=n.checked;
            for(const n of all("[data-s]"))s[n.dataset.s]=n.value;
            for(const n of all("[data-list]")){
                const v=n.value.trim();
                if(v&&!/^\d+(?:[\s,]+\d+)*$/.test(v)){
                    showTab(n.closest("[data-pane]").dataset.pane);n.focus();
                    throw Error("Separate numeric IDs with commas.");
                }
                s[n.dataset.list]=v?v.split(/[\s,]+/).map(Number):[];
            }
            s.ranks=all("[data-rank]:checked").map(n=>+n.dataset.rank);
            return s;
        }
        function reset(values=original){
            for(const n of all("[data-n],[data-s],[data-list]")){
                const v=values[n.dataset.n||n.dataset.s||n.dataset.list];
                n.value=Array.isArray(v)?v.join(", "):v;
            }
            for(const n of all("[data-b]"))n.checked=values[n.dataset.b];
            for(const n of all("[data-rank]"))n.checked=values.ranks.includes(+n.dataset.rank);
            dirty=false;note("");render();
        }
        const presetKey="rr-hunt-v1-"+data.id;
        const saved=q("#btSaved"),name=q("#btName");
        function presets(){
            const list=JSON.parse(localStorage.getItem(presetKey)||"[]");
            if(!Array.isArray(list)||list.length>12||!list.every(p=>typeof p?.name==="string"&&p.values))throw Error("Could not read local presets.");
            return list;
        }
        function refreshPresets(list,selected){
            saved.replaceChildren(...list.map(p=>new Option(p.name,p.name)));
            if(!list.length)saved.add(new Option("No saved presets",""));
            if(selected)saved.value=selected;
            for(const b of all("[data-preset=load],[data-preset=delete]"))b.disabled=!list.length;
        }
        try{refreshPresets(presets())}catch{refreshPresets([])}
        function preset(op){
            if(busy)return;
            try{
                const list=presets();
                if(op==="store"){
                    const title=name.value.trim();
                    if(!title){name.focus();throw Error("Enter a preset name.")}
                    const old=list.findIndex(p=>p.name===title);
                    const values=collect();
                    if(old>=0){
                        if(!confirm("Replace this local preset?"))return;
                        list[old].values=values;
                    }else if(list.length<12)list.push({name:title,values});
                    else throw Error("Delete a preset to make room.");
                    localStorage.setItem(presetKey,JSON.stringify(list));
                    refreshPresets(list,title);note("Preset saved in this browser.");
                }else{
                    const found=list.find(p=>p.name===saved.value);
                    if(!found)throw Error("Select an existing preset.");
                    if(op==="delete"){
                        if(!confirm("Delete this local preset?"))return;
                        list.splice(list.indexOf(found),1);
                        localStorage.setItem(presetKey,JSON.stringify(list));refreshPresets(list);note("Preset deleted.");
                    }else{
                        if(dirty&&!confirm("Replace unsaved edits with this preset?"))return;
                        if(!Object.entries(original).every(([k,v])=>Array.isArray(v)?Array.isArray(found.values[k]):typeof found.values[k]===typeof v))throw Error("This preset is incompatible.");
                        reset(found.values);name.value=found.name;dirty=true;render();showTab("0");
                        note("Review the preset, then save settings.");
                    }
                }
            }catch(err){note(err.message)}
        }
        function render(){
            const r=current,s=failed?null:r.status,active=!!s?.active;
            const pending=s&&s.seq!==r.command;
            const ready=!busy&&!stale&&!dirty&&s&&!active&&!pending&&r.session;
            button("start").disabled=!ready;
            button("offline").disabled=!ready||!r.plus;
            button("stop").disabled=busy||!r.revision||(!pending&&!active&&!failed&&!!s);
            button("save").disabled=busy||stale||(!dirty&&!!revision);
            button("reset").disabled=busy||!dirty;
            const label=failed?"Status unavailable":!r.revision?"New setup":!s?"Out of world":pending?"Command pending":(s.offline?"Offline hunt · ":"")+s.state;
            set("State",label);
            root.classList.toggle("btRunning",active);
            set("Hint",stale?"Settings changed elsewhere. Reload before making changes.":failed?"Could not sync with Rusty. Retrying…":
                !revision?"Save your settings once to link this character. You can configure it while logged out.":
                !s?"Enter the world and allow a few seconds for this character to connect.":
                pending?"Waiting for the game server…":active?(s.offline?"Your character is hunting without a game window. Stop here to log out.":"Hunt running. Move in game or press Stop to end it.")+" Edits apply to the next hunt.":
                dirty?"Save your changes before starting.":r.plus?"Premium Gold Time PLUS active. Hunt offline disconnects the game window.":"Online hunting available. Hunt offline requires active Premium Gold Time PLUS.");
            for(const k of ["HP","MP"]){
                const max=s?.["max"+k[0]+"p"],v=s?.[k.toLowerCase()];
                q("#bt"+k).value=max?v*100/max:0;
                set(k+"Text",max?num(v)+" / "+num(max):"—");
            }
            const ids=a=>a?.map(pair=>pair[1]).filter(Boolean).join(", ")||"—";
            choices("monsters",s?.nearby,"nearby monsters");choices("exclude",s?.nearby,"nearby monsters");
            choices("skills",s?.learned?.filter(a=>!a[2]),"learned attacks");
            choices("buffSkills",s?.learned?.filter(a=>a[2]),"learned buffs");
            choices("items",s?.supplies,"inventory items");
            set("Preset","Saved in game   ·   Attacks  "+ids(s?.attackIds)+"   /   Buffs  "+ids(s?.buffIds));
            set("Elapsed",s&&(active||s.attempts||s.pickups)?Math.floor(s.elapsed/60)+"m "+s.elapsed%60+"s":"—");
            set("Attacks",num(s?.attempts));set("Loot",num(s?.pickups));
            if(last!==label){
                const entry=document.createElement("li");
                entry.textContent=new Date().toLocaleTimeString()+"   ·   "+label;
                const log=q("#btEvents");log.prepend(entry);
                if(log.children.length>32)log.lastChild.remove();
                last=label;
            }
            if(!failed&&!pending){
                if(wasActive&&!active&&original.alerts)note("Hunt ended · "+label);
                wasActive=active;
            }
        }
        async function act(op){
            if(busy||!root.isConnected)return;
            if(op==="reset")return reset();
            if(op==="offline"&&!window.confirm("Disconnect "+data.name+" and keep hunting? The character can die and lose XP. Hunting ends on Stop, session timeout or PLUS expiry."))return;
            busy=true;epoch++;render();
            try{
                const settings=op==="save"?collect():undefined;
                for(const n of all(".btGrid input,.btGrid select"))n.disabled=true;
                const result=await api("botting",{op,id:data.id,session:current.session,revision,command:current.command,settings});
                if(!root.isConnected)return;
                current=result;failed=false;
                if(op==="save"){
                    original=result.settings;revision=result.revision;dirty=false;
                    note("Settings saved.");
                }else note(op==="stop"?"Stop requested.":"Start requested.");
                stale=result.revision!==revision;
            }catch(err){note(err.message)}
            finally{
                for(const n of all(".btGrid input,.btGrid select"))n.disabled=false;
                for(const s of Object.values(pickers))s.disabled=s.options.length<2;
                busy=false;render();
            }
        }
        root.addEventListener("input",ev=>{if([saved,name].includes(ev.target))return;dirty=true;note("Unsaved changes");render()});
        root.addEventListener("click",ev=>{
            const b=ev.target.closest("button");if(!b)return;
            if(b.dataset.tab)showTab(b.dataset.tab);
            if(b.dataset.preset)preset(b.dataset.preset);
            if(b.dataset.do)act(b.dataset.do);
        });
        async function sync(){
            if(!root.isConnected)return;
            if(!busy&&!document.hidden){
                const request=epoch;
                try{
                    const result=await api("botting?id="+data.id);
                    if(request===epoch&&root.isConnected){
                        current=result;stale=result.revision!==revision;failed=false;render();
                    }
                }catch{if(request===epoch){failed=true;render()}}
            }
            if(root.isConnected)setTimeout(sync,2600);
        }
        render();setTimeout(sync,2400);
    }
    return {view,mount};
})();
