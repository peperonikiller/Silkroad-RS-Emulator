import {cpus,totalmem,freemem,uptime} from "node:os";
import {statfs} from "node:fs/promises";
import {execFile} from "node:child_process";
import {promisify} from "node:util";
import {join} from "node:path";
import {localListeners} from "./supervisor.mjs";

const run=promisify(execFile);
const command=`
$ErrorActionPreference='Stop'
$rows=@(Get-Process -Name 'silkroad-*' -ErrorAction SilentlyContinue | ForEach-Object {
    try { @{id=$_.Id;mem=$_.WorkingSet64;cpu=$_.TotalProcessorTime.TotalMilliseconds;age=[int]((Get-Date)-$_.StartTime).TotalSeconds} } catch {}
})
$adapters=@{}
foreach($nic in [Net.NetworkInformation.NetworkInterface]::GetAllNetworkInterfaces()){
    if ($nic.OperationalStatus -ne 'Up' -or $nic.NetworkInterfaceType -in 'Loopback','Tunnel'){continue}
    try { $s=$nic.GetIPStatistics();$adapters[$nic.Id]=@($s.BytesReceived,$s.BytesSent) } catch {}
}
@{processes=$rows;adapters=$adapters} | ConvertTo-Json -Depth 5 -Compress
`;
async function counters(){
    if(process.platform!=="win32")return null;
    const {stdout}=await run(join(process.env.SystemRoot,"System32","WindowsPowerShell","v1.0","powershell.exe"),
        ["-NoProfile","-NonInteractive","-Command",command],{windowsHide:true,timeout:4500});
    return JSON.parse(stdout);
}
export function rates(current,prev){
    const dt=current.at-prev?.at;
    if(!(dt>0 && dt<30000))return {cpu:null,rx:null,tx:null};
    const total=current.total-prev.total;
    const cpu=total>0 ? Math.min(100,Math.max(0,100*(1-(current.idle-prev.idle)/total))) : null;
    let matched=false,rx=0,tx=0;
    for(const [id,[a,b]] of Object.entries(current.adapters??{})){
        const old=prev.adapters?.[id];
        if(!old||a<old[0]||b<old[1])continue;
        rx+=(a-old[0])*1000/dt;tx+=(b-old[1])*1000/dt;matched=true;
    }
    return {cpu,rx:matched?rx:null,tx:matched?tx:null};
}

const nodes=[
    ["Game agent",15780],["World service",16001],["Shard",15890],["Gateway",15779],
    ["Launcher",15781],["PostgreSQL",5432],["Web portal",0]
];
// Match the agent and shard listener pairs checked by the restart supervisor.
export function loginReady(status,owner,now) {
    const agent=owner(15780),shard=owner(15890);
    return !!(status && Math.abs(now-status.checked)<15000 && status.agent && status.gateway &&
        status.database && status.rpc?.healthy && status.rpc.accepting && owner(16001) &&
        agent && agent===owner(15337) && shard && shard===owner(15900));
}
export function healthMonitor(root,observe){
    let previous,cache,pending;
    async function sample(){
        const [status,list,raw,disk]=await Promise.all([
            observe().catch(()=>null),localListeners().catch(()=>null),counters().catch(()=>null),statfs(root).catch(()=>null)
        ]);
        const at=Date.now(),cores=cpus(), processes=raw?.processes??[];
        processes.push({id:process.pid,mem:process.memoryUsage().rss,age:process.uptime(),cpu:Object.values(process.cpuUsage()).reduce((a,b)=>a+b,0)/1000});
        const now={at,processes,adapters:raw?.adapters,idle:0,total:0};
        for(const {times} of cores){
            now.idle+=times.idle;
            now.total+=Object.values(times).reduce((a,b)=>a+b,0);
        }
        const fresh=status&&Math.abs(at-status.checked)<15000, rpc=fresh?status.rpc:null;
        const owner=port=>list?.get("127.0.0.1:"+port)??list?.get("0.0.0.0:"+port);
        const services=nodes.map(([name,port])=>{
            const id=port?owner(port):process.pid;
            const info=processes.find(p=>p.id===id),old=previous?.processes.find(p=>p.id===id);
            const dt=at-previous?.at;
            const cpu=info&&old&&dt>0&&dt<30000&&info.cpu>=old.cpu?
                Math.min(100,100*(info.cpu-old.cpu)/(dt*cores.length)):null;
            let state=!port?"Healthy":!list?"Unknown":!id?"Offline":"Listening";
            if(id&&port===15780)state=!rpc?.healthy||owner(15337)!==id?"Degraded":rpc.accepting?"Accepting logins":"Draining";
            if(id&&port===15890&&owner(15900)!==id)state="Degraded";
            // The database listener may be a container proxy, not the database process.
            return {name,state,mem:info?.mem??null,age:info?.age??null,cpu};
        });
        const result={at,services,uptime:uptime(),ram:totalmem(),used:totalmem()-freemem(),
            disk:disk?{total:disk.blocks*disk.bsize,free:disk.bavail*disk.bsize}:null,...rates(now,previous),
            sessions:rpc?.sessions??null,offline:rpc?.offline_hunters??null,pending:rpc?.reservations??null,
            regions:rpc?.world?.loaded_regions??null,accepting:loginReady(status,owner,at)};
        previous=now;cache=result;
        return result;
    }
    return ()=>cache&&Date.now()-cache.at<4000?cache:(pending??=sample().finally(()=>{pending=null}));
}
