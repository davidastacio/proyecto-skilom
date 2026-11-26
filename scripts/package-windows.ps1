param(
    [Parameter(Mandatory)][ValidatePattern('^[a-zA-Z0-9._-]+$')][string]$Version,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [string]$Binary
)
$ErrorActionPreference = 'Stop'
$repoDir = [IO.Path]::GetFullPath((Split-Path $PSScriptRoot -Parent)).TrimEnd('\')
$outputDir = [IO.Path]::GetFullPath($OutputDirectory).TrimEnd('\')
if ($outputDir.Equals($repoDir, [StringComparison]::OrdinalIgnoreCase) -or $outputDir.StartsWith($repoDir + '\', [StringComparison]::OrdinalIgnoreCase)) {
    throw 'La distribucion debe generarse fuera del repositorio de codigo fuente.'
}
if (-not $Binary) { $Binary = Join-Path $repoDir 'target\diag\victory.exe' }
if (-not (Test-Path -LiteralPath $Binary -PathType Leaf)) { throw 'Compila primero: cargo build --locked --profile diag -p victory --features diagnostics' }
$name = "proyecto-skilom-$Version-windows-x64"
$package = Join-Path $outputDir $name
if (Test-Path -LiteralPath $package) { throw "Ya existe $package. Usa otra carpeta de salida o una version nueva." }
New-Item -ItemType Directory -Path $package,(Join-Path $package 'scripts'),(Join-Path $package 'docs') -Force | Out-Null
Copy-Item -LiteralPath $Binary -Destination (Join-Path $package 'victory.exe')
foreach ($file in @('LICENSE', 'README.md', 'UPSTREAM.md')) {
    Copy-Item -LiteralPath (Join-Path $repoDir $file) -Destination (Join-Path $package $file)
}
foreach ($file in @('Skilom.ps1', 'Abrir Skilom.cmd', 'Probar juego NVIDIA.cmd', 'Preparar FSR.ps1', 'Preparar FSR.cmd')) {
    Copy-Item -LiteralPath (Join-Path $repoDir ('portable\' + $file)) -Destination (Join-Path $package $file)
}
Copy-Item -LiteralPath (Join-Path $repoDir 'portable\victory.portable.toml') -Destination (Join-Path $package 'victory.toml')
Copy-Item -LiteralPath (Join-Path $repoDir 'scripts\play.ps1') -Destination (Join-Path $package 'scripts\play.ps1')
foreach ($file in @('nvidia-frame-generation.md', 'fidelityfx-license.txt')) {
    Copy-Item -LiteralPath (Join-Path $repoDir ('docs\' + $file)) -Destination (Join-Path $package ('docs\' + $file))
}
Get-ChildItem -LiteralPath $package -Filter '*.cmd' | ForEach-Object {
    $content = [IO.File]::ReadAllText($_.FullName)
    [IO.File]::WriteAllText($_.FullName, ($content -replace '\r?\n', "`r`n"), [Text.UTF8Encoding]::new($false))
}
$revision = (& git -C $repoDir rev-parse HEAD).Trim()
if ($LASTEXITCODE -ne 0) { throw 'No se pudo identificar la revision del codigo.' }
$sourceInfo = @(
    'Proyecto Skilom - EXPERIMENTAL, sin validar en juego',
    "Version del paquete: $Version",
    "Revision del codigo: $revision",
    "Codigo fuente correspondiente: https://github.com/davidastacio/proyecto-skilom/tree/$revision",
    'Origen: https://github.com/Belobug/VIctory-Belobug-AMD',
    'Licencia: GPL-3.0-or-later; conserva los creditos de UPSTREAM.md y LICENSE.',
    'Las DLL de AMD, el runtime MSVC, los juegos, las caches y las herramientas de compilacion no vienen incluidos.',
    'Preparar FSR.cmd obtiene las DLL exactas del SDK oficial de AMD y verifica SHA256 y firma.',
    'Primera comprobacion: Abrir Skilom.cmd. Primer intento de juego: Probar juego NVIDIA.cmd.',
    'Frame Generation desactivado por defecto. No se ha prometido un rendimiento ni inicio correcto del juego.'
)
[IO.File]::WriteAllLines((Join-Path $package 'VERSION.txt'), $sourceInfo, [Text.UTF8Encoding]::new($false))
$zip = Join-Path $outputDir ($name + '.zip')
Compress-Archive -LiteralPath $package -DestinationPath $zip -CompressionLevel Optimal
$hash = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant()
[IO.File]::WriteAllText(($zip + '.sha256'), "$hash  $name.zip`n", [Text.UTF8Encoding]::new($false))
Write-Output $zip
Write-Output "SHA256=$hash"
