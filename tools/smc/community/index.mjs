import pg from "pg";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { isIP } from "node:net";
import { accounts, email, field, InputError, requireThat } from "./accounts.mjs";
import { world } from "./world.mjs";
import { brevo, protect } from "./mail.mjs";

export async function site({settings,root,dir,observe,reply,jsonBody,mailAdapter,database}) {
    const host=settings.publicHost;
    if(!/^[a-z0-9.-]+$/.test(host)||!Number.isInteger(settings.server))throw Error("Invalid community settings");
    const url=database || await protect(readFileSync(join(dir,"website-db.protected"),"utf8").trim(),true);
    if(!url)throw Error("Missing portal database");
    const pool=new pg.Pool({connectionString:url,max:6,connectionTimeoutMillis:4000,statement_timeout:6000,application_name:"rustyroad-web"});
    pool.on("error",()=>console.error("Community database connection lost"));
    const {rows:[role]}=await pool.query(`SELECT rolsuper OR rolcreatedb OR rolcreaterole OR rolbypassrls
        OR has_column_privilege(current_user,'characters','gold','UPDATE')
        OR has_column_privilege(current_user,'road_accounts','is_admin','UPDATE')
        OR has_column_privilege(current_user,'road_accounts','is_admin','INSERT') AS elevated
        FROM pg_roles WHERE rolname=current_user`);
    if(!role || role.elevated)throw Error("Website requires restricted database permissions");
    const mail=mailAdapter||brevo(dir,"https://"+host);
    const users=accounts(pool,mail);
    const game=world(pool,settings.server,observe);
    const limits=new Map();
    function limit(key,n,ms=60000){
        const now=Date.now();
        if(limits.size>5000){
            for(const [k,v] of limits)if(v.until<=now)limits.delete(k);
            requireThat(limits.size<6000,"Busy. Try again later.",429);
        }
        if(!limits.has(key)||limits.get(key).until<=now)limits.set(key,{until:now+ms,count:0});
        requireThat(++limits.get(key).count<=n,"Please slow down and try again later.",429);
    }
    async function endpoint(path,query,req,res,secure){
        const posted=req.method==="POST";
        requireThat(posted || req.method==="GET","Unsupported request.",405);
        const ip=secure?String(req.headers["x-forwarded-for"]).split(",").at(-1).trim():"127.0.0.1";
        requireThat(isIP(ip),"Unknown client.",400);
        limit("req:"+ip,240);
        const u=await users.current(req,secure);
        if(!posted){
            if(path==="me")return {user:u,mail:mail.enabled,local:!secure};
            if(path==="sender"){requireThat(!secure&&u?.admin,"Local administrator only.",403);return mail.info()}
            return game.read(path,u,query);
        }
        const b=await jsonBody(req,20000);
        requireThat(b && typeof b==="object" && !Array.isArray(b));
        if(["login","signup","reset","password"].includes(path)){
            limit("hash:"+ip,12);
            limit("global:hash",50);
            if(path==="login"||path==="signup")limit("login:"+email(b.email),8);
            if(path==="signup"&&b.link===true)limit("link:"+field(b.login,3,16).toLowerCase(),8);
        }
        if(["signup","resend","forgot"].includes(path)){
            limit("mail:"+ip,6,600000);
            limit("global:mail",30,3600000);
        }
        if(["profile","thread","reply","moderate"].includes(path)){
            requireThat(u,"Please sign in.",401);
            if(path==="thread" || path==="reply")limit(path+":"+u.id,path==="thread"?4:12,60000);
            if(path!=="moderate")requireThat(u.verified||!mail.enabled||u.admin,"Confirm your email from Account to post or change a profile.",403);
            return game.write(path,u,b);
        }
        if(path==="sender"){
            requireThat(!secure&&u?.admin,"Local administrator only.",403);
            limit("setup",8);
            if(b.action==="test"){
                try{await mail.test(email(b.sender),field(b.key,32,250),u)}
                catch{throw new InputError(400,"Could not send the setup code. Check the Brevo key, verified sender and account activation.")}
            }else if(b.action==="enable"){
                requireThat(mail.enable(field(b.code,10,10).toUpperCase(),u),"Check the setup code or request another one.");
            }else if(b.action==="disable")mail.disable();
            else throw new InputError(400,"Unknown operation.");
            return mail.info();
        }
        return users.handle(path,b,u,req,res,secure);
    }
    const assets=new Map([["/","index.html"],["/community/site.css","site.css"],["/community/site.js","site.js"],["/community/valley.svg","valley.svg"]]);
    return {host,close:()=>pool.end(),current:users.current,logout:users.logout,
        async handle(req,res,secure){
            const [path,qs]=req.url.split("?");
            if(!assets.has(path)&&!path.startsWith("/community/"))return false;
            try{
                if(req.method==="GET" && assets.has(path)){
                    const name=assets.get(path),type={html:"text/html",js:"text/javascript",css:"text/css",svg:"image/svg+xml"}[name.split(".").at(-1)];
                    reply(res,200,readFileSync(new URL("./"+name,import.meta.url)),type+"; charset=utf-8");
                }else{
                    const data=await endpoint(path.slice(11),new URLSearchParams(qs),req,res,secure);
                    reply(res,200,data);
                }
            }catch(err){
                if(err instanceof InputError)reply(res,err.status,{error:err.message});
                else if(err.code==="23505")reply(res,409,{error:"Those details are unavailable. Try linking an existing game account."});
                else if(err instanceof SyntaxError)reply(res,400,{error:"Invalid request."});
                else {console.error("Community request failed",/^[0-9A-Z]{5}$/.test(err.code)?err.code:"unavailable");reply(res,503,{error:"Service unavailable. Please try again."})}
            }
            return true;
        }
    };
}
