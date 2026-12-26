param(
    [Parameter(Mandatory)][string]$Portable,
    [string]$OutDir = "$PSScriptRoot\build",
    [string]$WixBin
)

$ErrorActionPreference = 'Stop'
$payload = (Resolve-Path -LiteralPath $Portable).Path
$files = 'Cotes.exe','Cotes.ico','README.md','Fluent-LICENSE.txt','Inter-OFL.txt'
foreach ($name in $files) {
    if (!(Test-Path -LiteralPath "$payload\$name" -PathType Leaf)) { throw "Missing $name" }
}
$version = (Get-Item -LiteralPath "$payload\Cotes.exe").VersionInfo.ProductVersion
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Expected a release version in Cotes.exe' }

$out = (New-Item -ItemType Directory -Force -Path $OutDir).FullName
$setup = Join-Path $out "Cotes-Setup-$version-x64.exe"
$work = (New-Item -ItemType Directory -Path "$out\$([Guid]::NewGuid())").FullName
$framework = "$env:SystemRoot\Microsoft.NET\Framework64\v4.0.30319"

function Invoke-BuildTool($tool, [string[]]$arguments) {
    & $tool @arguments
    if ($LASTEXITCODE) { throw "$tool failed ($LASTEXITCODE)" }
}

try {
    if (!$WixBin) {
        $url = 'https://github.com/wixtoolset/wix3/releases/download/wix3141rtm/wix314-binaries.zip'
        Invoke-WebRequest $url -OutFile "$work\wix.zip" -UseBasicParsing
        if ((Get-FileHash "$work\wix.zip").Hash -ne '6ac824e1642d6f7277d0ed7ea09411a508f6116ba6fae0aa5f2c7daa2ff43d31') {
            throw 'Unexpected WiX Toolset archive'
        }
        $WixBin = "$work\wix"
        Expand-Archive -LiteralPath "$work\wix.zip" -DestinationPath $WixBin
    }
    $code = [Guid]::NewGuid().ToString('B').ToUpperInvariant()
    Invoke-BuildTool "$WixBin\candle.exe" @(
        '-nologo', '-arch', 'x64', "-dPayload=$payload", "-dVersion=$version", "-dProductCode=$code",
        '-out', "$work\Cotes.wixobj", "$PSScriptRoot\Cotes.wxs"
    )
    Invoke-BuildTool "$WixBin\light.exe" @(
        '-nologo', '-sval', '-spdb', '-out', "$work\Cotes.msi", "$work\Cotes.wixobj"
    )

    @"
using System.Reflection;
[assembly: AssemblyTitle("Cotes Setup")]
[assembly: AssemblyCompany("Cotes")]
[assembly: AssemblyProduct("Cotes")]
[assembly: AssemblyVersion("$version")]
[assembly: AssemblyFileVersion("$version")]
namespace CotesSetup {
    public static partial class Package {
        public const string ProductCode = "$code";
        public const string Release = "$version";
    }
}
"@ | Set-Content -LiteralPath "$work\Version.cs" -Encoding utf8

    Invoke-BuildTool "$framework\csc.exe" @(
        '/nologo', '/target:winexe', '/platform:x64', '/optimize+', '/codepage:65001', '/warnaserror+',
        "/out:$setup", "/win32manifest:$PSScriptRoot\app.manifest", "/win32icon:$payload\Cotes.ico",
        "/resource:$work\Cotes.msi,Cotes.msi", "/resource:$PSScriptRoot\Dusk.jpg,Dusk.jpg",
        "/resource:$PSScriptRoot\Window.xaml,Window.xaml", "/resource:$PSScriptRoot\..\store\Assets\Logo150.png,Logo.png",
        '/reference:System.Xaml.dll', "/reference:$framework\WPF\WindowsBase.dll",
        "/reference:$framework\WPF\PresentationCore.dll", "/reference:$framework\WPF\PresentationFramework.dll",
        "$work\Version.cs", "$PSScriptRoot\Package.cs", "$PSScriptRoot\Window.cs"
    )
    $digest = (Get-FileHash -LiteralPath $setup).Hash.ToLowerInvariant()
    "$digest  $(Split-Path -Leaf $setup)" | Set-Content -LiteralPath "$setup.sha256" -Encoding ascii
    Write-Host "$setup ($digest)"
} finally {
    if ((Split-Path -Parent $work) -eq $out -and (Test-Path -LiteralPath $work)) {
        Remove-Item -LiteralPath $work -Recurse -Force
    }
}
