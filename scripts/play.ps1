# Starts the title with the settings this fork is played with (README.md, "How to run it").
#   scripts\play.ps1 -Exe <path of your own copy's executable>
# -Safe         without the newer, faster ways (the first thing to try when something is wrong)
# -RayTracing   the title's own ray-traced indirect light: lit interiors, about a third slower
# -Fsr4K        PC FidelityFX 4.1.2 at 3840x2160 (quality, balanced or performance)
# -Gpu nvidia   Select NVIDIA, portable FSR 3, 1080p and 30 base FPS
# -Upscale      Host temporal upscaling at -Output (defaults to 1080p)
# -FrameGeneration fsr3  Experimental FSR 3 interpolation (including RTX 30)
# -BaseFps      Limit rendered frames independently of generated frames
# -Build        target\diag (the default, the build all measurements are of) or target\release
# -More         other settings: -More @{VICTORY_PANEL='1'}
# Run it from a normal window, not as administrator: the driver then keeps its shader cache elsewhere.
param(
    [Parameter(Mandatory)][string]$Exe,
    [switch]$Safe,
    [switch]$RayTracing,
    [ValidateSet('quality', 'balanced', 'performance')][string]$Fsr4K,
    [ValidateSet('auto', 'nvidia', 'amd')][string]$Gpu = 'auto',
    [ValidateSet('quality', 'balanced', 'performance')][string]$Upscale,
    [ValidateSet('1920x1080', '2560x1440', '3840x2160')][string]$Output = '1920x1080',
    [ValidateSet('off', 'fsr3')][string]$FrameGeneration = 'off',
    [ValidateRange(1, 240)][int]$BaseFps,
    [ValidateSet('diag', 'release')][string]$Build = 'diag',
    [string]$Runtime,
    [hashtable]$More = @{}
)
$settings = @{
    VICTORY_TEXTURE_NO_WAIT = '1'; VICTORY_RELAY = '2'; VICTORY_WIDE_BACK = '1'; VICTORY_CARD_REHASH_RUNS = '1'
    VICTORY_JOIN_COPIES = '1'; VICTORY_INDIRECT_WINDOW = '1'; VICTORY_RELAY_COPY = '1'; VICTORY_CARD_STEPS = '2'
    VICTORY_INDIRECT_BATCH = '2'; VICTORY_MAP_THREADS = '1'; VICTORY_TITLE_PRIORITIES = '0'; VICTORY_CARD_AWAKE = '1'
    VICTORY_SHOW_AFTER = '1'; VICTORY_AMBIENT = '0.8'; VICTORY_D3D12_DRED = 'light'
}
if ($Safe) {
    $settings.VICTORY_UNDER_WIDE = '0'; $settings.VICTORY_LAND_ECHO = '0'
} else {
    $settings.VICTORY_THIN = '1'; $settings.VICTORY_JOIN_PARTS = '8'; $settings.VICTORY_UPLOAD_AHEAD = '1'
}
if ($RayTracing) { $settings.VICTORY_BVH_BUILDER = '1' }
if ($Fsr4K -and $Upscale) { throw 'Choose -Fsr4K or -Upscale, not both.' }
if ($Gpu -eq 'nvidia') {
    $settings.VICTORY_D3D12_ADAPTER = 'NVIDIA'
    $settings.VICTORY_FSR_VERSION = '3'
    if (-not $BaseFps) { $BaseFps = 30 }
    # Keep the first NVIDIA profile conservative; performance switches in
    # -More remain explicit, rather than assuming AMD measurements transfer.
    $settings.VICTORY_CARD_AWAKE = '0'
}
if ($Gpu -eq 'amd') { $settings.VICTORY_D3D12_ADAPTER = 'AMD' }
if ($Fsr4K) {
    $settings.VICTORY_FSR_4K = $Fsr4K.ToLowerInvariant()
    if ($Gpu -ne 'nvidia') { $settings.VICTORY_FSR_VERSION = '4.1.2' }
}
if ($FrameGeneration -eq 'fsr3' -and -not $Upscale -and -not $Fsr4K) { $Upscale = 'quality' }
if ($Upscale) {
    $settings.VICTORY_FSR = $Upscale.ToLowerInvariant()
    $settings.VICTORY_FSR_OUTPUT = $Output
}
$settings.VICTORY_FRAME_GENERATION = $FrameGeneration
if ($BaseFps) {
    $settings.VICTORY_FRAME_INTERVAL_MS = (1000.0 / $BaseFps).ToString('R', [Globalization.CultureInfo]::InvariantCulture)
}
foreach ($k in $More.Keys) { $settings[$k] = $More[$k] }

$victory = if ($Runtime) { [IO.Path]::GetFullPath($Runtime) } else { Join-Path $PSScriptRoot "..\target\$Build\victory.exe" }
if (-not (Test-Path $victory)) { Write-Host "No $victory. Build it first (README.md)."; exit 1 }
if (-not (Test-Path $Exe)) { Write-Host "No $Exe."; exit 1 }
# (Other settings left over in this window go; where your files are stays.)
$paths = 'VICTORY_CONFIG', 'VICTORY_GAME_DIR', 'VICTORY_CACHE_DIR', 'VICTORY_DATA_DIR', 'VICTORY_FIDELITYFX_DIR'
$inherited = @(Get-ChildItem Env:VICTORY_* | Where-Object { $_.Name -notin $paths })
foreach ($entry in $inherited) { Remove-Item "Env:$($entry.Name)" }
foreach ($k in $settings.Keys) { Set-Item "Env:$k" $settings[$k] }
$discarded = $inherited | Where-Object {
    $_.Name -notin $More.Keys -and -not $_.Value.Equals([Environment]::GetEnvironmentVariable($_.Name))
} | Sort-Object Name
if ($discarded) {
    Write-Host "Discarded inherited values for $($discarded.Name -join ', '). Use -More to pass them explicitly."
}
$Exe = (Resolve-Path $Exe).Path
Push-Location (Join-Path $PSScriptRoot '..')   # victory.toml is looked for here
try { & $victory run $Exe --execute } finally { Pop-Location }
