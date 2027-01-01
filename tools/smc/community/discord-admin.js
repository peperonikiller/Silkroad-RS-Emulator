// Loaded only in the website administrator dashboard.
const portal="https://discord.com/developers/applications";
const external=(url,label)=>`<a class="link" href="${url}" target="_blank" rel="noopener noreferrer">${label} ↗</a>`;

function guide(host){
    return `<section class="dcGuide">
    <article class="card"><div class="eyebrow">01 · Application</div><h2>Create your own bot</h2>
    <p>Start in the ${external(portal,"Discord Developer Portal")}. Choose New Application and give it your server’s name. Copy the Application ID from General Information. Leave Interactions Endpoint URL empty. The portal runs the bot over Discord’s Gateway.</p>
    <p>On the Bot page, generate a token. Under OAuth2, obtain the client secret. Store both privately. Resetting either invalidates the old value.</p>
    <p>${external("https://docs.discord.com/developers/quick-start/getting-started","Discord bot tutorial")}</p></article>
    <article class="card"><div class="eyebrow">02 · Sign-in</div><h2>Register the redirect</h2>
    <p>Point your public HTTPS website at this portal and set publicHost in community.json. In OAuth2 → Redirects, add this exact address and save.</p>
    <code>https://${host}/community/discord/callback</code>
    <p>Review your own <a class="link" href="/community/discord-terms" target="_blank" rel="noopener">terms</a> and <a class="link" href="/community/discord-privacy" target="_blank" rel="noopener">privacy policy</a> before using those URLs for the application. Linking requests the identify scope.</p>
    ${external("https://docs.discord.com/developers/topics/oauth2","OAuth2 reference")}</article>
    <article class="card"><div class="eyebrow">03 · Installation</div><h2>Choose the channels</h2>
    <p>Enable Guild Install with <b>bot</b> and <b>applications.commands</b>. Grant View Channel and Send Messages for your stats, server status and public Global chat channels. Grant Read Message History in server status so the bot can keep its status below announcements. Let players use application commands in the stats channel.</p>
    <p>Apply the portal database upgrades before enabling the bot. Members can browse /parties and /guilds. Linked players can manage private sale DMs with /sales and /sales-stop. Guild masters can list their guild for seven days with /recruit or withdraw it with /recruit-stop.</p>
    <p>In Discord, turn on User Settings → Advanced → Developer Mode. Right-click the server and each channel to copy IDs. On Connection, enter the application and server IDs to generate your install link. Open it as a server manager.</p>
    ${external("https://docs.discord.com/developers/topics/permissions","Channel permissions")}</article>
    <article class="card"><div class="eyebrow">04 · Optional sync</div><h2>Members and subscriptions</h2>
    <p>For either sync, enable Server Members Intent on the Bot page. Leave Message Content off. For role sync only, grant Manage Roles and move the bot above Members, Player and [GM], below privileged staff. Use those exact names and zero server permissions. Staff is read only.</p>
    <p>For paid rewards, publish a Discord subscription tier and enable subscriber sync. After a successful scan, select the paid tier in Supporter rewards. Manual labels do not qualify.</p>
    ${external("https://docs.discord.com/developers/resources/guild#list-guild-members","Member access")}</article>
    <article class="card"><div class="eyebrow">05 · Verification</div><h2>Check the connection</h2>
    <p>Use Check access, then save. Allow at least 15 seconds for reload and refresh Connection. Look for the status post. Run /help, /status, /events, /uniques or /link in any channel that allows commands. Link a regular player under Account settings, then test Discord sign-in and /silk, /characters and /stats in the stats channel. Website admins sign in with their password.</p>
    <p>If the bot is offline, check the installation and channel overrides. For sign-in errors, check the redirect and secret. For role issues, check role names, order and Server Members Intent.</p>
    <a class="btn" href="#discord">Open connection</a></article></section>`;
}

export async function page(tab,{api,heading,btn,e,hidden,pass,rewards}){
    const active=["guide","rewards"].includes(tab)?tab:"";
    const top=heading("Discord Integration","Server",btn("View supporters","#supporters"))+
        '<nav class="tabs" aria-label="Discord integration">'+[["","Connection"],["rewards","Supporter rewards"],["guide","Setup guide"]]
        .map(([key,label])=>btn(label,key?"#discord/"+key:"#discord",key===active)).join("")+"</nav>";
    if(active==="rewards")return top+await rewards();
    const c=await api("discord-settings");
    if(active==="guide")return top+guide(e(c.host));
    const state=!c.configured?"Not configured":c.paused?"Paused":c.connected?"Connected":"Waiting for connection";
    const id=(name,label,hint="",values=c)=>`<label>${label} ID<input name="${name}" required inputmode="numeric" pattern="[1-9][0-9]{16,19}" maxlength="20" autocomplete="off" value="${e(values?.[name])}">${hint?"<small>"+hint+"</small>":""}</label>`;
    const secret=(name,label)=>`<label>${label}<input type="password" name="${name}" autocomplete="new-password" maxlength="512" ${c.configured?'placeholder="Saved · leave blank to keep"':'required'}></label>`;
    const toggle=(name,label,checked)=>`<label class="remember"><input type="checkbox" name="${name}" ${checked?"checked":""}>${label}</label>`;
    return top+`<form data-action="discord-settings" method="post">
    ${hidden("revision",c.revision)}
    <div class="columns">
    <section class="card"><div class="spread"><h2>Application</h2><strong class="dcStatus">${state}</strong></div>
    ${id("app","Application")}
    ${id("guild","Server")}
    <p id="dcInvite"></p>
    ${secret("token","Bot token")}
    ${secret("secret","OAuth2 client secret")}
    <small>Windows protects both credentials on this host. Changing applications requires both new values.</small></section>
    <section class="card"><div class="spread"><h2>Channels</h2>${external(portal,"Developer Portal")}</div>
    ${id("stats","Stats channel","Private /silk, /characters and /stats replies for linked players.")}
    ${id("status","Status channel","Online count and server availability.")}
    ${id("globals","Globals channel","Messages from public Global chat scrolls.")}
    ${toggle("worldAlerts","Post Unique alerts, party openings, seasonal countdowns, PvP results and weekly standings in Server status",c.worldAlerts)}
    <small>Includes a Monday summary of the past seven days and current leaders. No mentions.</small>
    <small>OAuth2 redirect</small><code>https://${e(c.host)}/community/discord/callback</code></section></div>
    <section class="card panelgap"><h2>Member sync</h2>
    <p>Both options require Server Members Intent. Role sync also requires Manage Roles.</p>
    ${toggle("subscriptions","Sync Discord subscribers and apply configured rewards",c.subscriptions)}
    ${toggle("syncRoles","Manage Members, Player and [GM] roles automatically",c.roles||c.roleError)}
    ${c.roleError?'<p class="error">Check the existing role IDs or disable role sync before saving.</p>':""}
    <fieldset id="dcRoles"><legend>Discord role IDs</legend><div class="columns">
    ${id("members","Members","After server screening.",c.roles)}${id("player","Player","Linked game accounts.",c.roles)}
    ${id("gm","[GM]","Mirrors Staff membership.",c.roles)}${id("staff","Staff","Read only. Assigned manually.",c.roles)}</div>
    <small>Use these exact role names. Keep automatic roles unprivileged and below the bot.</small></fieldset></section>
    <section class="card"><h2>Verify and save</h2>
    <p>Check access verifies bot identity, channel visibility and optional member access without posting. Test sign-in and posting separately after saving.</p>
    ${pass("current",true)}
    <div class="error" role="alert"></div><p id="dcResult" role="status"></p>
    <div class="buttons"><button value="check" class="outline">Check access</button>
    <button value="save">${c.paused?"Save and resume":"Save connection"}</button>
    ${c.configured&&!c.paused?'<button value="pause" class="outline" formnovalidate>Pause integration</button>':""}</div></section></form>`;
}

export function mount(root){
    const form=root.querySelector('form[data-action="discord-settings"]');
    if(!form)return;
    const fields=form.elements,roles=root.getElementById("dcRoles"),invite=root.getElementById("dcInvite");
    function refresh(){
        root.getElementById("dcResult").textContent="";
        roles.disabled=roles.hidden=!fields.syncRoles.checked;
        const app=fields.app.value,guild=fields.guild.value;
        invite.innerHTML=[app,guild].every(v=>/^[1-9]\d{16,19}$/.test(v))
            ?external("https://discord.com/oauth2/authorize?client_id="+app+"&scope=bot%20applications.commands&permissions=3072&guild_id="+guild+"&disable_guild_select=true","Install bot on this server")
            :"Enter both IDs to generate an install link.";
    }
    form.addEventListener("input",refresh);
    refresh();
}

export async function submit(action,b,form,{api,toast,render}){
    const result=form.querySelector("#dcResult");
    result.textContent="";
    if(action==="pause"&&!confirm("Pause Discord sign-in, the bot and all syncing? Saved settings and assigned roles remain."))return;
    if(action==="save"&&!confirm("Reconnect the bot with these channels and sync options? Enabling sync can change member roles or grant configured rewards. Disabling role sync clears the mapping and leaves existing roles in place."))return;
    const {revision,current,app,guild,stats,status,globals,token,secret,members,player,gm,staff}=b;
    const buttons=form.querySelectorAll("button");
    buttons.forEach(button=>button.disabled=true);
    try{
        result.textContent=action==="pause"?"Pausing…":"Checking Discord…";
        await api("discord-settings",{action,revision,current,...(action==="pause"?{}:{
            app,guild,stats,status,globals,token,secret,subscriptions:!!b.subscriptions,
            syncRoles:!!b.syncRoles,worldAlerts:!!b.worldAlerts,roles:{members,player,gm,staff}})});
        if(action==="check"){
            result.textContent="Access verified. Re-enter your current password and save to apply.";
            return;
        }
        toast("Settings saved. Allow 15 seconds for Discord to reload.");
        await render();
    }catch(error){result.textContent="";throw error}
    finally{buttons.forEach(button=>button.disabled=false)}
}
