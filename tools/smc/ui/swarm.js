(()=>{
    const form=$("swarmForm"), scenario=$("swarmScenario"), enabled=$("swarmEnabled");
    const fields=["players","seconds","rate","interval"];
    const field=k=>$("swarm"+k[0].toUpperCase()+k.slice(1));
    let state,modified=false,busy=false,reading=false,epoch=0;
    const selected=()=>scenario.selectedOptions[0].textContent;
    function controls(){
        const active=!!state?.active;
        $("swarmStart").disabled=busy||active||modified||!state?.settings.enabled||!state.installed;
        $("swarmStop").disabled=!active;
        $("swarmSave").disabled=busy||!state||!modified||(active&&enabled.checked);
        for(const el of [scenario,...fields.map(field)])el.disabled=active;
        text("swarmHint",({
            crowd:"Move around Jangan near the Arena Manager. Each character signs into the local game agent and exchanges movement updates.",
            apply:"Choose an even roster of 2–64 fighters. Each guild has at least seven members. Only the two guild masters sign in and apply during registration. Each can spend 2,500,000 gold from its one-time test balance.",
            siege:"Send an even group of 2–64 fighters during Bandit Fortress War after applying. Fighters try the field gate and basic attacks against visible rivals. No structure capture routine.",
        })[scenario.value]||"Start during registration. Allow enough time for the match. Characters try to register once and use basic attacks on visible Swarm players after transfer. Normal team and event rules apply.");
    }
    function render(data,reset){
        const r=data.run;
        if(reset||!state||!modified){
            enabled.checked=data.settings.enabled;
            scenario.value=data.settings.scenario;
            for(const k of fields)field(k).value=data.settings[k];
            modified=false;
            state=data;
        }else{
            state.active=data.active;
            if(state.revision!==data.revision)text("swarmNotice","Another admin changed settings. Reload before saving.");
        }
        text("swarmOnline",r?.online||0);
        text("swarmJoined",(r?.joined||0)+" / "+(r?.attempts||0));
        text("swarmFailed",r?.failed||0);
        text("swarmLatency",r?.joined?r.loginMs+" ms":"—");
        text("swarmState",r?r.stage[0].toUpperCase()+r.stage.slice(1):data.settings.enabled?"Ready":"Disabled");
        if(r){
            const label=Array.from(scenario.options).find(o=>o.value===r.scenario)?.textContent;
            text("swarmTimer",r.runningAt?Math.max(0,Math.floor(((r.ended||Date.now())-r.runningAt)/1000))+" / "+r.seconds+" s":"");
            text("swarmReport",label+" · "+r.players+" players · "+(r.actions||0)+" actions · "+(r.moves||0)+" movement updates received");
            text("swarmResult",r.reason||((r.accepted||0)+" accepted · "+(r.rejected||0)+" refused · "+(r.transfers||0)+" zone transfers"));
        }
        if(!data.installed)text("swarmNotice","Install the Swarm runner on the console host first.");
        controls();
    }
    window.loadSwarm=async(reset=false)=>{
        if(busy||reading)return;
        const id=epoch;
        reading=true;
        try{const data=await api("swarm");if(epoch===id)render(data,reset);}
        catch(e){text("swarmNotice",e.message);}
        finally{reading=false;}
    };
    async function change(action){
        if(!state||busy)return;
        const settings={enabled:enabled.checked,scenario:scenario.value};
        for(const k of fields)settings[k]=field(k).valueAsNumber;
        if(action==="start"&&!confirm("Start "+selected()+" on Rusty for "+settings.seconds+" seconds with "+settings.players+" players?\n\n"+$("swarmHint").textContent+"\n\nResults, rewards, standings and ownership changes persist."))return;
        busy=true;
        epoch++;
        controls();
        try{
            const data=await api("swarm","POST",{action,revision:state.revision,settings,confirm:scenario.value});
            text("swarmNotice",action==="save"?"Settings saved.":"");
            render(data,true);
        }catch(e){text("swarmNotice",e.message);}
        finally{busy=false;controls();}
    }
    form.oninput=()=>{modified=true;text("swarmNotice","Unsaved settings");controls();};
    form.onsubmit=e=>{e.preventDefault();change("save");};
    $("swarmStart").onclick=()=>change("start");
    $("swarmStop").onclick=()=>change("stop");
    $("swarmReload").onclick=()=>{if(!modified||confirm("Discard unsaved settings?"))window.loadSwarm(true);};
})();
