"use strict";
const roadBot=(()=>{
    let context;
    const sections=["Training","Targets","Skills","Loot","Protection","Activity","Presets","Stall","Loop","Inventory","Quests"];
    const icons=["M12 2v5m0 10v5M2 12h5m10 0h5M4 12a8 8 0 1 0 16 0 8 8 0 1 0-16 0M11 12h2","M4 4h5M4 4v5m16-5h-5m5 0v5M4 20h5m-5 0v-5m16 5h-5m5 0v-5M9 12a3 3 0 1 0 6 0 3 3 0 1 0-6 0","M14 2 4 14h7l-1 8 10-13h-7z","m3 8 9-5 9 5-9 5zM3 8v9l9 5 9-5V8m-9 5v9","M12 2 4 5v6q0 7 8 11 8-4 8-11V5zM9 12l2 2 4-5","M2 13h5l3-9 4 16 3-7h5","M4 4h13l3 3v13H4zM8 4v6h8V4M8 20v-6h8v6"];
    icons.push("M3 10l2-6h14l2 6Q19 14 15 11Q12 14 9 11Q5 14 3 10M5 13v7h14v-7M10 20v-5h4v5");
    icons.push("M3 12a9 9 0 0 1 15-7l3 3m0-5v5h-5M21 12a9 9 0 0 1-15 7l-3-3m0 5v-5h5");
    icons.push("M8 7V5a4 3 0 0 1 8 0v2M5 7h14l2 14H3zM8 10v2m8-2v2",
        "M9 5H5v16h14V5h-4M9 3h6v4H9zM8 12l2 2 5-5M8 17h8");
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
        const dose=(bar)=>{
            const rule=s[bar+"Potion"],label=bar.toUpperCase();
            return `<div class="btWide btDose" data-dose="${bar}">
                <label class="btCheck"><input type="checkbox" ${rule.checked?"checked":""} aria-label="Enable ${label} potion">${label}</label>
                <label class="btBottle"><svg viewBox="0 0 24 24" width="30" height="30" aria-hidden="true">
                    <path d="M8 3h8v3h-1v4a6.5 6.5 0 1 1-6 0V6H8zM9 6h6" fill="none" stroke="#f4deb1" stroke-width="1.5"/>
                    <path d="M7 14q3-2 5 0t5 0a5 5 0 1 1-10 0" fill="currentColor"/></svg>
                    <select aria-label="${label} potion from bag" data-selected="${rule.item}"></select></label>
                <label class="btSlider">Use below <output>${rule.percent}%</output>
                    <input type="range" min="1" max="100" value="${rule.percent}" aria-label="${label} potion threshold"></label>
            </div>`;
        };
        const supplyQty=(k,title,max)=>`<label>${title}<input type="number" data-supply="${k}" value="${s.supply[k]}" min="0" max="${max}" required></label>`;
        const supplySelect=(key,title,options)=>`<label>${title}<select data-supply="${key}">${Object.entries(options).map(([id,name])=>`<option value="${id}" ${String(s.supply[key])===id?"selected":""}>${name}</option>`).join("")}</select></label>`;
        const pane=(i,title,desc,inner)=>`<section data-pane="${i}" ${i?"hidden":""}><h2>${title}</h2><p>${desc}</p><div class="btGrid">${inner}</div></section>`;
        return `<div id="bt" data-character="${id}">
        <header class="spread"><div><small>CHARACTER CONTROLS</small><h1>Botting</h1></div>${btn("My characters","#account")}</header>
        <section class="card btHero">
        <div class="btWho"><img src="/community/portrait?id=${Number(data.model)}" alt=""><div><h2 translate="no">${e(data.name)}</h2><small>Level ${e(data.level)} · <b id="btState" role="status">Checking</b></small></div></div>
        <div class="btVitals">${["HP","MP"].map(k=>`<label>${k}<progress id="bt${k}" max="100" value="0"></progress><span id="bt${k}Text">—</span></label>`).join("")}</div>
        <div class="btControls"><button data-do="start" disabled>▷ Start hunt</button><button class="outline" data-do="offline" disabled>Hunt offline</button><button data-do="stop" class="outline" disabled>■ Stop</button></div>
        </section>
        <div class="btHint" id="btHint"></div>
        <section class="card btRadar" aria-label="Training map" hidden>
          <div class="btChart">
            <canvas id="btMap" tabindex="0" aria-label="Drag the terrain or use arrow keys to set a training center. Select a marker for details."></canvas>
            <div class="btZoom"><button class="outline" data-scale="0.72" aria-label="Zoom out">−</button><button class="outline" data-scale="1">Fit</button><button class="outline" data-scale="1.4" aria-label="Zoom in">+</button></div>
            <span id="btPosition" dir="ltr"></span>
          </div>
          <div class="btIntel">
            <small id="btZone"></small><h2 id="btMapTitle">Field map</h2>
            <label class="btCheck"><input id="btMobs" type="checkbox" checked><span id="btMobCount"></span></label>
            <label class="btCheck"><input id="btDrops" type="checkbox" checked><span id="btDropCount"></span></label>
            <div id="btFocus" aria-live="polite"></div>
            <small id="btEffects"></small>
            <div class="btArea">
              <strong id="btCenter" dir="ltr"></strong>
              <p id="btAreaInfo"></p>
              <div class="btControls"><button type="button" id="btSet">Set</button><button type="button" class="outline" id="btFollow">Follow me</button><button type="button" class="outline" id="btCancel" hidden>Cancel</button></div>
            </div>
          </div>
        </section>
        <div class="btLayout"><nav aria-label="Botting settings">${sections.map((n,i)=>`<button type="button" class="outline" data-tab="${i}" aria-pressed="${i===0}">${icon(i)}${n}</button>`).join("")}</nav>
        <article class="card btMain">
        ${pane(0,"Training area","Drag the map and press Set, or use your position at Start. Dungeon and outdoor centers are saved separately. From town, enable Loop and save a wilderness center. Walking manually ends the hunt.",
            number("radius","Hunting radius",5,100,"m")+number("minutes","Session limit",1,480,"min")+
            number("pace","Decision interval",700,5000,"ms")+select("priority","Choose targets by",{nearest:"Nearest to me",weak:"Lowest current HP",rare:"Higher rank first",center:"Nearest to center"})+
            toggle("defend","Prioritize monsters attacking me")+toggle("avoidBusy","Skip monsters fighting others")+
            '<small class="btWide">The interval controls how often to look for the next action. Skill cooldowns and attack speed still apply.</small>')}
        ${pane(1,"Monster selection","Choose one or more ranks. Separate monster IDs with commas. Web hunts skip Jangan Cave statues unless you list their IDs below. Area attacks can still break them.",
            '<div class="btRanks btWide">'+Object.entries({0:"Normal",1:"Champion",4:"Giant",5:"Titan",6:"Elite",7:"Strong",3:"Unique",8:"Unique II"}).map(([v,t])=>`<label class="btCheck"><input type="checkbox" data-rank="${v}" ${s.ranks.includes(+v)?"checked":""}>${t}</label>`).join("")+'</div>'+
            toggle("partyMobs","Include party monsters")+ids("monsters","Only target these IDs","All eligible monsters")+ids("exclude","Always skip these IDs","None"))}
        ${pane(2,"Combat rotation","Turn off native Auto-Hunt and Auto-Skills before starting. You can still use the lists saved in the game.",
            select("attack","Attacks",{basic:"Basic attacks",macro:"In-game Auto-Skills",custom:"Custom order"})+
            toggle("buffs","Refresh missing self buffs")+ids("skills","Attack skill IDs in order","Used for Custom order")+
            ids("buffSkills","Self buff IDs","Use saved in-game buffs when empty")+
            '<label>Imbue before attacks<select data-ref="imbue"></select></label>'+
            toggle("berserk","Use Berserk when full")+toggle("devil","Activate equipped Devil’s Spirit")+toggle("alwaysSpeed","Maintain movement speed")+
            '<label>Speed skill<select data-ref="speedSkill"></select></label><label>Speed drug from bag<select data-ref="speedDrug"></select></label>'+
            '<small class="btWide">Choose a speed skill or a consumable. A learned speed skill takes priority. Imbues refresh in combat when available.</small>'+
            '<div class="btWide"><h3>Learned skills</h3><div id="btBook" class="btScroll"></div></div>'+
            '<small class="btWide">Use up to 16 learned skill IDs per list. The server checks your gear, mana and cooldowns. No automatic weapon changes.</small><div class="btWide btPreset" id="btPreset"></div>')}
        ${pane(3,"Item pickup","Collect your own drops within the training area. Trade cargo and other characters’ drops are excluded.",
            '<fieldset class="btRanks btWide"><legend>Pick up these categories</legend>'+
            Object.entries({alchemy:"Alchemy materials",ammo:"Ammo",equipment:"Equipment",tokens:"Tokens",gold:"Gold",elixirs:"Elixirs",event:"Event items"}).map(([k,v])=>
                `<label class="btCheck"><input type="checkbox" data-loot="${k}" ${s.skipLoot.includes(k)?"":"checked"}>${v}</label>`).join("")+
            '</fieldset><small class="btWide">Uncheck a category to skip it, even on the allow list. These filters apply to you and your pickup pet while the hunt runs. Alchemy materials and elixirs are separate.</small>'+
            select("loot","Pickup rule",{all:"My drops",off:"Leave everything",allow:"Only listed items",except:"Skip listed items"})+
            '<small>Pickup uses your hunting radius.</small>'+ids("items","Item IDs for the selected rule","Comma-separated IDs")+toggle("fullStop","Stop when the bag is full"))}
        ${pane(4,"Protection","Choose potions from your bag. Silk and Premium Silk bags are labeled separately. Only the selected items are used on your next hunt.",
            '<h3 class="btWide">Auto-Potion</h3>'+dose("hp")+dose("mp")+
            '<small class="btWide" id="btPotionStatus"></small>'+
            toggle("offlinePotions","Use native potion rules offline when both web slots are off")+
            '<h3 class="btWide">Stop hunting</h3><small class="btWide">The hunt stops below these limits. Use 0 to disable a stop. Keep each limit below the matching potion slider.</small>'+
            number("minHp","Stop below HP",0,95,"%")+number("minMp","Stop below MP",0,95,"%")+
            toggle("alerts","Show a message when hunting stops"))}
        ${pane(5,"Activity","Counts show requested actions. Loot attempts may fail if the item is gone.",
            '<div class="btWide btStats"><span>Elapsed<b id="btElapsed">—</b></span><span>Attack requests<b id="btAttacks">—</b></span><span>Pickup requests<b id="btLoot">—</b></span></div><ol class="btWide" id="btEvents"></ol>')}
        ${pane(6,"Training presets","Keep up to 12 setups for this character in this browser. Only Save settings sends your chosen setup to the server.",
            '<label class="btWide">Preset name<input id="btName" maxlength="36" placeholder="Example · Desert training"></label>'+
            '<div class="btWide"><button type="button" class="outline" data-preset="store">Save local preset</button></div>'+
            '<label class="btWide">Saved presets<select id="btSaved"></select></label>'+
            '<div class="btWide btControls"><button type="button" data-preset="load">Load for review</button><button type="button" class="outline" data-preset="delete">Delete preset</button></div>'+
            '<small class="btWide">Loading a preset never starts a hunt. Presets contain settings only. Anyone using this browser profile can access them.</small>')}
        ${pane(7,"Stall","Stand still in town. Choose up to ten items and set the total price for each listing in gold. Offline stalls do not require PLUS.",
            '<div class="btWide" id="btShopStatus" role="status"></div>'+
            '<label>Stall name<input id="btTitle" maxlength="48" placeholder="Market goods"></label>'+
            '<label class="btCheck"><input type="checkbox" id="btDetach">Host offline and disconnect game</label>'+
            '<div class="btWide btScroll" id="btGoods"></div>'+
            '<div class="btWide btControls"><button data-do="stall" disabled>Open stall</button><button class="outline" data-do="close" disabled>Close stall</button></div>')}
        ${pane(8,"Town supply loop","Outdoor online hunts only. When a selected potion or arrow stock reaches 10% or less, use a Return Scroll, visit merchants and repair all gear at the blacksmith.",
            '<label class="btCheck btWide"><input type="checkbox" data-supply="enabled" '+(s.supply.enabled?"checked":"")+'>Enable automatic shopping and repairs with character gold</label>'+
            '<small class="btWide">Set desired bag totals. Zero skips restocking except for one town scroll if empty. Only ordinary gold sales qualify. Merchant availability depends on your return town.</small>'+
            supplySelect("hp","HP recovery potion",{5:"Small",6:"Medium",7:"Large",8:"X-Large"})+supplyQty("hpQty","HP potions",2000)+
            supplySelect("mp","MP recovery potion",{12:"Small",13:"Medium",14:"Large",15:"X-Large"})+supplyQty("mpQty","MP potions",2000)+
            supplySelect("pill","Abnormal State Potion",{40652:"Lower",40653:"Medium",40654:"Higher"})+supplyQty("pillQty","Abnormal State Potions",1000)+
            supplyQty("arrows","Arrows",10000)+supplyQty("returns","Standard Return Scrolls",100)+
            supplySelect("route","Return to training",{walk:"Walk",horse:"Ride a red horse",reverse:"Use reverse return scroll"})+
            supplyQty("horses","Red horses for riding",10)+
            '<small class="btWide" id="btTravel"></small>'+
            '<small class="btWide">The fastest town scroll goes first, including Silk. With none left, the loop buys at least one standard scroll in town. Reverse uses a separate scroll to return to a recall point inside the training area. Otherwise you walk back.</small>')}
        ${pane(9,"Inventory","Select an item type to sell all eligible stacks at the blacksmith on future town loops. This includes future pickups. Automatic sales are final and cannot be bought back. You must confirm them each time you start a hunt.",
            '<div class="btWide"><h3>Sale rules</h3><div id="btRules" class="btControls"></div><p id="btEstimate"></p>'+
            '<div class="btScroll" id="btStock"></div><small>Equipped, rare, enhanced, bound and quest items are protected. Selected supplies are reserved. Saving rules never sells anything immediately.</small></div>')}
        ${pane(10,"Active quests","Your in-game journal refreshes while you play. Quests ready to turn in appear first.",'<div class="btWide" id="btJournal"></div>')}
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
        let sellIds=new Set(original.sellIds||[]);
        let radiusOnly=false,dirty=false,busy=false,stale=false,failed=false,epoch=0,wasActive=false,last="";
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
                if(k==="buffSkills")q("[data-b=buffs]").checked=true;
                if(k==="skills")q("[data-s=attack]").value="custom";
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
            for(const n of all("[data-ref]"))s[n.dataset.ref]=+n.value;
            for(const row of all("[data-dose]")){
                const bar=row.dataset.dose, stop=bar==="hp"?s.minHp:s.minMp;
                const slot={checked:row.querySelector("input").checked,item:+row.querySelector("select").value,percent:+row.querySelector("[type=range]").value};
                if(slot.checked&&(!slot.item||slot.percent<=stop)){
                    showTab("4");throw Error(!slot.item?"Choose a "+bar.toUpperCase()+" potion first.":"Set the "+bar.toUpperCase()+" slider above the stop limit.");
                }
                s[bar+"Potion"]=slot;
            }
            s.training=training;
            s.dungeonTraining=dungeonTraining;
            s.sellIds=[...sellIds];
            s.supply={};
            for(const n of all("[data-supply]")){
                if(!n.checkValidity()){showTab("8");n.reportValidity();throw Error("Check supply settings.")}
                const k=n.dataset.supply;
                s.supply[k]=k==="enabled"?n.checked:k==="route"?n.value:+n.value;
            }
            s.skipLoot=all("[data-loot]:not(:checked)").map(n=>n.dataset.loot);
            s.ranks=all("[data-rank]:checked").map(n=>+n.dataset.rank);
            return s;
        }
        function reset(values=original){
            for(const row of all("[data-dose]")){
                const slot=values[row.dataset.dose+"Potion"]||{checked:false,item:0,percent:row.dataset.dose==="hp"?70:40};
                row.querySelector("input").checked=slot.checked;
                row.querySelector("select").dataset.selected=slot.item;
                row.querySelector("[type=range]").value=slot.percent;
            }
            training=values.training??null;dungeonTraining=values.dungeonTraining??null;draft=null;
            sellIds=new Set(values.sellIds||[]);
            for(const n of all("[data-supply]")){
                const k=n.dataset.supply;
                if(k==="enabled")n.checked=values.supply.enabled;else n.value=values.supply[k];
            }
            for(const n of all("[data-ref]"))n.dataset.initial=values[n.dataset.ref]||0;
            for(const n of all("[data-n],[data-s],[data-list]")){
                const v=values[n.dataset.n||n.dataset.s||n.dataset.list];
                n.value=Array.isArray(v)?v.join(", "):v;
            }
            for(const n of all("[data-b]"))n.checked=values[n.dataset.b];
            for(const n of all("[data-loot]"))n.checked=!(values.skipLoot||[]).includes(n.dataset.loot);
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
                        found.values={sellIds:[],skipLoot:[],supply:{...original.supply,enabled:false},imbue:0,speedSkill:0,speedDrug:0,alwaysSpeed:false,devil:false,berserk:false,...found.values};
                        if(!Object.entries(original).every(([k,v])=>Array.isArray(v)?Array.isArray(found.values[k]):typeof found.values[k]===typeof v))throw Error("This preset is incompatible.");
                        reset(found.values);name.value=found.name;radiusOnly=false;dirty=true;render();showTab("0");
                        note("Review the preset, then save settings.");
                    }
                }
            }catch(err){note(err.message)}
        }
        const canvas=q("#btMap"),ctx=canvas.getContext("2d"),tiles=new Map();
        let zoom=1,field=null,markers=[],mapSession=null;
        let training=original.training??null,dungeonTraining=original.dungeonTraining??null,draft=null,drag=null,metres=1;
        const area=s=>s.dungeon?(dungeonTraining?.region===s.region?dungeonTraining.point:null):training;
        const dungeonName=id=>id>=0x8002&&id<=0x8007?"Jangan Cave · B"+(0x8008-id):
            ({32769:"Donwhang Stone Cave",32784:"Egypt Temple"})[id]||"Dungeon "+id;
        const setting=q("#btSet"),follow=q("#btFollow"),cancel=q("#btCancel");
        const shownCenter=s=>s.active?s.center:draft||area(s)||s.location;
        const formatPoint=p=>p.map(v=>Number(v.toFixed(1))).join(" / ");
        function areaInfo(s){
            const locked=!!(busy||stale||s.active||(s.dungeon&&!s.dungeonKey)||s.seq!==current.command);
            const center=shownCenter(s);
            const dist=Math.round(Math.hypot(center[0]-s.location[0],center[1]-s.location[1]));
            set("Center",(s.active?"Hunting":draft?"Preview":area(s)?"Saved":"Player")+" · "+formatPoint(center)+" · "+dist+" m away");
            setting.disabled=locked;follow.disabled=locked||(!area(s)&&!draft);cancel.hidden=!draft;cancel.disabled=locked;
            canvas.classList.toggle("btPan",!locked);
            set("AreaInfo",s.active?"Stop the hunt to change its center.":draft?"Press Set to save this center and radius.":s.dungeon?(area(s)?"Drag to move your dungeon center. Follow me clears it.":"Drag the floor under the circle and press Set, or start here. Gold shading shows nearby floor space.") :training?"Drag to change the saved area. Use Follow me to clear it.":"Drag the terrain under the circle and press Set. The blue dot is your character.");
        }
        const bound=(v,n)=>Math.max(-n*192,Math.min((n===135?121:36)*192-.1,Math.round(v*10)/10));
        function pan(point){
            if(!draft){button("start").disabled=true;button("offline").disabled=true;}
            draft=field.dungeon?point.map(v=>Math.max(-2457.5,Math.min(2457.5,Math.round(v*10)/10))):[bound(point[0],135),bound(point[1],92)];
            draw();areaInfo(field);
        }
        canvas.addEventListener("pointerdown",ev=>{
            if(ev.button!==0||!field||setting.disabled||drag)return;
            drag={id:ev.pointerId,x:ev.clientX,y:ev.clientY,origin:shownCenter(field),scale:metres};
            canvas.setPointerCapture(ev.pointerId);
        });
        canvas.addEventListener("pointermove",ev=>{
            if(!drag||drag.id!==ev.pointerId||!field||setting.disabled)return;
            const dx=ev.clientX-drag.x,dy=ev.clientY-drag.y;
            if(Math.abs(dx)+Math.abs(dy)<3&&!drag.moved)return;
            drag.moved=true;
            pan([drag.origin[0]-dx*drag.scale,drag.origin[1]+dy*drag.scale]);
        });
        for(const event of ["pointercancel","lostpointercapture","pointerup"])canvas.addEventListener(event,ev=>{
            if(ev.pointerId===drag?.id)drag=null;
        });
        canvas.addEventListener("keydown",ev=>{
            const delta={ArrowUp:[0,1],ArrowDown:[0,-1],ArrowLeft:[-1,0],ArrowRight:[1,0]}[ev.key];
            if(!delta||!field||setting.disabled)return;
            ev.preventDefault();
            pan(shownCenter(field).map((n,i)=>n+delta[i]*(ev.shiftKey?10:1)));
        });
        cancel.onclick=()=>{draft=null;render()};
        // Save only this center and radius. Other unsaved controls stay editable.
        async function saveCenter(point){
            if(setting.disabled||!field)return;
            const radius=q("[data-n=radius]");
            if(!radius.checkValidity()){showTab("0");radius.reportValidity();return}
            const onlyRadius=dirty&&radiusOnly;
            busy=true;epoch++;render();
            try{
                const change=field.dungeon?{dungeonTraining:point?{region:field.region,point,height:field.height}:null}:{training:point};
                const result=await api("botting",{op:"save",id:data.id,revision,settings:{...original,...change,radius:radius.valueAsNumber}});
                current=result;original=result.settings;revision=result.revision;
                training=original.training;dungeonTraining=original.dungeonTraining;draft=null;failed=false;if(onlyRadius)dirty=false;radiusOnly=false;
                note(point?"Training area saved.":"Hunt at your starting position.");
            }catch(err){set("AreaInfo",err.message);note(err.message)}
            finally{busy=false;render()}
        }
        setting.onclick=()=>saveCenter(shownCenter(field).map(v=>Math.round(v*10)/10));
        follow.onclick=()=>saveCenter(null);
        function paint(s){
            field=s?.location?s:null;
            q(".btRadar").hidden=!field;
            if(!field)return;
            areaInfo(s);
            set("MapTitle",s.dungeon?"Dungeon map":"Field map");
            set("Zone",s.dungeon?dungeonName(s.region)+" · "+formatPoint([s.height??0])+" m elevation":(s.town?"Town":"Wilderness")+" · "+s.region);
            const mobs=s.points.filter(p=>p[1]==="mob");
            set("MobCount",mobs.length+(mobs.length===1?" monster · ":" monsters · ")+mobs.filter(p=>p[5]).length+" hostile");
            set("DropCount",(s.points.length-mobs.length)+(s.points.length-mobs.length===1?" personal drop":" personal drops"));
            set("Position",s.location.map(Math.round).join("  /  ")+"   ·   "+(s.active?(s.huntRadius||current.settings.radius):q("[data-n=radius]").value)+" m");
            const effects=s.effects.map(([id,ms])=>(s.learned.find(a=>a[0]===id)?.[1]||"#"+id)+" "+(ms===4294967295?"active":Math.ceil(ms/1000)+"s"));
            set("Effects","Berserk "+s.rage+"/5  ·  Spirit "+(s.spirit?"equipped":"unavailable")+(effects.length?"  ·  "+effects.join("  ·  "):""));
            focus(mobs.find(p=>p[6]));draw();
        }
        function focus(p){
            const s=field;
            if(!s)return;
            if(!p)return set("Focus","Select a marker to inspect it. The gold circle covers hunting and pickup.");
            const distance=Math.round(Math.hypot(p[0][0]-s.location[0],p[0][1]-s.location[1]));
            const name=p[1]==="mob"?(s.nearby.find(a=>+a[0]===p[2])?.[1]||"Monster").replace(/^MOB_/,"").replaceAll("_"," "):itemName(s,p[2]);
            set("Focus",name+" #"+p[2]+" · "+distance+" m"+(p[1]==="mob"?" · "+num(p[3])+" / "+num(p[4])+" HP · rank "+p[7]:""));
        }
        function draw(){
            const s=field,w=canvas.clientWidth,h=canvas.clientHeight;
            if(!s||!root.isConnected||!w||!h)return;
            const ratio=Math.min(window.devicePixelRatio||1,2);
            canvas.width=Math.round(w*ratio);canvas.height=Math.round(h*ratio);
            ctx.scale(ratio,ratio);
            const radius=s.active?(s.huntRadius||current.settings.radius):Math.max(5,Math.min(100,+q("[data-n=radius]").value||30));
            const scale=Math.max(Math.max(w,h)/720,Math.min(w,h)*.40*zoom/radius);
            metres=1/scale;
            const [x,y]=s.active?s.location:shownCenter(s);
            const pt=([a,b])=>[w/2+(a-x)*scale,h/2-(b-y)*scale];
            const size=192*scale;
            ctx.fillStyle="#151510";ctx.fillRect(0,0,w,h);
            if(s.dungeon&&s.floor){
                const {origin,step,rows}=s.floor;
                const side=step*scale;
                const [left,bottom]=pt(origin);
                ctx.fillStyle="#493a23";
                for(let j=0;j<rows.length;j++){
                    for(let i=0;i<rows[j].length;i++)if(rows[j][i]==="1"){
                        ctx.fillRect(left+(i-.5)*side,bottom-(j+.5)*side,side+.5,side+.5);
                    }
                }
            }else if(!s.dungeon){
                const west=Math.max(0,Math.floor((x-w/2/scale)/192)+135),east=Math.min(255,Math.floor((x+w/2/scale)/192)+135);
                const south=Math.max(0,Math.floor((y-h/2/scale)/192)+92),north=Math.min(127,Math.floor((y+h/2/scale)/192)+92);
                for(let tx=west;tx<=east;tx++)for(let ty=south;ty<=north;ty++){
                    const id=tx+ty*256;
                    const [a,b]=pt([(tx-135)*192,(ty-91)*192]);
                    if(a>w||b>h||a+size<0||b+size<0)continue;
                    let img=tiles.get(id);
                    if(!img){
                        img=new Image();img.onload=draw;
                        img.src="/community/bot-map?id="+data.id+"&region="+id;
                        if(tiles.size>=48)tiles.delete(tiles.keys().next().value);
                        tiles.set(id,img);
                    }
                    if(img.complete&&img.naturalWidth)ctx.drawImage(img,a,b,size+1,size+1);
                }
            }
            ctx.fillStyle="rgba(5,6,4,.34)";ctx.fillRect(0,0,w,h);
            ctx.strokeStyle="rgba(255,244,224,.12)";
            const grid=scale*(scale>7?5:20);
            ctx.beginPath();
            for(let a=pt([0,0])[0]%grid;a<w;a+=grid){ctx.moveTo(a,0);ctx.lineTo(a,h)}
            for(let b=pt([0,0])[1]%grid;b<h;b+=grid){ctx.moveTo(0,b);ctx.lineTo(w,b)}
            ctx.stroke();
            const disc=(a,b,r,c,border)=>{ctx.beginPath();ctx.arc(a,b,r,0,2*Math.PI);ctx.fillStyle=c;ctx.fill();ctx.strokeStyle=border;ctx.stroke()};
            ctx.lineWidth=1.6;ctx.setLineDash([6,4]);disc(...pt(shownCenter(s)),radius*scale,"rgba(255,199,76,.07)","#ffd575");ctx.setLineDash([]);
            markers=[];
            for(const p of s.points){
                const loot=p[1]==="drop";
                if(!q(loot?"#btDrops":"#btMobs").checked)continue;
                const [a,b]=pt(p[0]);
                markers.push([a,b,p]);
                if(loot){
                    ctx.fillStyle="#7dfadd";ctx.fillRect(a-3,b-3,7,7);
                    ctx.strokeStyle="#102f28";ctx.strokeRect(a-3,b-3,7,7);
                }else{
                    if(p[6])disc(a,b,10,"transparent","#fff");
                    disc(a,b,p[7]?5:4,p[5]?"#ff574d":"#ffce65","#352211");
                }
            }
            disc(...pt(s.location),8,"#101219","#fff");disc(...pt(s.location),4,"#86deff","#86deff");
            if(!s.active){
                ctx.beginPath();
                for(const d of [-1,1]){
                    ctx.moveTo(w/2+d*5,h/2);ctx.lineTo(w/2+d*15,h/2);
                    ctx.moveTo(w/2,h/2+d*5);ctx.lineTo(w/2,h/2+d*15);
                }
                ctx.lineWidth=3;ctx.strokeStyle="#271801";ctx.stroke();
                ctx.lineWidth=1.5;ctx.strokeStyle="#ffdb82";ctx.stroke();
            }
        }
        canvas.addEventListener("pointermove",inspect);
        canvas.addEventListener("click",inspect);
        function inspect(ev){
            const dist=m=>Math.hypot(m[0]-ev.offsetX,m[1]-ev.offsetY);
            const nearest=markers.filter(m=>dist(m)<14).sort((a,b)=>dist(a)-dist(b))[0];
            focus(nearest?.[2]||field?.points.find(p=>p[6]));
        }
        for(const n of all(".btRadar input"))n.onchange=draw;
        const observer=new ResizeObserver(()=>root.isConnected?draw():observer.disconnect());
        observer.observe(canvas);
        const {e}=context;
        const itemName=(s,id,code)=>s?.names?.[id]||code?.replace(/^ITEM_/,"").replaceAll("_"," ")||"Item "+id;
        const table=(heads,body)=>"<table><thead><tr>"+heads.map(k=>"<th>"+k+"</th>").join("")+"</tr></thead><tbody>"+body.join("")+"</tbody></table>";
        for(const n of all("[data-ref]"))n.dataset.initial=original[n.dataset.ref]||0;
        function skills(s){
            const rows=s?.learned||[],book=q("#btBook"),stamp=JSON.stringify(rows);
            if(book.dataset.stamp!==stamp){
                book.dataset.stamp=stamp;
                book.innerHTML=!rows.length?"No learned skills reported.":table(["Skill","Type","Lv.","MP","Cooldown","Rotation"],rows.map(([id,name,type,lv,mp,ms])=>{
                    const add=type==="Attack"?"skills":["Buff","Support","Speed"].includes(type)?"buffSkills":"";
                    return `<tr><td>${e(name)} <small>#${id}</small></td><td>${e(type)}</td><td>${lv}</td><td>${mp}</td><td>${ms/1000}s</td><td>${add?'<button class="outline" data-add="'+add+'" data-id="'+id+'">+ '+(add==="skills"?"Attack":"Buff")+'</button>':"—"}</td></tr>`;
                }));
            }
            for(const n of all("[data-ref]")){
                const k=n.dataset.ref;
                const items=k==="speedDrug"?[...new Map((s?.speedDrugs||[]).map(([id])=>[id,[id,itemName(s,id)]] )).values()]:
                    rows.filter(a=>a[2]===(k==="imbue"?"Imbue":"Speed"));
                const stamp=JSON.stringify(items);
                if(n.dataset.initial===undefined&&(n.dataset.stamp===stamp||n===document.activeElement))continue;
                const id=Number(n.dataset.initial??n.value);
                delete n.dataset.initial;n.dataset.stamp=stamp;
                n.replaceChildren(new Option("Off",0),...items.map(([id,name])=>new Option(name+" · "+id,id)));
                if(id&&!items.some(a=>a[0]===id))n.add(new Option("Unavailable · "+id,id));
                n.value=id;
            }
        }
        function protection(s){
            for(const row of all("[data-dose]")){
                const bar=row.dataset.dose, picker=row.querySelector("select"),enabled=row.querySelector("input").checked;
                const items=new Map();
                for(const item of s?.bag||[])if(item.potion===bar){
                    const code=item.code||"";
                    const source=code.startsWith("ITEM_PRE_MALL_")?"Premium Silk":code.startsWith("ITEM_MALL_")?"Silk":"";
                    const label=itemName(s,item.id,code)+(source?" · "+source:"");
                    items.set(item.id,{label,qty:(items.get(item.id)?.qty||0)+item.count});
                }
                row.querySelector("output").textContent=row.querySelector("[type=range]").value+"%";
                row.classList.toggle("btOn",enabled);
                const id=Number(picker.dataset.selected??picker.value);
                const opts=[...items].map(([k,{label,qty}])=>[k,label+" · "+num(qty)+" left"]);
                const stamp=JSON.stringify([id,opts,!!s]);
                if(picker.dataset.selected===undefined&&(picker.dataset.stamp===stamp||document.activeElement===picker))continue;
                picker.dataset.stamp=stamp;delete picker.dataset.selected;
                picker.replaceChildren(new Option(!s?"Enter the world to choose":opts.length?"Select a potion":"No matching potions",0));
                for(const [item,title] of opts)picker.add(new Option(title,item));
                if(id&&!items.has(id))picker.add(new Option((current.saleNames?.[id]||"Item "+id)+(s?" · Out of stock":" · Offline"),id));
                picker.value=id;
            }
            const web=all("[data-dose] input:checked").length;
            set("PotionStatus",web&&s?.native&1&&!s.offline?"In-game Auto-Potion is on. Turn it off in the game to let the website manage online doses.":
                web?"Web slots apply during online and PLUS offline hunts. Empty slots never substitute another potion.":"Web slots are off. Enable a slot, choose a potion, then save before starting.");
        }
        let bagStamp="",questStamp="";
        function journals(s){
            const journal=q("#btJournal"),quests=s?.quests, stamp=JSON.stringify(quests);
            if(questStamp!==stamp){
                questStamp=stamp;
                const tab=q('[data-tab="10"]');
                tab.querySelector("small")?.remove();
                if(quests?.length){
                    const total=document.createElement("small");
                    total.textContent=quests.length;
                    tab.append(total);
                }
                journal.innerHTML=!quests?"Enter the world to load quest progress.":!quests.length?"No active quests.":
                    quests.map(row=>{
                        const goals=row.goals.map((g,i)=>{
                            const label=(g.label||"").replace(/<[^>]*>|\(?\s*%[0-9]*[duis]\s*\)?|\\n/g," ").replace(/\s*[:/]?\s*$/,"").trim()||"Objective "+(i+1);
                            return `<div class="btObjective"><span>${e(label)}</span><strong>${num(g.current)} / ${num(g.needed)}</strong>
                                <progress max="${Math.max(1,g.needed)}" value="${g.current}" aria-label="${e(label)}"></progress></div>`;
                        }).join("");
                        return `<section class="btQuest"><div class="btControls"><strong>${e(row.name)}</strong><small>Lv. ${row.level} · #${row.id}</small>
                            <b>${row.ready?"Ready to turn in":"In progress"}</b></div>${goals||"<small>See the in-game journal for instructions.</small>"}</section>`;
                    }).join("");
            }
            const rows=s?.bag,ids=[...sellIds],stock=q("#btStock");
            const supply=k=>+q('[data-supply="'+k+'"]').value;
            const keep=new Set([+q("[data-ref=speedDrug]").value,supply("arrows")?62:0]);
            for(const k of ["hp","mp","pill"])if(supply(k+"Qty"))keep.add(supply(k));
            for(const row of all("[data-dose]"))if(row.querySelector("input").checked)keep.add(+row.querySelector("select").value);
            const fingerprint=JSON.stringify([rows,ids,[...keep],current.saleNames,s?.names,busy,stale]);
            if(fingerprint===bagStamp)return;
            bagStamp=fingerprint;
            const scrolls=kind=>rows.reduce((total,row)=>total+(row.scroll===kind?row.count:0),0);
            q("#btTravel").textContent=rows?
                `In your bag · Standard ${scrolls("town")} · High-speed ${scrolls("fast")} · Reverse ${scrolls("reverse")}`:
                "Enter the world to see your scrolls.";
            const name=id=>itemName(s,id,current.saleNames?.[id]||rows?.find(row=>row.id===id)?.code);
            const locked=busy||stale?"disabled":"";
            q("#btRules").innerHTML=ids.length?ids.map(id=>`<button class="outline" type="button" data-forget="${id}" ${locked}>Remove ${e(name(id))} · #${id} ×</button>`).join(""):"No items selected.";
            let gold=0,stacks=0;
            stock.innerHTML=!rows?"Enter the world to see bag contents.":!rows.length?"Your bag is empty.":
                table(["Slot","Item","Qty","Gold each","Sell on loop"],rows.map(row=>{
                    const protectedBy=row.reason||(keep.has(row.id)?"Reserved supply":!row.unit?"Protected":"");
                    const selected=!protectedBy&&sellIds.has(row.id);
                    if(selected){gold+=row.unit*row.count;stacks++}
                    const title=name(row.id);
                    return `<tr><td>${row.slot}</td><td>${e(title)}${row.plus?" +"+row.plus:""} <small>#${row.id}</small></td>
                        <td>${num(row.count)}</td><td>${row.unit?num(row.unit):"—"}</td><td>${protectedBy?e(protectedBy):
                        `<label class="btCheck"><input type="checkbox" data-sell="${row.id}" ${selected?"checked":""} ${locked} aria-label="Sell ${e(title)} on town loops">Sell</label>`}</td></tr>`;
                }));
            set("Estimate",ids.length+" / 100 rules · "+stacks+" eligible stacks · "+num(gold)+" gold in this bag");
        }
        function shop(s,pending){
            const sale=s?.stall,goods=q("#btGoods"),stock=s?.inventory||[];
            button("stall").disabled=!!(busy||pending||stale||!s?.town||s.active||sale||!stock.length);
            button("close").disabled=busy||!sale||pending;
            set("ShopStatus",sale?sale.title+" · "+(sale.open?"Open":"Closed")+" · "+sale.visitors+" visitors":
                !s?"Enter the world to load your bag.":s.active?"Stop hunting before selling.":!s.town?"Return to town to open a stall.":s.state==="Inventory changed"?"Inventory changed. Review your listings.":s.stallMessage||"Select listings below.");
            const stamp=JSON.stringify([current.session,stock,sale?.listings]);
            if(goods.dataset.stamp===stamp)return;
            goods.dataset.stamp=stamp;
            if(sale){
                goods.innerHTML=table(["Listing","Qty","Total gold"],sale.listings.map(g=>`<tr><td>${e(itemName(s,g.id))}</td><td>${g.amount}</td><td>${num(g.price)}</td></tr>`));
                return;
            }
            if(!stock.length){goods.textContent="No eligible items available.";return}
            const prev=new Map(all("[data-token]").map(n=>[n.dataset.token,[n.querySelector("input").checked,n.querySelector(".btQty").value,n.querySelector(".btGold").value]]));
            goods.innerHTML=table(["Sell","Inventory","Qty","Total gold"],stock.map(g=>`<tr data-slot="${g.slot}" data-token="${e(g.token)}">
                <td><input aria-label="Sell slot ${g.slot}" type="checkbox"></td>
                <td>${e(itemName(s,g.id,g.code))}${g.plus?" +"+g.plus:""}<br><small>Slot ${g.slot} · ${num(g.count)} available</small></td>
                <td><input class="btQty" aria-label="Quantity slot ${g.slot}" type="number" min="1" max="${g.count}" value="1" required></td>
                <td><input class="btGold" aria-label="Gold slot ${g.slot}" type="number" min="1" max="1000000000" required></td></tr>`));
            for(const n of all("[data-token]")){
                const last=prev.get(n.dataset.token);
                if(last)[n.querySelector("input").checked,n.querySelector(".btQty").value,n.querySelector(".btGold").value]=last;
            }
        }
        function order(){
            const title=q("#btTitle").value.trim(),offline=q("#btDetach").checked,goods=[],summary=[];
            if(!/^[ -~]{1,48}$/.test(title))throw Error("Enter a stall name using plain English characters.");
            for(const n of all("[data-token]")){
                if(!n.querySelector("input").checked)continue;
                for(const input of n.querySelectorAll("input"))if(!input.reportValidity())return;
                const price=n.querySelector(".btGold").valueAsNumber,amount=n.querySelector(".btQty").valueAsNumber;
                goods.push({slot:+n.dataset.slot,token:n.dataset.token,amount,price});
                summary.push(amount+" × "+n.cells[1].innerText.split("\n")[0]+" · "+num(price)+" gold total");
            }
            if(!goods.length||goods.length>10)throw Error("Select 1 to 10 listings.");
            if(confirm("Open "+title+(offline?" and disconnect the game":"")+"?\n\n"+summary.join("\n")))return {title,offline,goods};
        }
        function render(){
            const r=current,s=failed?null:r.status,active=!!s?.active;
            if(field?.dungeonKey!==s?.dungeonKey||field?.dungeon&&current.session!==mapSession){
                draft=null;drag=null;
            }
            mapSession=current.session;
            const pending=s&&s.seq!==r.command;
            const ready=!busy&&!stale&&!dirty&&s&&!active&&!pending&&r.session;
            const needsLoop=s?.town&&(!original.training||!original.supply.enabled);
            button("start").disabled=!ready||!!s?.stall||!!needsLoop||!!draft||!!(s?.dungeon&&!s.dungeonKey);
            button("offline").disabled=button("start").disabled||!r.plus||(!s?.dungeon&&original.supply.enabled);
            button("stop").disabled=busy||!r.revision||(!pending&&!active&&!s?.stall&&!failed&&!!s);
            button("save").disabled=busy||stale||!!pending||(!dirty&&!!revision);
            button("reset").disabled=busy||!dirty;
            const label=failed?"Status unavailable":!r.revision?"New setup":!s?"Out of world":pending?"Command pending":s.stall?(s.stallOffline?"Offline stall":"Hosting stall"):(s.offline?"Offline hunt · ":"")+s.state;
            set("State",label);
            root.classList.toggle("btRunning",active);
            set("Hint",stale?"Settings changed elsewhere. Reload before making changes.":failed?"Could not sync with Rusty. Retrying…":
                !revision?"Save your settings once to link this character. You can configure it while logged out.":
                !s?"Enter the world and allow a few seconds for this character to connect.":
                pending?"Waiting for the game server…":s.stall?"Stall active. Close it here to end sales.":active?(s.offline?"Your character is hunting without a game window. Stop here to log out.":"Hunt running. Move in game or press Stop to end it.")+" Edits apply to the next hunt.":
                draft?"Press Set to save the new training area, or Cancel to keep your previous setup.":dirty?"Save your changes before starting.":s.dungeon?"Hunt on this dungeon floor. Town trips and automatic sales are paused. Leaving this map stops the hunt.":needsLoop?"In town, set a wilderness center on the map, enable Loop and save. Start hunt will shop and repair first.":original.supply.enabled?"Online supply loop enabled. Shopping and repairs spend character gold.":r.plus?"Premium Gold Time PLUS active. Hunt offline disconnects the game window.":"Online hunting available. Hunt offline requires active Premium Gold Time PLUS.");
            for(const k of ["HP","MP"]){
                const max=s?.["max"+k[0]+"p"],v=s?.[k.toLowerCase()];
                q("#bt"+k).value=max?v*100/max:0;
                set(k+"Text",max?num(v)+" / "+num(max):"—");
            }
            const ids=a=>a?.map(pair=>pair[1]).filter(Boolean).join(", ")||"—";
            choices("monsters",s?.nearby,"nearby monsters");choices("exclude",s?.nearby,"nearby monsters");
            choices("skills",s?.learned?.filter(a=>a[2]==="Attack"),"learned attacks");
            choices("buffSkills",s?.learned?.filter(a=>["Buff","Support","Speed"].includes(a[2])),"learned buffs");
            choices("items",s?.supplies,"inventory items");
            paint(s);
            skills(s);
            shop(s,pending);
            protection(s);
            journals(s);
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
            if(op==="close")op="stop";
            let stall;
            if(op==="stall"){
                try{stall=order();if(!stall)return}catch(e){note(e.message);return}
            }
            if(op==="reset")return reset();
            const dungeonKey=current.status?.dungeonKey;
            const loop=op==="start"&&!current.status?.dungeon&&original.supply.enabled;
            const confirmFinalSales=loop&&!!original.sellIds?.length;
            if(loop&&!confirm("Start with automatic resupply? This spends character gold on supplies and repairs. Travel uses the fastest town scroll first, including Silk, and restocks one standard scroll if empty."))return;
            if(confirmFinalSales&&!confirm("Automatic sales are FINAL. No buyback.\n\nSell every eligible stack of these items, including future pickups, at the blacksmith on every trip this hunt?\n\n"+original.sellIds.map(id=>(current.saleNames?.[id]||itemName(current.status,id))+" (#"+id+")").join(", ")))return;
            if(op==="offline"&&!window.confirm("Disconnect "+data.name+" and keep hunting? The character can die and lose XP. Hunting ends on Stop, session timeout or PLUS expiry."))return;
            busy=true;epoch++;render();
            try{
                const settings=op==="save"?collect():undefined;
                for(const n of all(".btGrid input,.btGrid select"))n.disabled=true;
                const result=await api("botting",{op,id:data.id,session:current.session,revision,command:current.command,settings,stall,confirmFinalSales,dungeonKey});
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
        root.addEventListener("change",ev=>{
            const id=+ev.target.dataset.sell;
            if(!id||busy||stale)return;
            if(ev.target.checked&&sellIds.size>=100){ev.target.checked=false;note("Remove a rule before adding another.");return}
            if(ev.target.checked)sellIds.add(id);else sellIds.delete(id);
            radiusOnly=false;dirty=true;note("Unsaved changes");render();
        });
        root.addEventListener("input",ev=>{if(!ev.target.matches("[data-dose] input,[data-dose] select,[data-list],[data-rank],[data-loot],[data-ref],[data-supply],[data-b],[data-n],[data-s]"))return;radiusOnly=ev.target.dataset.n==="radius"&&(!dirty||radiusOnly);dirty=true;note("Unsaved changes");render()});
        root.addEventListener("click",ev=>{
            const b=ev.target.closest("button");if(!b)return;
            if(b.dataset.forget&&!busy&&!stale){
                sellIds.delete(+b.dataset.forget);dirty=true;note("Unsaved changes");render();return;
            }
            if(b.dataset.scale){zoom=+b.dataset.scale===1?1:Math.max(.5,Math.min(5,zoom*+b.dataset.scale));draw()}
            if(b.dataset.add && !busy){
                const k=b.dataset.add,id=b.dataset.id;
                const field=q("[data-list="+k+"]"),list=field.value.split(/[\s,]+/).filter(Boolean);
                if(!list.includes(id))list.push(id);
                field.value=list.join(", ");
                if(k==="skills")q("[data-s=attack]").value="custom";
                else q("[data-b=buffs]").checked=true;
                field.dispatchEvent(new Event("input",{bubbles:true}));
            }
            if(b.dataset.tab)showTab(b.dataset.tab);
            if(b.dataset.preset)preset(b.dataset.preset);
            if(b.dataset.do)act(b.dataset.do);
        });
        async function sync(){
            if(!root.isConnected){observer.disconnect();return}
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
