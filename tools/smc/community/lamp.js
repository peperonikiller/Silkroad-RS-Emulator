// The official client's embedded browser needs ES5, XHR and ordinary buttons.
(function(){
    "use strict";
    var data, selected=0, pending=false, slot="";
    // The private Media shortcut ends in /genie#guide. Parameters appended
    // by iSRO live in the fragment, which never reaches the HTTP server.
    var link=location.hash.slice(1), query=location.search.slice(1);
    var nativeLink=location.pathname==="/genie" && (link!=="" || query!=="");
    if(nativeLink){
        if(window.history.replaceState)window.history.replaceState(null,"","/community/magic-lamp#game");
        else location.replace("#game");
    }else if(link==="game"){
        show("Reopen the Lamp from your game character.");
        return;
    }
    function el(id){return document.getElementById(id);}
    function safe(value){
        return String(value).replace(/&/g,"&amp;").replace(/</g,"&lt;").replace(/>/g,"&gt;");
    }
    function button(id,label,disabled){
        return '<button type="button" class="gold" id="'+id+'"'+(disabled?' disabled':'')+'>'+label+'</button>';
    }
    function show(message){
        el("message").textContent=message;
    }
    // A small ES5 canvas with no external art or animation API requirements.
    // The separate receipt stays readable even if the account refresh fails.
    var receipt, timer;
    function clearWish(){
        if(timer)window.clearTimeout(timer);
        timer=null;
        if(receipt && receipt.parentNode)receipt.parentNode.removeChild(receipt);
        receipt=null;
    }
    function paintWish(c,t){
        var i,x,y,a,r,g,k,flare=Math.sin(Math.PI*t),burst=Math.max(0,(t-0.42)/0.58);
        c.clearRect(0,0,360,124);
        function star(x,y,r){
            c.beginPath();
            c.moveTo(x-r,y);c.lineTo(x-r*0.17,y-r*0.2);c.lineTo(x,y-r*1.4);
            c.lineTo(x+r*0.17,y-r*0.2);c.lineTo(x+r,y);c.lineTo(x+r*0.17,y+r*0.2);
            c.lineTo(x,y+r*1.4);c.lineTo(x-r*0.17,y+r*0.2);c.fill();
        }
        function glow(x,y,r,rgb){
            g=c.createRadialGradient(x,y,0,x,y,r);
            g.addColorStop(0,"rgba("+rgb+",0.70)");
            g.addColorStop(1,"rgba("+rgb+",0)");
            c.fillStyle=g;c.fillRect(x-r,y-r,2*r,2*r);
        }
        glow(182,86,84,"139,74,8");
        c.fillStyle="#aa782e";c.fillRect(66,111,228,1);
        c.fillStyle="#ffe6a6";star(65,111,3);star(295,111,3);
        // The spout stays fixed as the bowl rocks and the smoke curls upward.
        c.save();c.translate(106,54);c.rotate(0.045*Math.sin(4*Math.PI*t)*flare);
        g=c.createLinearGradient(0,-5,0,55);
        g.addColorStop(0,"#fff1b4");g.addColorStop(0.28,"#faaf31");
        g.addColorStop(0.51,"#8a4614");g.addColorStop(0.76,"#ffcb5a");g.addColorStop(1,"#99551b");
        c.fillStyle=g;c.lineWidth=2;c.strokeStyle="#ffdf89";
        c.beginPath();c.moveTo(103,20);c.bezierCurveTo(147,-20,151,33,105,33);
        c.stroke();c.beginPath();c.moveTo(0,0);c.lineTo(13,1);
        c.bezierCurveTo(30,15,47,14,55,12);c.lineTo(109,12);
        c.bezierCurveTo(121,26,108,35,89,41);c.lineTo(90,46);
        c.lineTo(105,53);c.lineTo(58,53);c.lineTo(74,46);c.lineTo(74,41);
        c.bezierCurveTo(48,36,42,24,31,22);c.quadraticCurveTo(14,18,0,0);
        c.closePath();c.fill();c.stroke();
        c.beginPath();c.moveTo(53,8);c.quadraticCurveTo(81,-9,110,8);
        c.closePath();c.fill();c.stroke();c.fillStyle="#ffdb77";star(81,-3,5);
        c.fillStyle="#60330c";c.fillRect(70,49,24,2);
        c.fillStyle="#351d11";c.beginPath();c.moveTo(50,17);
        c.quadraticCurveTo(82,24,110,17);c.quadraticCurveTo(87,47,50,17);c.fill();
        c.fillStyle="#fff4c5";star(81,26,5);star(66,23,2);star(96,23,2);c.restore();
        k=Math.min(1,t*2.4);
        for(i=0;i<3;i++){
            y=8*Math.sin(8*t+i);
            c.beginPath();c.moveTo(106,54);
            c.bezierCurveTo(48+i*9,27+y,124,10+y,129,26);
            c.bezierCurveTo(131,42-i*3,84,33,119,18+y);
            c.bezierCurveTo(135,11+y,157,46-32*k+i*8,186,26);
            c.strokeStyle=i===1?"#fff5cf":"#83e2dd";c.lineWidth=i===1?1:2;
            c.globalAlpha=0.16+0.56*flare;c.stroke();
        }
        c.globalAlpha=1;
        glow(106,54,14+10*flare,"253,178,55");
        glow(186,26,15+16*flare,"65,184,193");
        c.fillStyle="#ffefbb";star(106,54,3);star(186,26,5+9*flare);
        for(i=0;i<24;i++){
            a=i*2.4;r=1-Math.pow(1-burst,3);
            x=186+Math.cos(a)*(38+i%5*26)*(0.25+0.86*r);
            y=26+Math.sin(a)*(14+i%3*11)*r+burst*burst*14;
            c.globalAlpha=(0.55+0.45*Math.sin(13*t+i))*k;
            c.fillStyle=i%3?"#ffcd66":"#a6f5ef";star(x,y,1+i%4*0.55);
        }
        c.globalAlpha=1;
    }
    function revealWish(prize,delivered){
        var panel=document.createElement("div"),canvas,c,skip,title,start;
        receipt=panel;
        panel.id="wish";
        panel.innerHTML='<canvas width="360" height="124" aria-hidden="true"></canvas>'+
            '<div class="wish-caption">Wish granted</div><strong></strong>'+
            '<div>Delivered to your Item Chest</div><button type="button">Skip</button>';
        el("log").parentNode.insertBefore(panel,el("log"));
        canvas=panel.getElementsByTagName("canvas")[0];
        title=panel.getElementsByTagName("strong")[0];
        skip=panel.getElementsByTagName("button")[0];
        function finish(){
            if(timer)window.clearTimeout(timer);
            timer=null;
            title.textContent=prize;
            skip.style.display="none";
            panel.className="granted";
            if(data)show(delivered);
            if(el("draw"))el("draw").disabled=pending || !data || !data.cleaners;
        }
        function frame(skipped){
            if(receipt!==panel)return;
            var t=skipped===true?1:Math.max(0,Math.min(1,(new Date().getTime()-start)/1350));
            try{paintWish(c,t);}catch(error){canvas.style.display="none";finish();return;}
            if(t>=1)finish();
            else timer=window.setTimeout(frame,40);
        }
        title.textContent="Calling the Genie…";
        skip.onclick=function(){frame(true);};
        try{
            c=canvas.getContext && canvas.getContext("2d");
            if(!c){canvas.style.display="none";finish();}
            else if(window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches){
                paintWish(c,1);finish();
            }else{start=new Date().getTime();frame();}
        }catch(error){canvas.style.display="none";finish();}
        if(panel.getBoundingClientRect && panel.getBoundingClientRect().bottom>document.documentElement.clientHeight)panel.scrollIntoView(false);
    }
    function prize(p){
        return "<tr><td>"+safe(p.title)+"</td><td><b>"+p.chance+"%</b></td></tr>";
    }
    function hall(){
        var room=data.rooms[selected],html="<b>1 &nbsp; Choose a rare lamp</b><p>",i;
        for(i=0;i<data.rooms.length;i++){
            html+='<button type="button" class="room'+(selected===i?' active':'')+
                '" aria-pressed="'+(selected===i)+'" id="room'+i+'">'+safe(data.rooms[i].room)+'</button>';
        }
        html+='</p><h2>Degree 12 · '+safe(room.room)+'</h2><table>'+prize(room);
        for(i=0;i<data.common.length;i++)html+=prize(data.common[i]);
        html+='</table><b>2 &nbsp; Delivery server</b> &nbsp; Rusty · '+data.server+
            '<p>'+button("draw","Call Genie · 1 Cleaner",!data.cleaners || !!timer)+' One reward per wish</p>';
        el("hall").innerHTML=html;
        for(i=0;i<data.rooms.length;i++)el("room"+i).onclick=function(){
            if(!pending){clearWish();selected=Number(this.id.slice(4));hall();}
        };
        el("draw").onclick=function(){
            if(pending || timer || !data.cleaners)return;
            if(window.confirm("Spend 1 Lamp Cleaner for a random "+room.room+" room reward on "+data.username+"?")){
                send({op:"draw",room:room.room});
            }
        };
    }
    function render(){
        if(data.username){
            el("account").innerHTML='<b>'+safe(data.username)+'</b> &nbsp; '+data.premium+
                ' Premium Silk &nbsp; · &nbsp; '+data.cleaners+' Lamp Cleaners &nbsp; '+
                (slot?'In game':'<button id="logout">Sign out</button>')+'<br>'+
                button("buy","Buy 1 Cleaner · 10 Premium Silk",data.premium<10);
            if(!slot)el("logout").onclick=function(){send({op:"logout"});};
            el("buy").onclick=function(){
                if(window.confirm("Buy 1 Lamp Cleaner for "+data.username+" with 10 Premium Silk?")){
                    send({op:"buy"});
                }
            };
            var html="<h2>Recent activity</h2><table>";
            for(var i=0;i<data.history.length;i++){
                var r=data.history[i];
                html+="<tr><td><small>"+safe(new Date(r.created).toLocaleString())+"</small></td><td>"+
                    (r.room?safe(r.room)+" · "+safe(r.prize):"1 Lamp Cleaner · −10 Premium Silk")+"</td></tr>";
            }
            el("log").innerHTML=data.history.length?html+"</table>":"";
        }else{
            el("log").innerHTML="";
            el("account").innerHTML='<b>Sign in with your RustyRoad website account</b><br>'+
                '<form id="signin" method="post"><input aria-label="Email" type="email" id="email" placeholder="Email" required autocomplete="username">'+
                '<input aria-label="Password" type="password" id="password" placeholder="Password" required autocomplete="current-password">'+
                '<button class="gold">Sign in</button> <a href="/#link">Link game account</a></form>'+
                '<small>One Lamp Cleaner costs 10 Premium Silk.</small>';
            el("signin").onsubmit=function(event){
                event.preventDefault();
                send({op:"login",email:el("email").value,password:el("password").value});
                el("password").value="";
            };
        }
        hall();
    }
    function send(body,message,opening){
        if(pending)return;
        if(body)clearWish();
        pending=true;
        var xhr=new XMLHttpRequest();
        xhr.open(body?"POST":"GET","/community/lamp",true);
        xhr.timeout=18000;
        xhr.setRequestHeader("X-Rusty-Lamp","1");
        if(opening||slot)xhr.setRequestHeader("X-Rusty-Window",opening?"open":slot);
        if(body){
            if(!opening)body.request=data.request;
            xhr.setRequestHeader("Content-Type","application/json");
            show("Please wait…");
        }
        function failed(){
            pending=false;
            data=null;
            el("account").innerHTML=nativeLink?"Reopen the Lamp from the game.":'<a href="/genie">Refresh Magic Lamp</a>';
            el("hall").innerHTML=el("log").innerHTML="";
            show(receipt?"Reward delivered. Reopen the Lamp to refresh your balance.":
                "Connection interrupted. Check recent activity before trying again.");
        }
        xhr.onerror=xhr.ontimeout=failed;
        xhr.onload=function(){
            pending=false;
            var result;
            try{result=JSON.parse(xhr.responseText);}catch(error){failed();return;}
            if(opening){
                if(!result || !/^[0-9a-f]{32}$/.test(result.slot||"")){
                    failed();
                    show("Game sign-in failed. Reopen the Lamp from your character.");
                    return;
                }
                slot=result.slot;
                send();
                return;
            }
            if(!body){
                if(!result.rooms){failed();show(result.error||"Lamp rooms unavailable.");return;}
                data=result;
                render();
                if(!timer)show(message||"Choose a room to see the prizes and odds.");
            }else if(body.op==="draw" && xhr.status===200 && result && !result.error && result.prize){
                var delivered="Sent to your Item Chest · "+result.prize;
                show("Wish granted! Opening your reward…");
                try{revealWish(result.prize,delivered);}catch(error){clearWish();show(delivered);}
                send(null,delivered);
            }else{
                send(null,result.error||(body.op==="draw"?"Check recent activity to confirm the result.":
                    body.op==="buy"?"1 Lamp Cleaner purchased.":body.op==="login"?"Signed in.":"Signed out."));
            }
        };
        xhr.send(body?JSON.stringify(body):null);
    }
    if(nativeLink){
        var ticket=query||link.replace(/^(guide|lamp)[?&]?/i,"");
        link=query="";
        if(!ticket){show("No game ticket received. Reopen the Lamp from the updated client.");return;}
        send({ticket:ticket},null,true);
        ticket="";
    }else send();
}());
