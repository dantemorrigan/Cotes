param(
    [Parameter(Mandatory)][string]$Name,
    [Parameter(Mandatory)][string]$Publisher,
    [Parameter(Mandatory)][string]$PublisherDisplayName,
    [string]$Zip = "$PSScriptRoot\..\Cotes-Windows-x64-0.9.2.zip",
    [string]$DisplayName = 'Cotes'
)
$ErrorActionPreference = 'Stop'
if ($Name -notmatch '^[a-zA-Z0-9.-]{3,50}$' -or $Publisher -notlike 'CN=?*') { throw 'Check Partner Center identity' }
$sdk = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\makeappx.exe" -ErrorAction SilentlyContinue | Sort-Object FullName -Descending | Select-Object -First 1

$work = Join-Path $PSScriptRoot ([guid]::NewGuid())
$stage = Join-Path $work 'package'
$check = Join-Path $work 'verify'
$out = Join-Path (Split-Path -Parent $PSScriptRoot) 'Cotes-Windows-x64-0.9.2.msix'
if (Test-Path $out) { throw "Move previous package first: $out" }
if (Test-Path "$Zip.sha256") {
    if ((Get-FileHash $Zip).Hash -ne ((Get-Content "$Zip.sha256" -First 1) -split '\s+')[0]) { throw 'ZIP checksum mismatch' }
}
try {
    Expand-Archive -LiteralPath $Zip -DestinationPath $stage
    if ((Get-ChildItem $stage -Recurse -File).Count -ne 5) { throw 'Unexpected portable archive' }
    foreach ($file in 'Cotes.exe','Cotes.ico','README.md','Fluent-LICENSE.txt','Inter-OFL.txt') {
        if (!(Test-Path "$stage\$file" -PathType Leaf)) { throw "Missing $file" }
    }
    Copy-Item "$PSScriptRoot\Assets" $stage -Recurse
    [xml]$m = Get-Content "$PSScriptRoot\AppxManifest.xml" -Raw -Encoding UTF8
    $packageVersion = [version]$m.Package.Identity.Version
    if ($packageVersion.Major -lt 1 -or $packageVersion.Revision -ne 0) { throw "Invalid Microsoft Store package version" }
    $m.Package.Identity.SetAttribute('Name',$Name)
    $m.Package.Identity.SetAttribute('Publisher',$Publisher)
    $m.Package.Properties.PublisherDisplayName = $PublisherDisplayName
    $m.Package.Properties.DisplayName = $DisplayName
    $m.Package.Applications.Application.VisualElements.SetAttribute('DisplayName',$DisplayName)
    $m.Save("$stage\AppxManifest.xml")
    if (!$sdk) {
        $base = 'https://api.nuget.org/v3-flatcontainer/microsoft.windows.sdk.buildtools'
        $version = '10.0.26100.3916'
        Invoke-WebRequest "$base/$version/microsoft.windows.sdk.buildtools.$version.nupkg" -OutFile "$work/sdk.zip" -UseBasicParsing
        if ((Get-FileHash "$work/sdk.zip").Hash -ne '9cb064e5815cd3f3ae89ee223c82f7091be0caa07507e38b871137e4ea3d5d33') { throw 'Unexpected SDK hash' }
        Expand-Archive "$work/sdk.zip" "$work/sdk"
        $sdk = Get-Item "$work/sdk/bin/10.0.26100.0/x64/makeappx.exe"
    }
    & $sdk.FullName pack /d $stage /p "$work\candidate.msix" /o
    if ($LASTEXITCODE) { throw 'MakeAppx pack failed' }
    & $sdk.FullName unpack /p "$work\candidate.msix" /d $check /o
    if ($LASTEXITCODE) { throw 'MakeAppx unpack failed' }
    foreach ($file in Get-ChildItem $stage -Recurse -File) {
        $copy = $check + $file.FullName.Substring($stage.Length)
        if ((Get-FileHash $file.FullName).Hash -ne (Get-FileHash $copy).Hash) { throw "Changed $copy" }
    }
    Move-Item "$work\candidate.msix" $out
    ((Get-FileHash $out).Hash.ToLowerInvariant() + '  ' + (Split-Path $out -Leaf)) | Set-Content "$out.sha256" -Encoding ascii
    Get-Content "$out.sha256"
} finally {
    if (Test-Path $work) { Remove-Item -LiteralPath $work -Recurse -Force }
}
