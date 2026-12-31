import {randomBytes} from "node:crypto";
import {requireThat,InputError} from "./accounts.mjs";

const valid=id=>typeof id==="string" && /^[1-9]\d{16,19}$/.test(id);
const lifetime=5*60_000;
const cookie="__Host-rr-discord";
const nonce=()=>randomBytes(32).toString("base64url");
const binding=req=>(req.headers.cookie||"").split(/;\s*/).find(x=>x.startsWith(cookie+"="))?.slice(cookie.length+1);
function bind(res,value){
    res.setHeader("Set-Cookie",cookie+"="+value+"; HttpOnly; Secure; Path=/; SameSite=Strict; Max-Age=300");
}

export function discordAuth({pool,host,users,settings,request=fetch,now=Date.now}){
    const redirect_uri="https://"+host+"/community/discord/callback";
    const pending=new Map();
    async function identity(config,code){
        const body=new URLSearchParams({grant_type:"authorization_code",client_id:config.app,
            client_secret:config.secret,redirect_uri,code});
        const opts=()=>({signal:AbortSignal.timeout(7500),redirect:"error"});
        try{
            const token=await request("https://discord.com/api/v10/oauth2/token",{...opts(),method:"POST",body});
            if(!token.ok)throw Error();
            const {access_token}=await token.json();
            if(!access_token)throw Error();
            const result=await request("https://discord.com/api/v10/users/@me",{...opts(),headers:{authorization:"Bearer "+access_token}});
            if(!result.ok)throw Error();
            const {id}=await result.json();
            if(!valid(id))throw Error();
            return id;
        }catch{throw new InputError(400,"Discord authorization failed. Please try again.")}
    }
    return {
        async summary(user,secure){
            if(!secure||!settings())return null;
            if(!user)return {linked:false};
            const {rows:[link]}=await pool.query("SELECT discord_id FROM road_discord WHERE user_id=$1",[user.id]);
            return {linked:!!link,suffix:link?.discord_id.slice(-4)};
        },
        async post(path,b,u,req,res,secure){
            const config=settings();
            requireThat(secure&&config,"Discord is unavailable.",503);
            if(path==="discord/finish"){
                const ticket=pending.get(b.state);
                requireThat(ticket&&ticket.key===binding(req)&&ticket.until>now()&&ticket.owner===(u?.id??null)
                    &&ticket.session===users.sessionKey(req),"Sign-in expired. Please start again.",403);
                pending.delete(b.state);
                requireThat(typeof b.code==="string"&&b.code.length>0&&b.code.length<512,"Discord authorization was cancelled.");
                const discord=await identity(config,b.code);
                if(ticket.owner!==null){
                    requireThat((await users.current(req,true))?.id===ticket.owner,"Please sign in again.",401);
                    const result=await pool.query("INSERT INTO road_discord(user_id,discord_id) VALUES($1,$2) ON CONFLICT DO NOTHING",[ticket.owner,discord]);
                    requireThat(result.rowCount===1,"One of these accounts is already linked. Unlink it before trying again.",409);
                }else await users.discordLogin(req,res,discord);
                return {ok:true};
            }
            requireThat(path==="discord/start"||path==="discord/unlink","Invalid request.");
            if(u){
                await users.confirmPassword(u,b.current);
                if(path==="discord/unlink"){
                    await pool.query("DELETE FROM road_discord WHERE user_id=$1",[u.id]);
                    users.revokeDiscord(u.id);
                    return {ok:true};
                }
                requireThat(b.intent==="link"&&!(await this.summary(u,true)).linked,"Account already linked.",409);
            }else requireThat(path==="discord/start"&&b.intent==="login","Please sign in first.",401);
            for(const [key,item] of pending)if(item.until<=now())pending.delete(key);
            requireThat(pending.size<2000,"Try again later.",429);
            const state=nonce(),key=nonce();
            pending.set(state,{key,until:now()+lifetime,session:users.sessionKey(req),owner:u?.id??null});
            bind(res,key);
            const query=new URLSearchParams({response_type:"code",client_id:config.app,scope:"identify",redirect_uri,state,prompt:"consent"});
            return {url:"https://discord.com/oauth2/authorize?"+query};
        }
    };
}
