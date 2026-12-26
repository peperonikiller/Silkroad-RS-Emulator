# Build a separate headless renderer from the matching Rust client. No client checkout edits.
param([Parameter(Mandatory)][string]$Client,[Parameter(Mandatory)][string]$Server,[Parameter(Mandatory)][string]$Build)
$ErrorActionPreference="Stop"
if(Test-Path -LiteralPath $Build){throw "Choose a new build directory"}
New-Item -ItemType Directory -Path $Build|Out-Null
$Build=(Resolve-Path $Build).Path
New-Item -ItemType Junction -Path "$Build/Silkroad-RS-Emulator" -Target (Resolve-Path $Server).Path|Out-Null
$stage=New-Item -ItemType Directory -Path "$Build/wardrobe"
foreach($entry in 'src','Cargo.toml','Cargo.lock','skill-audit','tests'){Copy-Item -Recurse -LiteralPath "$Client/$entry" -Destination $stage}
$main="$stage/src/main.rs"
$src=Get-Content -Raw $main
if($src.IndexOf('fn main() -> Result<()> {') -lt 0){throw "Check client entry point"}
$src.Replace('fn main() -> Result<()> {','mod wardrobe; fn main() -> Result<()> { wardrobe::render() } fn unused_client() -> Result<()> {')|Set-Content $main -Encoding utf8NoBOM
Copy-Item "$PSScriptRoot/wardrobe.rs" "$stage/src/wardrobe.rs"
cargo build --manifest-path "$stage/Cargo.toml" --locked --bin silkroad-rust-client
if($LASTEXITCODE){throw "Renderer build failed"}
