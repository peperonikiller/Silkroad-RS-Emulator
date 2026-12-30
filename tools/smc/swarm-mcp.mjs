// Stdio adapter for the local RustyRoad console.
import { createInterface } from "node:readline";
import { join } from "node:path";
import { request } from "./swarm-ipc.mjs";

const dir=join(process.env.LOCALAPPDATA,"SilkyRoad","SMC");
const tool=(name,description,properties={},required=[])=>({
    name,description,inputSchema:{type:"object",properties,required,additionalProperties:false}
});
const position={type:"integer",minimum:1,maximum:975};
const tools=[
    tool("swarm_status","Read the saved workload and latest aggregate results. Positions are one-based."),
    tool("swarm_start","Start the saved admin-approved local run only when requested. Paid applications, rewards and ownership can persist. Read status first.",{
        revision:{type:"integer",minimum:0},confirm:{type:"string",enum:["population","crowd","score","flag","capture","apply","siege"]}
    },["revision","confirm"]),
    tool("swarm_order","Pause or resume new admissions. Otherwise specify first and last inclusive for connected bots. Hold suspends new scripted actions. Normal restores defaults. Patrol moves up to 64 observers. Focus selects a visible roster opponent by target position in battle. Leave disconnects.",{
        order:{type:"string",enum:["pause","resume","hold","normal","patrol","focus","leave"]},
        first:position,last:position,target:position
    },["order"]),
    tool("swarm_stop","End this run and disconnect only its Swarm characters. Results persist.")
];
const protocols=new Set(["2024-11-05","2025-03-26","2025-06-18","2025-11-25"]);
async function dispatch({method,params={}}){
    if(method==="initialize")return {protocolVersion:protocols.has(params.protocolVersion)?params.protocolVersion:"2025-06-18",
        capabilities:{tools:{}},serverInfo:{name:"rustyroad-swarm",version:"1.0.0"}};
    if(method==="ping")return {};
    if(method==="tools/list")return {tools};
    if(method!=="tools/call"||!tools.some(t=>t.name===params.name))return undefined;
    try {
        const {status,data}=await request(dir,params.name,params.arguments??{});
        return {isError:status!==200,content:[{type:"text",text:JSON.stringify(data)}]};
    }catch{
        return {isError:true,content:[{type:"text",text:"Local Swarm controller unavailable. Check the RustyRoad console."}]};
    }
}
for await(const line of createInterface({input:process.stdin})){
    let id=null;
    try{
        const msg=JSON.parse(line);
        if(!Object.hasOwn(msg,"id"))continue;
        id=msg.id;
        if(msg.jsonrpc!=="2.0"||!["string","number"].includes(typeof id))throw Error();
        const result=await dispatch(msg);
        console.log(JSON.stringify(result===undefined?{jsonrpc:"2.0",id,error:{code:-32601,message:"Unknown tool or method"}}:{jsonrpc:"2.0",id,result}));
    }catch{
        console.log(JSON.stringify({jsonrpc:"2.0",id,error:{code:-32600,message:"Invalid request"}}));
    }
}
