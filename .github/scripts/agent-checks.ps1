# Checks on the team agent that need a second Windows account (add-team-agent task 2.2), run by
# build.yml on the Windows runner, which is an administrator: it makes a local user, opens the
# agent's pipe as that user, and expects access to be denied.
# Usage: agent-checks.ps1 <path to potframe-team.exe>
$ErrorActionPreference = 'Stop'
$team = (Resolve-Path $args[0]).Path
$env:POTFRAME_HOME = Join-Path $env:RUNNER_TEMP 'pf-agent-checks'
$env:POTFRAME_TEST_ALLOW_ELEVATED = '1'

& $team create ci alice
if ($LASTEXITCODE) { throw 'create failed' }
$user = 'pfcheck'
$agent = $null
try {
$agent = Start-Process $team -ArgumentList 'run' -PassThru -NoNewWindow `
  -RedirectStandardOutput (Join-Path $env:RUNNER_TEMP 'agent.out') `
  -RedirectStandardError (Join-Path $env:RUNNER_TEMP 'agent.err')
$ready = $false
foreach ($i in 1..100) {
  & $team ping *> $null
  if ($LASTEXITCODE -eq 0) { $ready = $true; break }
  Start-Sleep -Milliseconds 200
}
if (-not $ready) { throw 'the agent never answered' }

$address = (Get-Content (Join-Path $env:POTFRAME_HOME 'agent.json') -Raw | ConvertFrom-Json).address
$name = $address -replace '^\\\\\.\\pipe\\', ''
# 14 characters at most: net asks a yes/no question about longer passwords and gives up.
$password = 'Pf-' + [guid]::NewGuid().ToString('N').Substring(0, 9) + '!1'
net user $user $password /add | Out-Null
if ($LASTEXITCODE) { throw "could not make the test user $user" }
  # Log on as the test user inside this process and open the pipe while impersonating it; a second
  # process through Start-Process -Credential leaves no trace on the runner when it fails.
  Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;
public static class PfLogon {
  [DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
  static extern bool LogonUserW(string user, string domain, string password, int type, int provider, out SafeAccessTokenHandle token);
  public static SafeAccessTokenHandle Logon(string user, string password, int type) {
    SafeAccessTokenHandle token;
    if (!LogonUserW(user, ".", password, type, 0, out token)) throw new System.ComponentModel.Win32Exception();
    return token;
  }
}
"@
  try { $token = [PfLogon]::Logon($user, $password, 2) } # interactive
  catch { Write-Host "interactive logon refused ($($_.Exception.Message)), using a network logon"; $token = [PfLogon]::Logon($user, $password, 3) }
  $answer = [System.Security.Principal.WindowsIdentity]::RunImpersonated($token, [Func[string]] {
    $who = [System.Security.Principal.WindowsIdentity]::GetCurrent().Name
    if ($who -notlike "*\$user") { return "not impersonating: $who" }
    try {
      $c = New-Object System.IO.Pipes.NamedPipeClientStream('.', $name, [System.IO.Pipes.PipeDirection]::In)
      $c.Connect(3000); $c.Dispose(); 'connected'
    } catch [System.UnauthorizedAccessException] { 'denied' } catch { 'other: ' + $_.Exception.Message }
  })
  $token.Dispose()
  Write-Host "another user opening the agent's pipe: $answer"
  if ($answer -ne 'denied') { throw "another user's attempt to open the agent's pipe was not denied: $answer" }
} catch {
  foreach ($f in 'agent.out', 'agent.err') {
    $p = Join-Path $env:RUNNER_TEMP $f
    if (Test-Path $p) { Write-Host "--- $f"; Get-Content $p | Write-Host }
  }
  throw
} finally {
  net user $user /delete 2>$null | Out-Null
  if ($agent) { Stop-Process -Id $agent.Id -Force -ErrorAction SilentlyContinue }
}
