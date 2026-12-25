# Run on an isolated, disposable Windows runner. Software GL stays out of the package.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Only for hosted CI' }
$test = New-Item -ItemType Directory -Path (Join-Path $env:RUNNER_TEMP ([guid]::NewGuid()))
$env:LOCALAPPDATA = "$test\profile"
$library = New-Item -ItemType Directory -Path "$env:LOCALAPPDATA\Cotes" -Force
$fixture = '{"notes":{"a":{"id":"a","title":"Fixture","content":"# Windows","created":1,"updated":1,"pinned":true,"changed":1}},"base":{},"deleted":{},"owner":null}'
Set-Content "$library\notes.json" $fixture -Encoding utf8NoBOM
Invoke-WebRequest 'https://github.com/pal1000/mesa-dist-win/releases/download/26.3.3/mesa3d-26.3.3-release-msvc.7z' -OutFile "$test\mesa.7z"
if ((Get-FileHash "$test\mesa.7z").Hash -ne '13e1eac06eae95235d9fc539479e76249aae620073db2a9f3724c25a4d92f48c') { throw 'Mesa checksum mismatch' }
7z x "$test\mesa.7z" "-o$test" -y | Out-Null
if ($LASTEXITCODE) { throw 'Mesa extraction failed' }
$gl = Get-ChildItem $test -Recurse -Filter opengl32.dll | Where-Object { $_.DirectoryName -like '*\x64' } | Select-Object -First 1
if (!$gl) { throw 'Missing x64 Mesa' }
$env:GALLIUM_DRIVER = 'llvmpipe'
$exe = Join-Path $gl.DirectoryName 'Cotes.exe'
Copy-Item portable\Cotes.exe $exe
Add-Type -Namespace Cotes -Name Window -MemberDefinition '[System.Runtime.InteropServices.DllImport("user32.dll", CharSet=System.Runtime.InteropServices.CharSet.Unicode)]public static extern int GetClassName(IntPtr h, System.Text.StringBuilder b, int n);'
foreach ($pass in 1,2) {
    $app = Start-Process $exe -PassThru -WorkingDirectory $gl.DirectoryName
    try {
        for ($i=0; $i -lt 60; $i++) {
            Start-Sleep -Milliseconds 250
            $app.Refresh()
            if ($app.HasExited) { throw "Unexpected exit $($app.ExitCode)" }
            if ($app.MainWindowHandle) { break }
        }
        $cls = [Text.StringBuilder]::new(256)
        [void][Cotes.Window]::GetClassName($app.MainWindowHandle,$cls,256)
        Write-Host "Launch $pass, window $cls, title $($app.MainWindowTitle)"
        if ($cls.ToString() -notin @('Window Class','Cotes') -or $app.MainWindowTitle -ne 'Cotes') { throw 'Missing Cotes window' }
        Start-Sleep -Seconds 2
        if (!$app.Responding -or !$app.CloseMainWindow() -or !$app.WaitForExit(15000) -or $app.ExitCode) { throw 'Window failed to close normally' }
        if ((Get-Content "$library\notes.json" -Raw | ConvertFrom-Json).notes.a.content -ne '# Windows') { throw 'Fixture changed' }
    } finally {
        if (!$app.HasExited) { $app.Kill() }
    }
}
