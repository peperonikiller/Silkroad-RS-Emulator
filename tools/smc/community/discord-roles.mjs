// Opt in per guild. Only the three configured, unprivileged labels may be changed.
// Discord's member list requires Server Members Intent, even for REST access.
const labels={members:"Members",player:"Player",gm:"[GM]",staff:"Staff"};
export function validateRoles(ids,roles){
    const configured=Object.keys(labels).map(key=>ids[key]);
    if(new Set(configured).size!==4)throw Error("Duplicate Discord role");
    for(const [key,name] of Object.entries(labels)){
        const role=roles.find(r=>r.id===ids[key]);
        if(!role||role.name!==name||role.managed||(key!=="staff"&&role.permissions!=="0"))
            throw Error("Check configured Discord roles");
    }
}
export async function syncRoles({ids,roles,list,linked,set,stopped=()=>false}){
    validateRoles(ids,roles);
    let after="0";
    while(!stopped()){
        const page=await list(after);
        const people=page.filter(m=>m.user&&!m.user.bot&&!m.user.system&&!m.pending);
        const players=await linked(people.map(m=>m.user.id));
        for(const {user,roles:current} of people){
            const desired=[[ids.player,players.has(user.id)],[ids.gm,current.includes(ids.staff)],[ids.members,true]];
            for(const [role,wanted] of desired){
                if(stopped())return;
                if(current.includes(role)===wanted)continue;
                // Change a single role so concurrent moderator assignments survive.
                try{await set(user.id,role,wanted)}
                catch(error){if(error.code===10007)break;throw error}
            }
        }
        if(page.length<1000)return;
        const next=page.at(-1).user.id;
        if(BigInt(next)<=BigInt(after))throw Error("Invalid Discord member cursor");
        after=next;
    }
}

export function startRoleSync({ids,client,Routes,guild,pool,report}){
    let stopped=false,timer;
    async function refresh(){
        try{
            await syncRoles({
                ids,stopped:()=>stopped,roles:await client.rest.get(Routes.guildRoles(guild)),
                list:after=>client.rest.get(Routes.guildMembers(guild),{query:new URLSearchParams({limit:"1000",after})}),
                async linked(users){
                    if(!users.length)return new Set();
                    const {rows}=await pool.query("SELECT discord_id FROM road_discord WHERE discord_id=ANY($1::text[])",[users]);
                    return new Set(rows.map(r=>r.discord_id));
                },
                set:(user,role,wanted)=>client.rest[wanted?"put":"delete"](Routes.guildMemberRole(guild,user,role),
                    {reason:"RustyRoad membership and linked account sync"})
            });
        }catch{if(!stopped)report()}
        if(!stopped){timer=setTimeout(refresh,30000);timer.unref()}
    }
    refresh();
    return ()=>{stopped=true;clearTimeout(timer)};
}
