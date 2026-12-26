import { existsSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { randomBytes } from "node:crypto";

const run = promisify(execFile);
// Current-user DPAPI. The secret goes through stdin, never arguments, output logs or the repository.
export function protect(value, decrypt=false) {
    const operation = decrypt
        ? '[Text.Encoding]::UTF8.GetString([Security.Cryptography.ProtectedData]::Unprotect([Convert]::FromBase64String($line),$null,"CurrentUser"))'
        : '[Convert]::ToBase64String([Security.Cryptography.ProtectedData]::Protect([Text.Encoding]::UTF8.GetBytes($line),$null,"CurrentUser"))';
    const task = run(join(process.env.SystemRoot,"System32","WindowsPowerShell","v1.0","powershell.exe"), ["-NoProfile","-NonInteractive","-Command",
        "$ErrorActionPreference='Stop';[void][Reflection.Assembly]::LoadWithPartialName('System.Security');$line=[Console]::ReadLine();"+operation],
        {windowsHide:true, timeout:10000});
    task.child.stdin.on("error",()=>{});
    task.child.stdin.end(value+"\n");
    return task.then(({stdout})=>stdout.trim());
}
export function brevo(dir, origin) {
    const file=join(dir,"community-sender.json");
    let settings=existsSync(file)?JSON.parse(readFileSync(file,"utf8")):null;
    let pending=null;
    async function send(sender,key,to,subject,textContent) {
        const res=await fetch("https://api.brevo.com/v3/smtp/email",{
            method:"POST",redirect:"error",signal:AbortSignal.timeout(10000),
            headers:{"api-key":key,"Content-Type":"application/json",accept:"application/json"},
            body:JSON.stringify({sender:{name:"RustyRoad",email:sender},to:[{email:to}],subject,textContent})
        });
        if(!res.ok || !(await res.json()).messageId)throw Error("Delivery failed");
    }
    function save(next) {
        const tmp=file+"."+randomBytes(8).toString("hex");
        writeFileSync(tmp,JSON.stringify(next),{flag:"wx",mode:0o600});
        renameSync(tmp,file);
        settings=next;
    }
    return {
        get enabled(){return !!settings?.enabled},
        info(){return {sender:settings?.sender||"",enabled:this.enabled}},
        async test(sender,key,owner) {
            if(!/^https:\/\/[a-z0-9.-]+$/.test(origin)||!/^xkeysib-[A-Za-z0-9_-]{32,220}$/.test(key))throw Error("Invalid configuration");
            const code=randomBytes(5).toString("hex").toUpperCase();
            const encrypted=await protect(key);
            if(!encrypted || (await protect(encrypted,true))!==key) throw Error("Key protection failed");
            await send(sender,key,owner.email,"RustyRoad • Confirm your mail setup","Enter "+code+" on this computer within ten minutes to enable mail delivery. If you didn't request this, ignore this email.");
            pending={sender,encrypted,user:owner.id,code,until:Date.now()+600000};
        },
        enable(code,owner){
            const p=pending;
            if (!p || p.user!==owner.id || p.until<Date.now() || p.code!==code) return false;
            save({enabled:true,sender:p.sender,encrypted:p.encrypted});
            pending=null;return true;
        },
        disable(){pending=null;save({enabled:false})},
        async deliver(action,to,token){
            const conf=settings;
            if(!conf?.enabled)throw Error("Mail disabled");
            const reset=action==="reset",title=reset?"Reset your password":"Confirm your email";
            await send(conf.sender,await protect(conf.encrypted,true),to,"RustyRoad • "+title,
                title+" on RustyRoad\n\n"+origin+"/#"+action+"/"+token+
                "\n\nThis single-use link expires in 20 minutes."+(reset?" Your new password will apply to both the website and the game.":"")+
                "\nIf you didn’t request this, you can ignore this email.");
        }
    };
}
