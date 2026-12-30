// Local console only. Never route commands through the public portal or expose a TCP listener.
import { randomBytes } from "node:crypto";
import { createServer, createConnection } from "node:net";
import { join } from "node:path";
import { readFileSync, writeFileSync, renameSync } from "node:fs";
import { tmpdir } from "node:os";

const file=dir=>join(dir,"swarm-local.json");
function readLine(socket,callback) {
    let buffer="";
    socket.on("error",()=>socket.destroy());
    socket.setTimeout(4000,()=>socket.destroy());
    socket.setEncoding("utf8");
    socket.on("data",chunk=>{
        buffer+=chunk;
        if(buffer.length>16384){socket.destroy();return;}
        if(!buffer.includes("\n"))return;
        socket.removeAllListeners("data");
        try{callback(JSON.parse(buffer.split("\n",1)[0]));}
        catch{socket.destroy();}
    });
}
export function localControl(dir,controller,audit){
    const nonce=randomBytes(16).toString("hex");
    const token=randomBytes(32).toString("hex");
    const path=endpoint(nonce);
    const server=createServer(socket=>readLine(socket,message=>{
        if(message?.token!==token){socket.destroy();return;}
        const [status,data]=controller.mcp(message.name,message.args??{});
        socket.end(JSON.stringify({status,data})+"\n");
    }));
    server.maxConnections=32;
    server.on("error",()=>audit("swarm-control-unavailable",{}));
    server.listen(path,()=>{
        const tmp=file(dir)+"."+nonce;
        try {
            writeFileSync(tmp,JSON.stringify({token,nonce}),{flag:"wx",mode:0o600});
            renameSync(tmp,file(dir));
        } catch {
            server.close();
            audit("swarm-control-unavailable",{});
        }
    });
    server.unref();
    return server;
}
function endpoint(nonce){
    if(!/^[a-f0-9]{32}$/.test(nonce))throw Error("Missing console endpoint");
    const name="rusty-swarm-"+nonce;
    return process.platform==="win32"?"\\\\.\\pipe\\"+name:join(tmpdir(),name);
}
export function request(dir,name,args){
    return new Promise((resolve,reject)=>{
        const {token,nonce}=JSON.parse(readFileSync(file(dir),"utf8"));
        const socket=createConnection(endpoint(nonce),()=>socket.write(JSON.stringify({token,name,args})+"\n"));
        socket.once("close",()=>reject(Error("No console response")));
        readLine(socket,result=>{socket.destroy();resolve(result);});
    });
}
