import { randomBytes,createHash,timingSafeEqual } from "node:crypto";
import bcrypt from "bcryptjs";

export class InputError extends Error {
    constructor(status,message) {super(message);this.status=status}
}
export function requireThat(ok,message="Check the submitted values.",status=400){
    if(!ok)throw new InputError(status,message);
}
export function field(v,min,max){
    requireThat(typeof v==="string" && v.trim().length>=min && v.trim().length<=max && !/[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]/.test(v));
    return v.trim();
}
export function email(input){
    const v=field(input,5,254).toLowerCase(), [user,domain]=v.split("@");
    requireThat(/^[a-z0-9.!#$%&'*+/=?^_`{|}~-]{1,64}@[a-z0-9.-]+$/.test(v) && !user.startsWith(".") && !user.endsWith(".") &&
        !v.includes("..") && domain.includes(".") && domain.split(".").every(d=>/^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$/.test(d)),
        "Enter a valid email address.");
    return v;
}
function existing(v){
    requireThat(typeof v==="string" && v.length>0 && Buffer.byteLength(v)<=72 && !v.includes("\0"));
    return v;
}
function password(v){
    requireThat(typeof v==="string" && /^[!-~]{8,32}$/.test(v),"Use 8–32 visible letters, numbers or symbols without spaces.");
    return v;
}
const digest=v=>createHash("sha256").update(v).digest("hex");
const fresh=()=>randomBytes(32).toString("hex");
export async function transaction(pool,fn){
    const c=await pool.connect();
    try{await c.query("BEGIN");const data=await fn(c);await c.query("COMMIT");return data}
    catch(e){await c.query("ROLLBACK").catch(()=>{});throw e}
    finally{c.release()}
}
const accountFields=`u.id,u.username,u.password,(u.passcode IS NOT NULL) AS "hasPasscode",a.email,a.is_admin AS admin,a.verified`;
const credentials=`SELECT ${accountFields}
    FROM road_accounts a JOIN users u ON u.id=a.user_id AND lower(u.email)=a.email `;
const cookieName=secure=>secure?"__Host-rr":"rr_local";
const denied="Check your sign-in details.";
const duplicate="Unable to use those details. If you already play, use Link game account.";
export function accounts(pool,mail,history){
    const sessions=new Map();
    const fallback=bcrypt.hashSync(fresh(),12);
    const keyOf=(req,secure)=>digest((req.headers.cookie||"").split(/;\s*/).find(v=>v.startsWith(cookieName(secure)+"="))?.split("=")[1]||"");
    async function issue(res,secure,id,hash,remember=false,discord=null){
        const seconds=remember&&secure?2592000:86400;
        const token=fresh();
        if(id!==null){
            if(remember&&secure){
                await pool.query("DELETE FROM road_remember WHERE expires<=now()");
                await pool.query("INSERT INTO road_remember(token_digest,account,password_digest,expires) VALUES($1,$2,$3,now()+interval '30 days')",[digest(token),id,digest(hash)]);
            }else{
                if(sessions.size>=5000)sessions.delete(sessions.keys().next().value);
                sessions.set(digest(token),{id,hash:digest(hash),secure,discord,until:Date.now()+seconds*1000});
            }
        }
        res.setHeader("Set-Cookie",cookieName(secure)+"="+(id===null?"":token)+"; Path=/; HttpOnly; SameSite=Strict; Max-Age="+(id===null?0:seconds)+(secure?"; Secure":""));
    }
    function revoke(id){for(const [k,s] of sessions)if(s.id===id)sessions.delete(k)}
    async function current(req,secure){
        const key=keyOf(req,secure);
        const s=sessions.get(key);
        if(!s){
            if(!secure||key===digest(""))return null;
            // Keep remembered sessions authoritative in PostgreSQL. A logout in
            // another process or a credential change takes effect on the next read.
            const {rows:[user]}=await pool.query(`SELECT r.password_digest,${accountFields} FROM road_remember r
                JOIN users u ON u.id=r.account JOIN road_accounts a ON a.user_id=u.id AND lower(u.email)=a.email
                WHERE r.token_digest=$1 AND r.expires>now()`,[key]);
            if(!user||digest(user.password)!==user.password_digest)return null;
            delete user.password_digest;
            delete user.password;
            return user;
        }
        if(s.secure===secure && s.until>Date.now() && (!s.idle || s.idle>Date.now())){
            const {rows:[user]}=await pool.query(credentials+"WHERE u.id=$1",[s.id]);
            if(user && s.discord){
                const link=await pool.query("SELECT 1 FROM road_discord WHERE user_id=$1 AND discord_id=$2",[s.id,s.discord]);
                if(!link.rowCount){sessions.delete(key);return null}
                // Administrative access always requires the site's password.
                user.admin=false;
            }
            if(user && digest(user.password)===s.hash){s.idle=Date.now()+(user.admin?60:240)*60000;delete user.password;return user}
        }
        sessions.delete(key);return null;
    }
    async function signup(body){
        const address=email(body.email),login=field(body.login,3,16);
        requireThat(/^[A-Za-z0-9_]{3,16}$/.test(login),"Game logins use 3–16 letters, digits or underscores.");
        const linking=body.link===true;
        const pass=linking?existing(body.password):password(body.password);
        const newHash=linking?null:await bcrypt.hash(pass,12);
        return transaction(pool,async db=>{
            await db.query("SELECT pg_advisory_xact_lock(hashtext($1))",[address]);
            const {rows:matches}=await db.query("SELECT id,password,email,username FROM users WHERE lower(username)=lower($1) FOR UPDATE",[login]);
            const account=matches[0];
            if(linking){
                const ok=await bcrypt.compare(pass,account?.password||fallback);
                requireThat(ok && matches.length===1 && (!account.email || account.email.toLowerCase()===address),denied,401);
            }else requireThat(!matches.length,duplicate,409);
            const taken=await db.query("SELECT 1 FROM users WHERE lower(email)=$1 AND id<>$2",[address,account?.id??-1]);
            requireThat(!taken.rowCount,duplicate,409);
            const {rows:[user]}=linking
                ?await db.query("UPDATE users SET email=$1 WHERE id=$2 RETURNING id,password",[address,account.id])
                :await db.query("INSERT INTO users(username,password,email) VALUES($1,$2,$3) RETURNING id,password",[login,newHash,address]);
            await db.query("INSERT INTO road_accounts(user_id,email) VALUES($1,$2)",[user.id,address]);
            return user;
        });
    }
    async function send(user,action){
        const token=fresh();
        const saved=await pool.query(`INSERT INTO road_mail(user_id,action,digest,expires) VALUES($1,$2,$3,now()+interval '20 minutes')
            ON CONFLICT (user_id,action) DO UPDATE SET digest=excluded.digest,expires=excluded.expires
            WHERE road_mail.expires<now()+interval '19 minutes'`,[user.id,action,digest(token)]);
        if(!saved.rowCount)return;
        try{await mail.deliver(action,user.email,token)}
        catch{await pool.query("DELETE FROM road_mail WHERE digest=$1",[digest(token)]);throw new InputError(503,"Delivery unavailable. Try again later.")}
    }
    async function useToken(body,action,user){
        requireThat(mail.enabled,"Mail delivery is off.",409);
        const hash=digest(field(body.token,64,64));
        const result=await transaction(pool,async db=>{
            const {rows:[row]}=await db.query(`DELETE FROM road_mail t USING users u,road_accounts a WHERE t.digest=$1 AND t.action=$2 AND t.expires>now()
                AND a.user_id=t.user_id AND u.id=t.user_id AND lower(u.email)=a.email RETURNING t.user_id,a.verified`,[hash,action]);
            requireThat(row && (action==="reset"?row.verified:user?.id===row.user_id),"This link is invalid or expired. For confirmation, sign in to the matching account first.",400);
            if(action==="reset"){
                const next=await bcrypt.hash(password(body.password),12);
                await db.query("UPDATE users SET password=$1 WHERE id=$2",[next,row.user_id]);
                await db.query("DELETE FROM road_remember WHERE account=$1",[row.user_id]);
                await db.query("DELETE FROM road_mail WHERE user_id=$1",[row.user_id]);
            }else await db.query("UPDATE road_accounts SET verified=true WHERE user_id=$1",[row.user_id]);
            return row.user_id;
        });
        if(action==="reset")revoke(result);
        return {ok:true};
    }
    return {current,
        sessionKey:req=>keyOf(req,true),
        async confirmPassword(user,value){
            const {rows:[row]}=await pool.query(credentials+"WHERE u.id=$1",[user.id]);
            requireThat(row&&await bcrypt.compare(existing(value),row.password),"Check your current password.",403);
        },
        revokeDiscord(id){
            for(const [key,s] of sessions)if(s.id===id&&s.discord)sessions.delete(key);
        },
        async discordLogin(req,res,id){
            const {rows:[row]}=await pool.query(credentials+"JOIN road_discord d ON d.user_id=u.id WHERE d.discord_id=$1",[id]);
            requireThat(row,"Sign in with your email first and link Discord in Manage account.",401);
            sessions.delete(keyOf(req,true));
            await issue(res,true,row.id,row.password,false,id);
        },
        async logout(req,res,secure){
            const key=keyOf(req,secure);
            sessions.delete(key);
            if(secure)await pool.query("DELETE FROM road_remember WHERE token_digest=$1",[key]);
            await issue(res,secure,null);
        },
        async handle(path,body,user,req,res,secure){
            if(path==="logout"){
                await this.logout(req,res,secure);
                if(user?.admin)await history?.record(user,"Admin sign-out");
                return {ok:true};
            }
            if(path==="signup" || path==="login"){
                const address=email(body.email);
                let row;
                if(path==="signup")row=await signup(body);
                else{
                    const pass=existing(body.password);
                    row=(await pool.query(credentials+"WHERE a.email=$1",[address])).rows[0];
                    const ok=await bcrypt.compare(pass,row?.password||fallback);
                    requireThat(row && ok,denied,401);
                }
                const prior=keyOf(req,secure);
                sessions.delete(prior);
                if(secure&&prior!==digest(""))await pool.query("DELETE FROM road_remember WHERE token_digest=$1",[prior]);
                if(row.admin)await history?.record(row,"Admin sign-in");
                await issue(res,secure,row.id,row.password,path==="login"&&body.remember===true);
                if(path==="signup" && mail.enabled)await send({id:row.id,email:address},"verify").catch(()=>{});
                return {ok:true};
            }
            if(path==="forgot"){
                requireThat(mail.enabled,"Email recovery isn’t configured.",409);
                const {rows:[row]}=await pool.query(credentials+"WHERE a.email=$1 AND a.verified",[email(body.email)]);
                if(row)void send(row,"reset").catch(()=>{});
                return {ok:true};
            }
            if(path==="reset" || path==="verify")return useToken(body,path,user);
            requireThat(user,"Please sign in.",401);
            if(path==="resend"){
                requireThat(mail.enabled && !user.verified,"Confirmation is unavailable.");
                await send(user,"verify");return {ok:true};
            }
            if(path==="passcode"){
                const {action,code,confirm,previous}=body;
                requireThat(["enable","change","disable"].includes(action),"Choose a login code setting.");
                if(action!=="disable"){
                    requireThat(typeof code==="string" && /^[0-9]{6,8}$/.test(code),"Enter 6–8 digits.");
                    requireThat(code===confirm,"The new codes do not match.");
                }
                const {rows:[row]}=await pool.query("SELECT password,passcode FROM users WHERE id=$1",[user.id]);
                requireThat(row && await bcrypt.compare(existing(body.current),row.password),denied,401);
                requireThat((row.passcode===null)===(action==="enable"),"Settings changed. Refresh and try again.",409);
                if(row.passcode!==null){
                    requireThat(typeof previous==="string" && /^[0-9]{1,8}$/.test(previous),denied,401);
                    // Legacy CLI codes are upgraded on game login. A change replaces them directly.
                    const valid=row.passcode.startsWith("$2")
                        ?await bcrypt.compare(previous,row.passcode)
                        :timingSafeEqual(Buffer.from(digest(previous)),Buffer.from(digest(row.passcode)));
                    requireThat(valid,denied,401);
                }
                const next=action==="disable"?null:await bcrypt.hash(code,12);
                const changed=await pool.query(
                    "UPDATE users SET passcode=$1 WHERE id=$2 AND password=$3 AND passcode IS NOT DISTINCT FROM $4",
                    [next,user.id,row.password,row.passcode]);
                requireThat(changed.rowCount===1,"Settings changed. Refresh and try again.",409);
                return {ok:true};
            }
            if(path==="password"){
                const old=existing(body.current),next=password(body.password);
                const {rows:[row]}=await pool.query("SELECT password FROM users WHERE id=$1",[user.id]);
                requireThat(row && await bcrypt.compare(old,row.password),denied,401);
                const hash=await bcrypt.hash(next,12);
                await transaction(pool,async db=>{
                    const updated=await db.query("UPDATE users SET password=$1 WHERE id=$2 AND password=$3",[hash,user.id,row.password]);
                    requireThat(updated.rowCount,denied,401);
                    await db.query("DELETE FROM road_remember WHERE account=$1",[user.id]);
                    await db.query("DELETE FROM road_mail WHERE user_id=$1",[user.id]);
                });
                revoke(user.id);await issue(res,secure,user.id,hash);return {ok:true};
            }
            throw new InputError(404,"Not found.");
        }
    };
}
