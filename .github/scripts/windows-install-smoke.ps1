#Requires -Version 7
param(
    [Parameter(Mandatory)][string]$InstallerDir,
    [Parameter(Mandatory)][string]$OutDir,
    [int]$RunSeconds = 20
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$ProcessName = 'scvc-balanca'
$RunKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$UninstallRoot = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall'
$DataDir = Join-Path $env:LOCALAPPDATA 'SCVC\Balanca'
$Marker = Join-Path $DataDir 'ci-keep-me.txt'

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$script:Results = [System.Collections.Generic.List[object]]::new()

function Add-Result {
    param([string]$Cases, [string]$Check, [ValidateSet('PASS', 'FAIL', 'SKIP', 'INFO')][string]$Status, [string]$Detail = '')
    $script:Results.Add([pscustomobject]@{ Cases = $Cases; Check = $Check; Status = $Status; Detail = $Detail })
    $line = "[$Status] ($Cases) $Check"
    if ($Detail) { $line += " - $Detail" }
    Write-Host $line
    if ($Status -eq 'FAIL') { Write-Host "::error::($Cases) $Check $Detail" }
}

function Assert-Case {
    param([string]$Cases, [string]$Check, [bool]$Condition, [string]$Detail = '')
    Add-Result $Cases $Check ($(if ($Condition) { 'PASS' } else { 'FAIL' })) $Detail
}

function Find-AppRunEntries {
    $props = Get-ItemProperty -Path $RunKey -ErrorAction SilentlyContinue
    if (-not $props) { return @() }
    $props.PSObject.Properties |
        Where-Object { $_.Name -notlike 'PS*' -and "$($_.Value)" -match 'scvc-balanca\.exe' }
}

function Find-UninstallEntry {
    Get-ChildItem $UninstallRoot -ErrorAction SilentlyContinue | ForEach-Object {
        $p = Get-ItemProperty $_.PSPath
        if ($p.PSObject.Properties['DisplayName'] -and $p.DisplayName -like 'SCVC Balan*') { $p }
    }
}

function Invoke-Timed {
    param([string]$File, [string[]]$Arguments, [int]$TimeoutSeconds = 120)
    $splat = @{ FilePath = $File; PassThru = $true; WindowStyle = 'Hidden' }
    if ($Arguments -and $Arguments.Count -gt 0) { $splat.ArgumentList = $Arguments }
    $p = Start-Process @splat
    if (-not $p.WaitForExit($TimeoutSeconds * 1000)) {
        Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
        return [pscustomobject]@{ Exit = $null; TimedOut = $true }
    }
    [pscustomobject]@{ Exit = $p.ExitCode; TimedOut = $false }
}

function Invoke-Cli {
    param([string]$Exe, [string]$Flag, [string]$LocalAppData)
    $saved = $env:LOCALAPPDATA
    try {
        $env:LOCALAPPDATA = $LocalAppData
        Invoke-Timed -File $Exe -Arguments @($Flag) -TimeoutSeconds 30
    }
    finally { $env:LOCALAPPDATA = $saved }
}

function Get-AppProcesses { @(Get-Process -Name $ProcessName -ErrorAction SilentlyContinue) }

function Write-Summary {
    $icon = @{ PASS = 'PASS'; FAIL = '**FAIL**'; SKIP = 'skip'; INFO = 'info' }
    $md = [System.Text.StringBuilder]::new()
    [void]$md.AppendLine('## Windows install smoke (unsigned NSIS installer, per user)')
    [void]$md.AppendLine('')
    [void]$md.AppendLine('Covers the CI parts of QA plan 11.1: INS-01, INS-03, INS-04 (no outbound connection before setup), INS-05, INS-07, INS-08, INS-09 (app running; queue part not covered), INS-11 (when Defender answers), SES-01, SES-08, and the uninstaller hook CLI (`--pending-count`, `--forget-credentials`).')
    [void]$md.AppendLine('')
    [void]$md.AppendLine('| Plan case | Check | Result | Detail |')
    [void]$md.AppendLine('|---|---|---|---|')
    foreach ($r in $script:Results) {
        $detail = ($r.Detail -replace '\|', '/' -replace "`r?`n", ' ')
        [void]$md.AppendLine("| $($r.Cases) | $($r.Check) | $($icon[$r.Status]) | $detail |")
    }
    [void]$md.AppendLine('')
    [void]$md.AppendLine('### Not covered by this job')
    [void]$md.AppendLine('')
    [void]$md.AppendLine('- INS-02 (WebView2 absent): the runner image has WebView2.')
    [void]$md.AppendLine('- INS-06 / UPD-*: needs a previous version and a test updater key.')
    [void]$md.AppendLine('- INS-09 queued items, `--pending-count` greater than zero, `--forget-credentials` effect, the "delete data" uninstall choice: need a configured app (credentials) and a queue.')
    [void]$md.AppendLine('- Stub API (`POST /tickets`, `GET /scales/{id}`) and the SQL Server stand-in: the app only talks to them after a setup with credentials in the Windows Credential Manager; there is no CI hook to seed it (the entry naming belongs to keyring-core), and the Windows runner has no TCP SQL Server. Needs a test hook from D3 (Desktop) or a UI-driven harness (QA `tests/qa`).')
    [void]$md.AppendLine('- INS-10, INS-12: UNTESTED per the plan.')
    $md.ToString() | Out-File -FilePath (Join-Path $OutDir 'summary.md') -Encoding utf8
    if ($env:GITHUB_STEP_SUMMARY) { $md.ToString() | Out-File -FilePath $env:GITHUB_STEP_SUMMARY -Append -Encoding utf8 }
}

try {
    Get-AppProcesses | Stop-Process -Force -ErrorAction SilentlyContinue
    Assert-Case 'INS-01' 'clean runner: no previous install' (-not (Find-UninstallEntry)) 'no HKCU uninstall entry before install'

    $installer = Get-ChildItem -Path $InstallerDir -Filter '*-setup.exe' | Select-Object -First 1
    if (-not $installer) { throw "no *-setup.exe in $InstallerDir" }
    $sums = Get-Content (Join-Path $InstallerDir 'SHA256SUMS')
    $published = ($sums | Where-Object { $_ -match [regex]::Escape($installer.Name) } | Select-Object -First 1) -split '\s+' | Select-Object -First 1
    $actual = (Get-FileHash -Algorithm SHA256 -Path $installer.FullName).Hash.ToLowerInvariant()
    Assert-Case 'INS-03' 'installer hash equals the published SHA256SUMS' ($actual -eq "$published".ToLowerInvariant()) $actual

    $tampered = Join-Path $OutDir 'tampered-setup.exe'
    Copy-Item $installer.FullName $tampered
    $bytes = [System.IO.File]::ReadAllBytes($tampered)
    $bytes[$bytes.Length - 1] = $bytes[$bytes.Length - 1] -bxor 0xFF
    [System.IO.File]::WriteAllBytes($tampered, $bytes)
    $tamperedHash = (Get-FileHash -Algorithm SHA256 -Path $tampered).Hash.ToLowerInvariant()
    Assert-Case 'INS-03' 'one changed byte no longer matches the published hash' ($tamperedHash -ne "$published".ToLowerInvariant())
    Remove-Item $tampered -Force
    Add-Result 'INS-03' 'the installer itself carries no signature check (accepted unsigned state)' 'INFO' ((Get-AuthenticodeSignature $installer.FullName).Status.ToString())

    $text = [System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes($installer.FullName))
    Assert-Case 'INS-01' 'installer manifest does not ask for elevation (no UAC prompt)' (($text -notmatch 'requireAdministrator') -and ($text -notmatch 'highestAvailable'))

    $expectedVersion = if ($installer.Name -match '_(\d+\.\d+\.\d+[^_]*)_') { $Matches[1] } else { $null }
    Assert-Case 'INS-01' 'installer file name carries a version' ($null -ne $expectedVersion) $installer.Name

    $beforeProgramFiles = @(Get-ChildItem $env:ProgramFiles, ${env:ProgramFiles(x86)}, $env:ProgramData -Directory -ErrorAction SilentlyContinue |
            Where-Object { $_.Name -like '*SCVC*' -or $_.Name -like '*Balan*' })

    $install = Invoke-Timed -File $installer.FullName -Arguments @('/S') -TimeoutSeconds 300
    Assert-Case 'INS-01' 'silent per-user install (/S) finishes with exit code 0' ((-not $install.TimedOut) -and ($install.Exit -eq 0)) "exit=$($install.Exit) timedOut=$($install.TimedOut)"

    $entry = @(Find-UninstallEntry)
    Assert-Case 'INS-01,INS-08' 'uninstaller registered under HKCU (exactly one entry)' ($entry.Count -eq 1) "entries=$($entry.Count)"
    if ($entry.Count -ne 1) { throw 'install did not register: stopping' }
    $entry = $entry[0]
    $registeredVersion = if ($entry.PSObject.Properties['DisplayVersion']) { "$($entry.DisplayVersion)" } else { '' }
    $uninstallString = if ($entry.PSObject.Properties['UninstallString']) { "$($entry.UninstallString)".Trim('"') } else { '' }
    $uninstallExe = if ($uninstallString -match '^"?([^"]+?\.exe)') { $Matches[1] } else { $uninstallString }
    $installDir = Split-Path -Parent $uninstallExe
    $appExe = Join-Path $installDir "$ProcessName.exe"
    Add-Result 'INS-01' 'install location' 'INFO' $installDir
    Assert-Case 'INS-01,INS-05' 'installed under the user profile (%LOCALAPPDATA%)' ($installDir.StartsWith($env:LOCALAPPDATA, [System.StringComparison]::OrdinalIgnoreCase)) $installDir
    Assert-Case 'INS-01' 'app executable and uninstaller exist' ((Test-Path $appExe) -and (Test-Path $uninstallExe))
    if ($expectedVersion) {
        $fileVersion = (Get-Item $appExe).VersionInfo.ProductVersion
        Assert-Case 'INS-01' 'registered DisplayVersion equals the installer version' ($registeredVersion -eq $expectedVersion) "registry=$registeredVersion installer=$expectedVersion"
        Assert-Case 'INS-01' 'executable ProductVersion equals the installer version' ("$fileVersion" -eq $expectedVersion) "exe=$fileVersion installer=$expectedVersion"
    }
    $startMenu = @(Get-ChildItem (Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs') -Recurse -Filter '*.lnk' -ErrorAction SilentlyContinue |
            Where-Object { $_.Name -like '*Balan*' })
    Assert-Case 'INS-01' 'Start menu entry for the user' ($startMenu.Count -ge 1) (($startMenu | ForEach-Object Name) -join ', ')

    $afterProgramFiles = @(Get-ChildItem $env:ProgramFiles, ${env:ProgramFiles(x86)}, $env:ProgramData -Directory -ErrorAction SilentlyContinue |
            Where-Object { $_.Name -like '*SCVC*' -or $_.Name -like '*Balan*' })
    Assert-Case 'INS-05' 'no machine-wide files (Program Files, ProgramData)' ($afterProgramFiles.Count -eq $beforeProgramFiles.Count) (($afterProgramFiles | ForEach-Object FullName) -join ', ')
    $hklmRun = Get-ItemProperty 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Run' -ErrorAction SilentlyContinue
    $hklmHits = @(if ($hklmRun) { @($hklmRun.PSObject.Properties | Where-Object { $_.Name -notlike 'PS*' -and "$($_.Value)" -match 'scvc-balanca' }) } else { @() })
    Assert-Case 'INS-05' 'no HKLM Run entry' ($hklmHits.Count -eq 0)
    $hklmUninstall = @(Get-ChildItem 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall', 'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall' -ErrorAction SilentlyContinue |
            Where-Object { (Get-ItemProperty $_.PSPath).PSObject.Properties['DisplayName'] -and (Get-ItemProperty $_.PSPath).DisplayName -like 'SCVC Balan*' })
    Assert-Case 'INS-05' 'no HKLM uninstall entry' ($hklmUninstall.Count -eq 0)
    Assert-Case 'INS-01' 'the installer did not start the app (silent install)' (@(Get-AppProcesses).Count -eq 0)

    try {
        $scanStart = Get-Date
        Start-MpScan -ScanType CustomScan -ScanPath $installDir -ErrorAction Stop
        $hits = @(Get-MpThreatDetection -ErrorAction Stop | Where-Object { $_.InitialDetectionTime -ge $scanStart })
        Assert-Case 'INS-11' 'Defender custom scan of the installed folder: no detection' ($hits.Count -eq 0) (($hits | ForEach-Object { "$($_.ThreatID)" }) -join ', ')
    }
    catch {
        Add-Result 'INS-11' 'Defender custom scan of the installed folder' 'SKIP' "Defender did not answer on this runner: $($_.Exception.Message)"
    }

    $cliRoot = Join-Path $env:RUNNER_TEMP 'cli-localappdata'
    New-Item -ItemType Directory -Force -Path $cliRoot | Out-Null
    $r = Invoke-Cli -Exe $appExe -Flag '--pending-count' -LocalAppData $cliRoot
    Assert-Case 'INS-08' '--pending-count with no database exits 0' ((-not $r.TimedOut) -and ($r.Exit -eq 0)) "exit=$($r.Exit)"
    $badDb = Join-Path $cliRoot 'SCVC\Balanca'
    New-Item -ItemType Directory -Force -Path $badDb | Out-Null
    [System.IO.File]::WriteAllText((Join-Path $badDb 'balanca.db'), 'this is not a sqlite database')
    $r = Invoke-Cli -Exe $appExe -Flag '--pending-count' -LocalAppData $cliRoot
    Assert-Case 'INS-08' '--pending-count with an unreadable queue exits -1 (the uninstaller asks)' ((-not $r.TimedOut) -and ($r.Exit -eq -1)) "exit=$($r.Exit)"
    $r = Invoke-Cli -Exe $appExe -Flag '--forget-credentials' -LocalAppData $cliRoot
    Assert-Case 'INS-08' '--forget-credentials exits 0 with nothing saved' ((-not $r.TimedOut) -and ($r.Exit -eq 0)) "exit=$($r.Exit)"
    Assert-Case 'INS-08' 'the CLI paths left no process behind' (@(Get-AppProcesses).Count -eq 0)

    $app = Start-Process -FilePath $appExe -ArgumentList '--hidden' -PassThru -WindowStyle Hidden
    $outbound = [System.Collections.Generic.List[string]]::new()
    $deadline = (Get-Date).AddSeconds($RunSeconds)
    $aliveAll = $true
    while ((Get-Date) -lt $deadline) {
        Start-Sleep -Seconds 2
        $app.Refresh()
        if ($app.HasExited) { $aliveAll = $false; break }
        Get-NetTCPConnection -OwningProcess $app.Id -ErrorAction SilentlyContinue |
            Where-Object { $_.RemoteAddress -notin @('127.0.0.1', '::1', '0.0.0.0', '::') -and $_.State -ne 'Listen' } |
            ForEach-Object { $outbound.Add("$($_.RemoteAddress):$($_.RemotePort) $($_.State)") }
    }
    Assert-Case 'INS-04' "app started with --hidden stays up for $RunSeconds s" $aliveAll $(if ($app.HasExited) { "exit=$($app.ExitCode)" } else { '' })
    Assert-Case 'INS-04' 'first launch without setup opens no outbound connection (nothing sent, no SQL)' ($outbound.Count -eq 0) (($outbound | Select-Object -Unique) -join '; ')
    $app.Refresh()
    if (-not $app.HasExited) {
        Add-Result 'INS-04' 'main window handle / title (info, runner may have no interactive desktop)' 'INFO' "handle=$($app.MainWindowHandle) title='$($app.MainWindowTitle)'"
    }
    $runEntries = @(Find-AppRunEntries)
    Assert-Case 'SES-01' 'HKCU Run entry exists after the first start and points to the installed exe with --hidden' (($runEntries.Count -ge 1) -and ("$($runEntries[0].Value)" -match '--hidden')) (($runEntries | ForEach-Object { "$($_.Name)=$($_.Value)" }) -join '; ')

    $second = Start-Process -FilePath $appExe -PassThru -WindowStyle Hidden
    [void]$second.WaitForExit(10000)
    Start-Sleep -Seconds 3
    $mains = @(Get-AppProcesses)
    Assert-Case 'SES-08' 'a second launch leaves exactly one app process' ($mains.Count -eq 1) "processes=$($mains.Count)"

    New-Item -ItemType Directory -Force -Path $DataDir | Out-Null
    Set-Content -Path $Marker -Value 'kept by the uninstaller by default'
    Add-Result 'INS-07' 'data folder after the app ran' 'INFO' ((Get-ChildItem $DataDir -Recurse -File -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName.Substring($DataDir.Length + 1) }) -join ', ')
    if (Test-Path $DataDir) { Copy-Item -Path $DataDir -Destination (Join-Path $OutDir 'data-before-uninstall') -Recurse -Force }

    $un = Invoke-Timed -File $uninstallExe -Arguments @('/S') -TimeoutSeconds 120
    $gone = $false
    for ($i = 0; $i -lt 60; $i++) {
        if (-not (Test-Path $appExe) -and (@(Get-AppProcesses).Count -eq 0)) { $gone = $true; break }
        Start-Sleep -Seconds 1
    }
    Assert-Case 'INS-08,INS-09' 'silent uninstall with the app running: app closed and files removed' $gone "uninstaller exit=$($un.Exit) exeExists=$(Test-Path $appExe) processes=$(@(Get-AppProcesses).Count)"
    Start-Sleep -Seconds 2
    Assert-Case 'INS-08' 'uninstall entry removed' (-not (Find-UninstallEntry))
    Assert-Case 'INS-08,SES-01' 'HKCU Run entry removed' (@(Find-AppRunEntries).Count -eq 0) (@(Find-AppRunEntries | ForEach-Object { $_.Name }) -join ', ')
    $startMenuAfter = @(Get-ChildItem (Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs') -Recurse -Filter '*.lnk' -ErrorAction SilentlyContinue |
            Where-Object { $_.Name -like '*Balan*' })
    Assert-Case 'INS-08' 'Start menu entry removed' ($startMenuAfter.Count -eq 0)
    Assert-Case 'INS-07,INS-08' 'data folder kept by default (marker file still there)' (Test-Path $Marker)
    Assert-Case 'INS-08' 'install folder removed' (-not (Test-Path $installDir)) $installDir

    $re = Invoke-Timed -File $installer.FullName -Arguments @('/S') -TimeoutSeconds 300
    Assert-Case 'INS-07' 'reinstall after uninstall succeeds' ((-not $re.TimedOut) -and ($re.Exit -eq 0)) "exit=$($re.Exit)"
    Assert-Case 'INS-07' 'reinstall finds the earlier data folder' (Test-Path $Marker)
    Get-AppProcesses | Stop-Process -Force -ErrorAction SilentlyContinue
}
catch {
    Add-Result 'INFRA' 'smoke script aborted' 'FAIL' $_.Exception.Message
}
finally {
    Get-AppProcesses | Stop-Process -Force -ErrorAction SilentlyContinue
    if (Test-Path (Join-Path $DataDir 'logs')) { Copy-Item -Path (Join-Path $DataDir 'logs') -Destination (Join-Path $OutDir 'logs') -Recurse -Force -ErrorAction SilentlyContinue }
    Write-Summary
}

if (@($script:Results | Where-Object Status -eq 'FAIL').Count -gt 0) { exit 1 }
