param(
    [Parameter(Mandatory)][string]$Setup,
    [Parameter(Mandatory)][string]$Portable
)

$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'Run only on a disposable GitHub-hosted Windows runner.'
}

$local = [Environment]::GetFolderPath('LocalApplicationData')
$app = Join-Path $local 'Programs\Cotes'
$data = Join-Path $local 'Cotes'
$start = Join-Path ([Environment]::GetFolderPath('Programs', 'DoNotVerify')) 'Cotes.lnk'
$desktop = Join-Path ([Environment]::GetFolderPath('DesktopDirectory', 'DoNotVerify')) 'Cotes.lnk'
$files = 'Cotes.exe', 'Cotes.ico', 'README.md', 'Fluent-LICENSE.txt', 'Inter-OFL.txt'
$assembly = [Reflection.Assembly]::Load([IO.File]::ReadAllBytes((Convert-Path -LiteralPath $Setup)))
$package = $assembly.GetType('CotesSetup.Package', $true)
$product = $package::ProductCode
foreach ($path in $app, $data, $start, $desktop, "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$product") {
    if (Test-Path -LiteralPath $path) { throw "Existing Cotes installation or data at $path" }
}

$shell = New-Object -ComObject WScript.Shell
Add-Type -Namespace CotesSmoke -Name Diagnostics -MemberDefinition @'
    [System.Runtime.InteropServices.DllImport("msi.dll", CharSet = System.Runtime.InteropServices.CharSet.Unicode)]
    public static extern int MsiEnableLog(int mode, string file, int flags);
'@
$log = Join-Path $env:RUNNER_TEMP 'cotes-msi.log'
$fixture = Join-Path $data 'setup-test.txt'
$installed = $false
New-Item -ItemType Directory -Path $data | Out-Null
try {
    Set-Content -LiteralPath $fixture -Value 'Keep this local note.' -NoNewline
    $original = (Get-FileHash -LiteralPath $fixture).Hash
    foreach ($shortcut in $false, $true) {
        [void][CotesSmoke.Diagnostics]::MsiEnableLog(0x1fff, $log, 0)
        try { $result = $package::Install($shortcut) }
        finally { [void][CotesSmoke.Diagnostics]::MsiEnableLog(0, $null, 0) }
        if ($result -ne 0) {
            Select-String -LiteralPath $log -Pattern 'Return value 3|Error [0-9]{4}' -Context 4,0 |
                Select-Object -First 4 | Out-String | Write-Host
            throw "Install failed with code $result (desktop=$shortcut)"
        }
        $installed = $true
        foreach ($file in $files) {
            $expected = (Get-FileHash -LiteralPath (Join-Path $Portable $file)).Hash
            if ((Get-FileHash -LiteralPath (Join-Path $app $file)).Hash -ne $expected) {
                throw "Installed file differs from the release: $file"
            }
        }
        if ((Test-Path -LiteralPath $desktop) -ne $shortcut) { throw 'Wrong desktop shortcut state' }
        foreach ($link in $start, $desktop) {
            if ($link -eq $desktop -and !$shortcut) { continue }
            if (!(Test-Path -LiteralPath $link) -or $shell.CreateShortcut($link).TargetPath -ne "$app\Cotes.exe") {
                throw "Missing or misdirected shortcut: $link"
            }
        }
    }
} finally {
    if ($installed) {
        $remove = Start-Process -FilePath "$env:SystemRoot\System32\msiexec.exe" -WindowStyle Hidden -Wait -PassThru -ArgumentList '/x', $product, '/qn', '/norestart'
        if ($remove.ExitCode -ne 0) { throw "Uninstall failed with code $($remove.ExitCode)" }
    }
}

foreach ($path in @($start, $desktop) + @($files | ForEach-Object { Join-Path $app $_ })) {
    if (Test-Path -LiteralPath $path) { throw "Uninstall left $path" }
}
if ((Get-FileHash -LiteralPath $fixture).Hash -ne $original) { throw 'Local data changed' }
Remove-Item -LiteralPath $fixture
if (!(Get-ChildItem -LiteralPath $data -Force)) { Remove-Item -LiteralPath $data }
Write-Host 'Install, repair, shortcuts, uninstall and local data preservation verified.'
