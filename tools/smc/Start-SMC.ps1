param(
    [string] $Profile,
    [ValidateRange(1, 65535)]
    [int] $Port = 17888,
    [switch] $NoBrowser
)

$ErrorActionPreference = 'Stop'
$arguments = @((Join-Path $PSScriptRoot 'server.mjs'), '--port', "$Port")
if ($Profile) {
    $arguments += @('--profile', (Resolve-Path -LiteralPath $Profile).Path)
}
if (!$NoBrowser) {
    $arguments += '--open'
}

$nodeCmd = Get-Command node -ErrorAction SilentlyContinue
$node = if ($nodeCmd) { $nodeCmd.Source } elseif (Test-Path 'C:\Program Files\nodejs\node.exe') { 'C:\Program Files\nodejs\node.exe' } else { 'node' }

& $node @arguments
exit $LASTEXITCODE
