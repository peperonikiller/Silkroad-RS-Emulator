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
            '<p>'+button("draw","Call Genie · 1 Cleaner",!data.cleaners)+' One reward per wish</p>';
        el("hall").innerHTML=html;
        for(i=0;i<data.rooms.length;i++)el("room"+i).onclick=function(){
            if(!pending){selected=Number(this.id.slice(4));hall();}
        };
        el("draw").onclick=function(){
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
            show("Connection interrupted. Check recent activity before trying again.");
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
                show(message||"Choose a room to see the prizes and odds.");
            }else{
                send(null,result.error||(result.prize?"Sent to your Item Chest · "+result.prize:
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
