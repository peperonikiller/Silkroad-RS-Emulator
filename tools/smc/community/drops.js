export function page(heading) {
    return heading("Monster drops","Game economy","") + `
    <div id="dropLab">
        <section class="card">
            <h2>Find a monster</h2>
            <form data-op="monsters"><div class="spread"><label>Name, code or ID
                <input name="term" placeholder="Tiger Girl" maxlength="64" required></label>
                <button>Search monsters</button></div></form>
            <div id="monsterHits"></div>
        </section>
        <p id="dropStatus" role="status" aria-live="polite"></p>
        <div id="dropPlan"></div>
    </div>`;
}

export function mount(main,{api,e,num,toast}) {
    const lab=main.querySelector("#dropLab");
    const el=id=>lab.querySelector("#"+id);
    let plan, busy=false;
    const hits=(list,kind)=>list.length?`<label>${kind==="view"?"Monster":"Ground item"} · first ${list.length} matches
        <select name="id" required><option value="">Select a result</option>${list.map(i=>
        `<option value="${i.id}">#${i.id} · ${e(i.name)}${i.name!==i.code?" · "+e(i.code):""}</option>`).join("")}</select></label>`:"<p>No matches. Try a shorter search or a reference ID.</p>";
    const odds=ppm=>ppm/10000;
    const table=(title,items)=>`<details><summary>${title} · ${items.length}</summary>
        <div class="auditScroll"><table class="auditTable"><tbody>${items.map(([k,v])=>
        `<tr><td>${e(k)}</td><td>${num(v)}</td></tr>`).join("")}</tbody></table></div></details>`;
    function render(data){
        plan=data;
        const c=data.coverage;
        el("dropPlan").innerHTML=`
            <article class="card"><div class="spread"><h2>${e(data.name)}</h2><strong>Lv ${data.level} · ${e(data.rank)}</strong></div>
            <small>#${data.monster} · ${e(data.code)}</small>
            <p>Base gold per pile · ${c.gold?c.gold.map(num).join(" – "):"None"} &nbsp; World rate · ×${data.rate}
            &nbsp; Level gap · +${data.gap}</p>
            <p>${c.equipment?"Level-based equipment":"No level-based equipment"} · ${c.extra_groups} extra groups
            ${c.personal?" · Personal rewards":""}</p>
            ${c.respawn_tiers.length?"<p>World bonus thresholds in seconds · "+c.respawn_tiers.map(num).join(", ")+"</p>":""}
            <details><summary>Assigned gear and consumables · ${c.assigned_gear.length+c.consumables.length}</summary>
            <p>Includes conditional pools and saved additions. Region and eligibility still apply.</p>
            <div class="auditScroll">${[...c.assigned_gear,...c.consumables].map(x=>e(x)).join("<br>")}</div></details>
            </article>
            <div class="columns panelgap">
            <section class="card"><h2>Simulate kills</h2>
            <p>Tests the saved configuration. No items, XP or gold are awarded. Quest and seasonal scripts run separately.</p>
            <form data-op="simulate">
            <div class="columns">
            <label>Kills<input type="number" name="kills" required min="1" max="50000" value="10000"></label>
            <label>Killer level<input type="number" name="level" required min="1" max="${data.cap}" value="${Math.min(data.cap,data.level)}"></label>
            <label>Region ID<input type="number" name="region" min="0" max="65535" placeholder="Both origins"></label>
            <label>Mean respawn (s)<input type="number" required name="seconds" min="0" max="604800" value="0"></label>
            </div>
            <label class="remember"><input type="checkbox" name="summoned">Summoned by another monster</label>
            <button>Run simulation</button></form>
            <div id="dropResults" aria-live="polite"></div></section>
            <section class="card"><h2>Additional drops</h2>
            <p>Each item rolls once per eligible kill. These changes take effect on the next agent start. Reference tables stay intact.</p>
            ${data.additions.length?data.additions.map(i=>`<p class="spread"><span>${e(i.name)} · ${odds(i.ppm)}%</span>
                <button type="button" data-edit="${i.id}">Edit</button></p>`).join(""):"<p>No additional drops saved.</p>"}
            <form data-op="items"><label>Item name, code or ID<input name="term" maxlength="64" required></label>
            <button>Search items</button></form>
            <form data-op="save" hidden method="post"><div id="itemHits"></div>
            <fieldset hidden><legend>Per-kill roll</legend>
            <label>Chance (%)<input name="percent" type="number" min="0" max="100" step="0.0001" required></label>
            <small>Set an existing chance to zero to remove it.</small>
            <label>Admin password<input name="current" autocomplete="current-password" type="password" required></label>
            <button>Save for next start</button></fieldset></form>
            </section></div>`;
    }
    function choose(select){
        const form=select.form;
        const row=plan.additions.find(i=>i.id===Number(select.value));
        form.querySelector("fieldset").hidden=!select.value;
        form.elements.percent.value=row?odds(row.ppm):"";
        form.elements.current.value="";
    }
    lab.addEventListener("change",ev=>{
        const target=ev.target;
        if(target.name==="id"&&target.form.dataset.op==="save")choose(target);
        if(target.name==="summoned"){
            target.form.elements.seconds.value=0;
            target.form.elements.seconds.disabled=target.checked;
        }
    });
    lab.addEventListener("click",ev=>{
        const id=Number(ev.target.dataset.edit);
        if(!id||busy)return;
        const selected=plan.additions.find(i=>i.id===id);
        el("itemHits").innerHTML=hits([selected],"save");
        const select=el("itemHits").querySelector("select");
        select.form.hidden=false;
        select.value=id;
        choose(select);
        select.form.elements.percent.focus();
    });
    lab.addEventListener("submit",async ev=>{
        ev.preventDefault();
        ev.stopPropagation();
        if(busy)return;
        const form=ev.target,action=form.dataset.op;
        const f=Object.fromEntries(new FormData(form)),monster=plan?.monster;
        const call=args=>api("drops",{action,...args});
        busy=true;
        lab.inert=true;
        el("dropStatus").textContent="Checking drop tables…";
        try{
            if(action==="monsters"){
                const {hits:list}=await call({term:f.term});
                el("monsterHits").innerHTML=list.length?`<form data-op="view">${hits(list,"view")}<button>Load table</button></form>`:hits(list);
                plan=null;
                el("dropPlan").replaceChildren();
            }else if(action==="view"){
                render(await call({monster:Number(f.id)}));
            }else if(action==="items"){
                const {hits:list}=await call({term:f.term});
                const section=el("itemHits");
                section.innerHTML=hits(list,"save");
                section.closest("form").hidden=false;
                section.closest("form").querySelector("fieldset").hidden=true;
                section.closest("form").elements.current.value="";
            }else if(action==="simulate"){
                el("dropResults").replaceChildren();
                const r=await call({monster,kills:+f.kills,level:+f.level,region:f.region?+f.region:null,seconds:Number(f.seconds||0),summoned:!!f.summoned});
                el("dropResults").innerHTML=`<h3>${num(r.kills)} kills</h3>
                ${r.eligible?"":"<p>Level gap blocks ordinary loot.</p>"}
                <p>${num(r.gold)} gold · ${num(r.gear)} equipment · ${num(r.empty)} without ground loot</p>
                ${table("Ground items",Object.entries(r.ground))}${table("Personal items",Object.entries(r.personal))}`;
            }else if(action==="save"){
                form.elements.current.value="";
                const item=Number(f.id),previous=plan.additions.find(i=>i.id===item)?.ppm||0;
                render(await call({monster,item,previous,ppm:Math.round(+f.percent*10000),current:f.current}));
                toast("Saved for the next agent start.");
            }
            el("dropStatus").textContent="";
        }catch(err){el("dropStatus").textContent=err.message;toast(err.message)}
        finally{busy=false;lab.inert=false}
    });
}
