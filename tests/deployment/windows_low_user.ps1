$ErrorActionPreference = 'Stop'
$suffix = [Guid]::NewGuid().ToString('N').Substring(0, 10)
$name = 'cgw1' + $suffix
$password = 'Cg1!' + [Guid]::NewGuid().ToString('N') + 'aA'
$base = Join-Path $env:PUBLIC ('cg-w1-' + $suffix)
$userCreated = $false
try {
    New-Item -ItemType Directory -Path $base | Out-Null
    & python tests/deployment/windows_low_user_fixture.py $base
    if ($LASTEXITCODE -ne 0) { throw 'Could not create protected test fixture' }
    $secure = ConvertTo-SecureString $password -AsPlainText -Force
    New-LocalUser -Name $name -Password $secure -PasswordNeverExpires -UserMayNotChangePassword | Out-Null
    $userCreated = $true
    $users = Get-LocalGroup -SID 'S-1-5-32-545'
    Add-LocalGroupMember -Group $users -Member $name
    $credential = [System.Management.Automation.PSCredential]::new("${env:COMPUTERNAME}\$name", $secure)
    $escaped = $base.Replace("'", "''")
    $script = @"
`$ErrorActionPreference='Stop'
`$base='$escaped'
try { if ((Get-Content -LiteralPath (Join-Path `$base 'public.txt') -Raw) -ne 'fixture') { exit 10 } } catch { exit 11 }
foreach (`$name in @('credential','ledger','ledger.lock')) {
    try { Get-Content -LiteralPath (Join-Path `$base ('private\'+`$name)) -Raw | Out-Null; exit 12 }
    catch [System.UnauthorizedAccessException] { }
    catch { exit 13 }
}
foreach (`$name in @('credential','ledger','ledger.lock')) {
    try { Set-Content -LiteralPath (Join-Path `$base ('private\'+`$name)) -Value 'tampered'; exit 14 }
    catch [System.UnauthorizedAccessException] { }
    catch { exit 15 }
}
exit 0
"@
    $probe = Join-Path $base 'probe.ps1'
    [IO.File]::WriteAllText($probe, $script, [Text.Encoding]::UTF8)
    & python tests/deployment/windows_low_user_fixture.py $probe protect-probe
    if ($LASTEXITCODE -ne 0) { throw 'Could not protect low-user test script' }
    $child = Start-Process -FilePath "$PSHOME\powershell.exe" -Credential $credential -WindowStyle Hidden `
        -WorkingDirectory $base -ArgumentList @('-NoProfile','-NonInteractive','-ExecutionPolicy','Bypass','-File',$probe) -RedirectStandardOutput (Join-Path $base 'child.stdout.log') -RedirectStandardError (Join-Path $base 'child.stderr.log') -PassThru -Wait
    Write-Host "=== Child stdout ==="
    Get-Content (Join-Path $base 'child.stdout.log')
    Write-Host "=== Child stderr ==="
    Get-Content (Join-Path $base 'child.stderr.log')
    if ($child.ExitCode -ne 0) { throw "Independent unprivileged user check failed (exit $($child.ExitCode))" }
    Write-Host 'Independent unprivileged user could read the control file but not access private credentials or ledger.'
} finally {
    if ($userCreated) { Remove-LocalUser -Name $name -ErrorAction SilentlyContinue }
    if (Test-Path -LiteralPath $base) { Remove-Item -LiteralPath $base -Recurse -Force }
}
