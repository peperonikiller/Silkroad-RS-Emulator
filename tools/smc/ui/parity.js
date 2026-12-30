// The console calls loadParity after sign-in and when changing tabs. Keep the
// displayed snapshot until an explicit reload so polling cannot erase edits.
(()=>{
    const repo="https://github.com/peperonikiller/Silkroad-RS-Emulator";
    const pageSize=12, form=$("parityForm"), dialog=$("parityDialog");
    const field=name=>form.elements.namedItem(name);
    const search=$("paritySearch"), phase=$("parityPhase"), scope=$("parityScope"), status=$("parityStatus");
    let data, currentId, page=0, attempted=false, loading=false;
    function node(tag,value,cls){
        const el=document.createElement(tag);
        if(value!=null)el.textContent=value;
        if(cls)el.className=cls;
        return el;
    }
    function link(path,label){
        const a=node("a",label+" ↗");
        a.href=repo+path;
        a.target="_blank";
        a.rel="noopener";
        return a;
    }
    function choices(el,list,label){
        const before=el.value;
        el.replaceChildren(...list.map(v=>new Option(v,v)));
        if(label)el.add(new Option(label,""),0);
        if(label||list.includes(before))el.value=before;
    }
    function summary(){
        text("parityMilestone","Verified "+data.milestone);
        const base=data.rows.filter(row=>row.scope===data.milestone);
        const count=s=>base.filter(row=>row.status===s).length;
        text("parityTotal",count("Verified")+" of "+base.length+" checks");
        text("parityBaseline","Source snapshot · "+data.baseline.slice(0,8));
        $("parityAudit").href=repo+"/blob/main/docs/parity-audit.md";
        $("parityBreakdown").replaceChildren(...data.statuses.filter(s=>s!=="Custom").map(s=>{
            const button=node("button",null,"parityTag "+s);
            button.type="button";
            button.append(node("strong",count(s)),node("span",s));
            button.onclick=()=>{
                clearFilters();
                scope.value=data.milestone;
                status.value=s;
                filter();
            };
            return button;
        }));
        choices(phase,data.phases,"All phases");
        choices(scope,[...new Set(data.rows.map(row=>row.scope))],"All scopes");
        choices(status,data.statuses,"All statuses");
    }
    function render(){
        const query=search.value.trim().toLowerCase();
        const filtered=data.rows.filter(r=>
            (!phase.value||data.phases[r.phase-1]===phase.value)&&(!scope.value||r.scope===scope.value)&&
            (!status.value||r.status===status.value)&&
            [r.id,r.name,r.path,r.ref,r.owner,r.next,r.pr?"#"+r.pr:"",r.test,r.evidence].join(" ").toLowerCase().includes(query));
        const pages=Math.ceil(filtered.length/pageSize);
        page=Math.min(page,Math.max(0,pages-1));
        const start=page*pageSize, shown=filtered.slice(start,start+pageSize);
        text("parityCount",shown.length?(start+1)+"–"+(start+shown.length)+" of "+filtered.length+" checks":"No checks match. Clear filters to see all checks.");
        $("parityRows").replaceChildren(...shown.map(r=>{
            const button=node("button",null,"parityRow");
            button.type="button";
            const name=node("div");
            name.append(node("small","Phase "+r.phase+" · "+r.scope),node("strong",r.name));
            const detail=node("span",r.next||r.test);
            const meta=node("div");
            meta.append(node("span",r.status,"parityTag "+r.status),node("span",r.owner||"Unassigned"));
            button.append(name,detail,meta,node("span","›","parityArrow"));
            button.onclick=()=>open(r);
            return button;
        }));
        $("parityPager").hidden=pages<=1;
        text("parityNumber","Page "+(page+1)+" of "+pages);
        $("parityPrev").disabled=page===0;
        $("parityNext").disabled=page+1>=pages;
    }
    function filter(){page=0;render()}
    function clearFilters(){search.value=phase.value=scope.value=status.value=""}
    search.oninput=filter;
    phase.onchange=scope.onchange=status.onchange=filter;
    $("parityClear").onclick=()=>{clearFilters();filter()};
    for(const [id,delta] of [["parityNext",1],["parityPrev",-1]]){
        $(id).onclick=()=>{page+=delta;render();$("parityRows").firstElementChild?.focus()};
    }
    const hints={
        Missing:"The action has no working implementation.",
        Partial:"The action has known gaps or differences.",
        Implemented:"Code exists. Record a reproducible test before promoting.",
        Tested:"Record a revision and result. Isolated tests alone cannot establish parity.",
        Verified:"Include reference conditions and results for both servers, including reconnect or other players when relevant.",
        Custom:"RustyRoad-specific. Excluded from official comparisons."
    };
    function requirements(){
        const value=field("status").value, verified=value==="Verified";
        $("parityCompare").hidden=!verified;
        field("compared").required=field("evidence").required=verified;
        field("revision").required=field("test").required=verified||value==="Tested";
        field("next").required=!verified;
        text("parityHint",hints[value]);
    }
    field("status").onchange=()=>{field("compared").checked=false;requirements()};
    function open(r){
        currentId=r.id;
        text("parityContext",data.phases[r.phase-1]+" · "+r.scope);
        text("parityName",r.name);
        const file=(path,label)=>link("/blob/"+data.baseline+"/"+path,label);
        const links=[file(r.path,"Source"),file(r.ref,"Reference"),link("/issues/54","Contributors")];
        if(r.note)links.push(file(r.note,"Test note"));
        if(r.pr)links.push(link("/pull/"+r.pr,"PR #"+r.pr));
        $("parityLinks").replaceChildren(...links);
        text("parityHistory","Baseline · "+r.original+(r.updated?"   /   Reviewed "+new Date(r.updated).toLocaleString():""));
        choices(field("status"),data.statuses.filter(s=>(r.scope==="Custom")===(s==="Custom")));
        for(const key of ["status","owner","pr","revision","next","test","evidence"])field(key).value=r[key]??"";
        field("compared").checked=false;
        text("parityError","");
        requirements();
        dialog.showModal();
        dialog.scrollTop=0;
    }
    $("parityCancel").onclick=()=>dialog.close();
    dialog.oncancel=e=>{if($("paritySave").disabled)e.preventDefault()};
    form.onsubmit=async e=>{
        e.preventDefault();
        if($("paritySave").disabled)return;
        const values=Object.fromEntries(new FormData(form));
        values.pr=values.pr?Number(values.pr):null;
        values.compared=field("compared").checked;
        const controls=[...form.elements];
        for(const control of controls)control.disabled=true;
        try{
            data=await api("parity","PUT",{...values,id:currentId,version:data.version});
            dialog.close();
            summary();
            render();
            text("parityNotice","Saved · "+$("parityName").textContent);
        }catch(error){text("parityError",error.message)}
        finally{for(const control of controls)control.disabled=false}
    };
    window.loadParity=async(force=false)=>{
        if(loading||(!force&&attempted))return;
        loading=attempted=true;
        $("parityReload").disabled=true;
        $("parityContent").hidden=true;
        text("parityNotice","Loading reviews…");
        try{
            data=await api("parity");
            summary();
            render();
            $("parityContent").hidden=false;
            text("parityNotice","");
        }catch(error){text("parityNotice","Could not load reviews. "+error.message)}
        finally{loading=false;$("parityReload").disabled=false}
    };
    $("parityReload").onclick=()=>window.loadParity(true);
})();
