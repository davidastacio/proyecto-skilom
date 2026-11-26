param(
    [string]$GameExe,
    [switch]$Check,
    [ValidateSet('auto', 'nvidia', 'amd')][string]$Gpu = 'nvidia',
    [ValidateSet('off', 'fsr3')][string]$FrameGeneration = 'off',
    [ValidateSet('quality', 'balanced', 'performance')][string]$Upscale = 'quality',
    [ValidateSet('1920x1080', '2560x1440', '3840x2160')][string]$Output = '1920x1080',
    [ValidateRange(1, 240)][int]$BaseFps = 30,
    [switch]$ExperimentalPatches
)
$ErrorActionPreference = 'Stop'
$runtime = Join-Path $PSScriptRoot 'victory.exe'
if (-not (Test-Path -LiteralPath $runtime)) { throw 'Falta victory.exe. Descarga el ZIP de Windows en Releases y extraelo por completo.' }
if (-not $env:LOCALAPPDATA) { throw 'No se encontro LOCALAPPDATA para guardar los datos de Skilom.' }
$userData = Join-Path $env:LOCALAPPDATA 'Skilom'
$env:VICTORY_CONFIG = Join-Path $PSScriptRoot 'victory.toml'
$env:VICTORY_CACHE_DIR = Join-Path $userData 'cache'
$env:VICTORY_DATA_DIR = Join-Path $userData 'datos'
$env:VICTORY_FIDELITYFX_DIR = Join-Path $PSScriptRoot 'fidelityfx'
# The launcher owns these controls; a previous experiment in this shell
# must not activate an audio worker before command-line parsing.
Remove-Item Env:VICTORY_AUDIO_CAPTURE,Env:VICTORY_AUDIO_CAPTURE_OF -ErrorAction SilentlyContinue
if ($Check) {
    & $runtime --version
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    & $runtime config
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    Write-Host "Datos del usuario: $userData"
    Write-Host 'Comprobacion terminada. No se inicio el juego ni una prueba de GPU.'
    exit 0
}
if (-not $GameExe) { $GameExe = (Read-Host 'Ruta completa del ejecutable Xbox Series compatible').Trim().Trim('"') }
if (-not (Test-Path -LiteralPath $GameExe -PathType Leaf)) { throw 'El ejecutable indicado no existe.' }
$GameExe = (Resolve-Path -LiteralPath $GameExe).Path
$env:VICTORY_GAME_DIR = Split-Path $GameExe -Parent
$required = @('amd_fidelityfx_upscaler_dx12.dll')
if ($FrameGeneration -eq 'fsr3') { $required += 'amd_fidelityfx_framegeneration_dx12.dll' }
foreach ($name in $required) {
    if (-not (Test-Path -LiteralPath (Join-Path $env:VICTORY_FIDELITYFX_DIR $name))) {
        throw "Falta $name. Ejecuta primero Preparar FSR.cmd."
    }
}
$logs = Join-Path $userData 'logs'
New-Item -ItemType Directory -Path $logs -Force | Out-Null
$log = Join-Path $logs ('skilom-' + (Get-Date -Format 'yyyyMMdd-HHmmss') + '.txt')
Write-Host "Registro de esta prueba: $log"
Write-Host "Perfil $Gpu : $Output / $Upscale / $BaseFps FPS base / Frame Generation $FrameGeneration"
Write-Host 'Estado experimental: el inicio del juego y el rendimiento no estan validados.'
Start-Transcript -LiteralPath $log -Force | Out-Null
try {
    & (Join-Path $PSScriptRoot 'scripts\play.ps1') -Exe $GameExe -Gpu $Gpu -Upscale $Upscale -Output $Output -BaseFps $BaseFps -FrameGeneration $FrameGeneration -Runtime $runtime -Safe:(-not $ExperimentalPatches) -More @{ VICTORY_CARD_AWAKE = '0' }
    $result = $LASTEXITCODE
    Write-Host "Codigo de salida: $result"
} finally {
    Stop-Transcript | Out-Null
}
exit $result
