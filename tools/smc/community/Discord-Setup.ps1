# Run locally as the Windows user who hosts the RustyRoad portal.
param(
    [Parameter(Mandatory)][ValidatePattern('^[1-9][0-9]{16,19}$')][string]$GuildId,
    [Parameter(Mandatory)][ValidatePattern('^[1-9][0-9]{16,19}$')][string]$StatsId,
    [Parameter(Mandatory)][ValidatePattern('^[1-9][0-9]{16,19}$')][string]$StatusId,
    [Parameter(Mandatory)][ValidatePattern('^[1-9][0-9]{16,19}$')][string]$GlobalsId,
    [switch]$Check
)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Windows.Forms,System.Drawing,System.Security
[Windows.Forms.Application]::EnableVisualStyles()
$dir=Join-Path $env:LOCALAPPDATA 'SilkyRoad\SMC'
$file=Join-Path $dir 'discord.protected'
$hostname=(Get-Content (Join-Path $dir 'community.json') -Raw | ConvertFrom-Json).publicHost
if($hostname -notmatch '^[a-z0-9.-]+$'){throw 'Check the public website host.'}
$form=New-Object Windows.Forms.Form
$form.Text='RustyRoad Discord setup - Connection check'
$form.ClientSize=New-Object Drawing.Size(575,495)
$form.StartPosition='CenterScreen'
$form.FormBorderStyle='FixedDialog'
$form.MaximizeBox=$false
$form.Font=New-Object Drawing.Font('Segoe UI',10)
function New-SetupElement($kind,$label,$x,$y,$width,$height){
    $control=New-Object "Windows.Forms.$kind"
    $control.Text=$label
    $control.SetBounds($x,$y,$width,$height)
    $form.Controls.Add($control)
    $control
}
[void](New-SetupElement Label 'Add this exact redirect under OAuth2 in the Discord Developer Portal.' 18 16 540 24)
$url=New-SetupElement TextBox "https://$hostname/community/discord/callback" 18 44 537 28
$url.ReadOnly=$true
[void](New-SetupElement Label 'Application ID (General Information)' 18 86 537 23)
$appId=New-SetupElement TextBox '' 18 110 537 28
[void](New-SetupElement Label 'Client secret (OAuth2)' 18 148 537 23)
$secret=New-SetupElement TextBox '' 18 172 537 28
[void](New-SetupElement Label 'Bot token (Bot tab)' 18 210 537 23)
$token=New-SetupElement TextBox '' 18 234 537 28
$secret.UseSystemPasswordChar=$true
$token.UseSystemPasswordChar=$true
[void](New-SetupElement Label 'Grant View Channel and Send Messages. Optional role and subscriber sync need Server Members Intent. Manage sync in the website admin dashboard.' 18 274 538 54)
$install=New-SetupElement Button '1. Invite bot to server' 18 336 260 40
$save=New-SetupElement Button '2. Check connection and save' 294 336 260 40
$info=New-SetupElement Label 'Keep tokens out of chat. The website picks up saved settings automatically.' 18 392 538 85
$install.Add_Click({
    $id=$appId.Text.Trim()
    if($id -notmatch '^[1-9][0-9]{16,19}$'){$info.Text='Enter the Application ID first.';return}
    $link="https://discord.com/oauth2/authorize?client_id=$id&scope=bot%20applications.commands&permissions=3072&guild_id=$GuildId&disable_guild_select=true"
    [Diagnostics.Process]::Start((New-Object Diagnostics.ProcessStartInfo -Property @{FileName=$link;UseShellExecute=$true})) | Out-Null
})
$save.Add_Click({
    $id=$appId.Text.Trim()
    if($id -notmatch '^[1-9][0-9]{16,19}$' -or $secret.Text.Trim() -notmatch '^\S{16,250}$' -or ($token.Text.Trim() -replace '^Bot\s+','') -notmatch '^\S{30,250}$'){
        $info.Text='Check all three fields.';return
    }
    $save.Enabled=$false
    $step='Bot identity'
    $resultFile=Join-Path $dir 'discord-setup-status.txt'
    try{
        [Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12
        $info.Text='Checking Discord application and installed channels...'
        $form.Refresh()
        $headers=@{Authorization='Bot '+($token.Text.Trim() -replace '^Bot\s+','');'User-Agent'="DiscordBot (https://$hostname, 1.0)"}
        $app=Invoke-RestMethod 'https://discord.com/api/v10/users/@me' -Headers $headers -TimeoutSec 10 -MaximumRedirection 0
        if(!$app.bot -or $app.id -ne $id){$info.Text="The bot ID is $($app.id). Check that the Application ID above matches.";return}
        $step='Server membership'
        $guild=Invoke-RestMethod "https://discord.com/api/v10/guilds/$GuildId" -Headers $headers -TimeoutSec 8 -MaximumRedirection 0
        $channels=@{$StatsId='#rusty-bot';$StatusId='#server-status';$GlobalsId='#globals'}
        foreach($channel in $channels.Keys){
            $step=$channels[$channel]
            $checkChannel=Invoke-RestMethod "https://discord.com/api/v10/channels/$channel" -Headers $headers -TimeoutSec 8 -MaximumRedirection 0
            if($checkChannel.guild_id -ne $GuildId){throw 'Wrong guild'}
        }
        $step='Windows credential storage'
        $data=@{app=$id;secret=$secret.Text.Trim();token=($token.Text.Trim() -replace '^Bot\s+','');guild=$GuildId;stats=$StatsId;status=$StatusId;globals=$GlobalsId;subscriptions=$false}
        if([IO.File]::Exists($file)){
            $bytes=[Convert]::FromBase64String([IO.File]::ReadAllText($file))
            $prior=[Text.Encoding]::UTF8.GetString([Security.Cryptography.ProtectedData]::Unprotect($bytes,$null,'CurrentUser')) | ConvertFrom-Json
            $data.paused=$prior.paused -eq $true
            if($prior.guild -eq $GuildId){
                $data.subscriptions=$prior.subscriptions -ne $false
                if($prior.PSObject.Properties['roles']){$data.roles=$prior.roles}
            }
        }
        $data=$data | ConvertTo-Json -Compress
        $protected=[Security.Cryptography.ProtectedData]::Protect([Text.Encoding]::UTF8.GetBytes($data),$null,'CurrentUser')
        $tmp=Join-Path $dir ([IO.Path]::GetRandomFileName())
        [IO.File]::WriteAllText($tmp,[Convert]::ToBase64String($protected))
        if([IO.File]::Exists($file)){[IO.File]::Replace($tmp,$file,($file+'.previous'))}else{[IO.File]::Move($tmp,$file)}
        $secret.Clear();$token.Clear()
        $info.Text='Saved. You can close this window. Check Discord Integration in the admin dashboard.'
        [IO.File]::WriteAllText($resultFile,'Verified bot and three channels')
    }catch{
        $code=[int]$_.Exception.Response.StatusCode
        $reason=switch($code){
            401 {'Discord did not accept the bot token. Use the Bot tab, not the OAuth2 secret.'}
            403 {'Discord denied access. Confirm the bot is installed and can view this channel.'}
            404 {'Discord could not find this server or channel for the bot.'}
            429 {'Discord is rate limiting requests. Wait one minute and retry.'}
            default {if($step -eq 'Windows credential storage'){'Windows could not save the settings.'}else{'Check the network connection and retry.'}}
        }
        $info.Text="$step failed (HTTP $code). $reason"
        [IO.File]::WriteAllText($resultFile,"$step HTTP $code "+$_.Exception.GetType().Name)
    }
    finally{$save.Enabled=$true}
})
if(!$Check){[void]$form.ShowDialog()}
$form.Dispose()
