# Inspect the delivered offline installer without running the extracted executable.
param([Parameter(Mandatory)][string]$Installer, [Parameter(Mandatory)][string]$Runtime)
$ErrorActionPreference = 'Stop'
$folder = Join-Path $env:RUNNER_TEMP ([guid]::NewGuid().ToString())
New-Item -ItemType Directory -Path $folder | Out-Null
try {
    & 7z e -y "-o$folder" $Installer '-ir!*webview2*.exe' | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "Unable to inspect offline WebView2" }
    $offline = @(Get-ChildItem -LiteralPath $folder -File -Filter '*.exe')
    if ($offline.Count -ne 1) { throw "Expected a single embedded WebView2 installer" }
    $crt = @(Get-ChildItem -LiteralPath $Runtime -File |
        Where-Object { $_.Name -match '^(msvcp140|vcruntime140|concrt140).*\.dll$' })
    if ($crt.Count -lt 4) { throw "Incomplete app-local CRT" }
    $inventory = foreach ($file in ($offline + $crt)) {
        $signature = Get-AuthenticodeSignature -LiteralPath $file.FullName
        if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation,') {
            throw "Unverified Microsoft file $($file.Name)"
        }
        [ordered]@{
            name = $file.Name
            version = $file.VersionInfo.FileVersion
            publisher = $signature.SignerCertificate.Subject
            bytes = $file.Length
            sha256 = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        }
    }
    $inventory | ConvertTo-Json | Set-Content -Encoding utf8 performance/microsoft.json
} finally {
    Remove-Item -LiteralPath $folder -Recurse -Force
}
