$ErrorActionPreference = 'Stop'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$destination = Join-Path $PSScriptRoot 'fidelityfx'
New-Item -ItemType Directory -Path $destination -Force | Out-Null
$base = 'https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/v2.4.0/Kits/FidelityFX/signedbin/'
$files = [ordered]@{
    'amd_fidelityfx_upscaler_dx12.dll' = 'AAD4FCCCCB29084A655F9A4F9F613BD22C8C03FB4A0F8840148CC6543B4CCACE'
    'amd_fidelityfx_framegeneration_dx12.dll' = 'E6843252F58B0341A0D80F6A20BC0D840643EE95BC48C22CAC08745344577BB6'
}
foreach ($entry in $files.GetEnumerator()) {
    $target = Join-Path $destination $entry.Key
    if ((Test-Path -LiteralPath $target) -and (Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash -eq $entry.Value) {
        Write-Host "Ya verificado: $($entry.Key)"
        continue
    }
    $temporary = $target + '.download.dll'
    Write-Host "Descargando desde el SDK oficial de AMD: $($entry.Key)"
    Invoke-WebRequest -UseBasicParsing -Uri ($base + $entry.Key) -OutFile $temporary
    if ((Get-FileHash -LiteralPath $temporary -Algorithm SHA256).Hash -ne $entry.Value) {
        throw "La suma SHA256 de $($entry.Key) no coincide con la version validada. No se instalara."
    }
    $signature = Get-AuthenticodeSignature -LiteralPath $temporary
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'Advanced Micro Devices') {
        throw "La firma de AMD no se pudo verificar para $($entry.Key). No se instalara."
    }
    Move-Item -LiteralPath $temporary -Destination $target -Force
}
Write-Host 'FidelityFX preparado. No se ha iniciado el juego.'
