# Télécharge la version figée de PDFium dans vendor/pdfium et vérifie son empreinte.
# La version doit rester celle que vise pdfium-render (voir crates/filigrane-core).
param(
    [string]$Version = "8179",
    [string]$Empreinte = "836a77c9053f624839c66010cddea7b675628a36b8831d2330178bb169d241b6",
    [string]$Destination = (Join-Path $PSScriptRoot "..\vendor\pdfium")
)
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$url = "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F$Version/pdfium-win-x64.tgz"
$temp = Join-Path ([IO.Path]::GetTempPath()) ("pdfium-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $temp | Out-Null
try {
    $archive = Join-Path $temp "pdfium.tgz"
    Invoke-WebRequest -Uri $url -OutFile $archive -UseBasicParsing
    $obtenue = (Get-FileHash $archive -Algorithm SHA256).Hash.ToLower()
    if ($obtenue -ne $Empreinte) { throw "Empreinte inattendue : $obtenue" }

    & "$env:SystemRoot\System32\tar.exe" -xf $archive -C $temp
    if ($LASTEXITCODE -ne 0) { throw "Archive illisible" }

    New-Item -ItemType Directory -Force -Path $Destination | Out-Null
    Copy-Item (Join-Path $temp "bin\pdfium.dll") $Destination -Force
    Copy-Item (Join-Path $temp "LICENSE") $Destination -Force
    if (Test-Path (Join-Path $temp "licenses")) {
        Copy-Item (Join-Path $temp "licenses") $Destination -Recurse -Force
    }
    Write-Output "PDFium $Version pret dans $Destination"
}
finally {
    Remove-Item $temp -Recurse -Force
}
