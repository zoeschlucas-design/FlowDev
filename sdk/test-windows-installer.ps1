param(
    [string]$InstallerPath = "target\sdk\Flow-1.0.0-Setup.exe",
    [string]$InstallDir = "$env:LOCALAPPDATA\Programs\FlowSDK"
)

$ErrorActionPreference = 'Stop'

function Assert-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        throw "ASSERTION FAILED: $Message"
    }
}

function Assert-RegValue {
    param([string]$Path, [string]$Name, [string]$Expected)
    Assert-True (Test-Path $Path) "Registry key missing: $Path"
    $props = Get-ItemProperty -Path $Path
    $actual = $props.$Name
    Assert-True ($actual -eq $Expected) "Registry value mismatch at $Path::$Name (expected '$Expected', got '$actual')"
}

function Get-UserPathEntries {
    $raw = [Environment]::GetEnvironmentVariable('Path', 'User')
    if (-not $raw) { return @() }
    return @($raw -split ';' | ForEach-Object { $_.Trim().TrimEnd('\') } | Where-Object { $_ })
}

function Assert-FlowInstalled {
    param([string]$SdkDir, [string]$ExpectedFlowDefault)

    $binDir = Join-Path $SdkDir 'bin'
    foreach ($file in @(
        'bin\flow.exe',
        'bin\flowvm.exe',
        'bin\flowpkg.exe',
        'bin\flow-action.cmd',
        'icons\flow-app.ico',
        'icons\flow-source.ico',
        'icons\flow-bytecode.ico',
        'uninstall.exe'
    )) {
        Assert-True (Test-Path (Join-Path $SdkDir $file)) "Installed file missing: $file"
    }

    # ProgIDs and DefaultIcons
    Assert-RegValue 'HKCU:\Software\Classes\Flow.SourceFile' '(default)' 'Flow Source File'
    Assert-RegValue 'HKCU:\Software\Classes\Flow.SourceFile' 'FriendlyTypeName' 'Flow Source File'
    Assert-RegValue 'HKCU:\Software\Classes\Flow.SourceFile\DefaultIcon' '(default)' "$SdkDir\icons\flow-source.ico,0"

    Assert-RegValue 'HKCU:\Software\Classes\Flow.BytecodeFile' '(default)' 'Flow Bytecode File'
    Assert-RegValue 'HKCU:\Software\Classes\Flow.BytecodeFile' 'FriendlyTypeName' 'Flow Bytecode File'
    Assert-RegValue 'HKCU:\Software\Classes\Flow.BytecodeFile\DefaultIcon' '(default)' "$SdkDir\icons\flow-bytecode.ico,0"

    # Context menu verbs on ProgIDs
    foreach ($verb in @('open', 'flow.run', 'flow.check', 'flow.compile')) {
        Assert-True (Test-Path "HKCU:\Software\Classes\Flow.SourceFile\shell\$verb\command") "Missing Flow.SourceFile verb: $verb"
    }
    foreach ($verb in @('open', 'flow.run', 'flow.check', 'flow.disassemble')) {
        Assert-True (Test-Path "HKCU:\Software\Classes\Flow.BytecodeFile\shell\$verb\command") "Missing Flow.BytecodeFile verb: $verb"
    }

    # SystemFileAssociations verbs (available even when another default app is chosen)
    foreach ($verb in @('flow.run', 'flow.check', 'flow.compile')) {
        Assert-True (Test-Path "HKCU:\Software\Classes\SystemFileAssociations\.flow\shell\$verb\command") "Missing SystemFileAssociations .flow verb: $verb"
    }
    foreach ($verb in @('flow.run', 'flow.check', 'flow.disassemble')) {
        Assert-True (Test-Path "HKCU:\Software\Classes\SystemFileAssociations\.flowb\shell\$verb\command") "Missing SystemFileAssociations .flowb verb: $verb"
    }

    # OpenWithProgids and Default Apps Capabilities
    Assert-RegValue 'HKCU:\Software\Classes\.flow\OpenWithProgids' 'Flow.SourceFile' ''
    Assert-RegValue 'HKCU:\Software\Classes\.flowb\OpenWithProgids' 'Flow.BytecodeFile' ''
    Assert-RegValue 'HKCU:\Software\Classes\.flow' '(default)' $ExpectedFlowDefault
    Assert-RegValue 'HKCU:\Software\Classes\.flowb' '(default)' 'Flow.BytecodeFile'

    Assert-RegValue 'HKCU:\Software\Flow\Capabilities' 'ApplicationName' 'Flow SDK'
    Assert-RegValue 'HKCU:\Software\Flow\Capabilities\FileAssociations' '.flow' 'Flow.SourceFile'
    Assert-RegValue 'HKCU:\Software\Flow\Capabilities\FileAssociations' '.flowb' 'Flow.BytecodeFile'
    Assert-RegValue 'HKCU:\Software\RegisteredApplications' 'Flow' 'Software\Flow\Capabilities'

    # Uninstall entry
    Assert-RegValue 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Flow' 'DisplayVersion' '1.0.0'

    # PATH contains <InstallDir>\bin exactly once
    $normalizedBin = $binDir.TrimEnd('\')
    $matches = @(Get-UserPathEntries | Where-Object { $_ -ieq $normalizedBin })
    Assert-True ($matches.Count -eq 1) "Expected PATH to contain '$normalizedBin' exactly once, found $($matches.Count)"
}

$installerFull = (Resolve-Path $InstallerPath).Path
Write-Host "Testing Windows installer: $installerFull"

# 1. Pre-seed an existing third-party .flow default and a mock UserChoice key to verify we never clobber user defaults.
$thirdPartyProgId = 'ThirdParty.FlowEditor'
$userChoiceKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.flow\UserChoice'
$preExistingFlowDefault = $null
if (Test-Path 'HKCU:\Software\Classes\.flow') {
    $preExistingFlowDefault = (Get-ItemProperty -Path 'HKCU:\Software\Classes\.flow' -ErrorAction SilentlyContinue).'(default)'
}
$hadUserChoice = Test-Path $userChoiceKey

try {
    New-Item -Path 'HKCU:\Software\Classes\.flow' -Force | Out-Null
    Set-ItemProperty -Path 'HKCU:\Software\Classes\.flow' -Name '(default)' -Value $thirdPartyProgId
    if (-not $hadUserChoice) {
        New-Item -Path $userChoiceKey -Force | Out-Null
        Set-ItemProperty -Path $userChoiceKey -Name 'ProgId' -Value $thirdPartyProgId
    }

    # 2. Silent clean install
    $installProc = Start-Process -FilePath $installerFull -ArgumentList '/S' -Wait -PassThru
    Assert-True ($installProc.ExitCode -eq 0) "Clean install failed with exit code $($installProc.ExitCode)"

    # Verify associations, icons, verbs, PATH, and that existing defaults were NOT clobbered
    Assert-FlowInstalled -SdkDir $InstallDir -ExpectedFlowDefault $thirdPartyProgId
    if (-not $hadUserChoice) {
        Assert-RegValue $userChoiceKey 'ProgId' $thirdPartyProgId
    }

    # 3. Verify installed SDK runs with ZERO Rust/Cargo in PATH
    $binDir = Join-Path $InstallDir 'bin'
    $savedPath = $env:PATH
    $tempWork = Join-Path ([System.IO.Path]::GetTempPath()) ("flow-win-test-" + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $tempWork -Force | Out-Null
    try {
        $env:PATH = "$binDir;$env:SystemRoot\System32;$env:SystemRoot"
        Assert-True ($null -eq (Get-Command rustc -ErrorAction SilentlyContinue)) 'rustc should not be in stripped PATH'
        Assert-True ($null -eq (Get-Command cargo -ErrorAction SilentlyContinue)) 'cargo should not be in stripped PATH'

        $ver = & flow.exe --version
        Assert-True ($LASTEXITCODE -eq 0 -and $ver -match '1.0.0') "flow.exe --version failed: $ver"
        $pkgVer = & flowpkg.exe --version
        Assert-True ($LASTEXITCODE -eq 0 -and $pkgVer -match '1.0.0') "flowpkg.exe --version failed: $pkgVer"

        $sample = Join-Path $tempWork 'hello with spaces.flow'
        Set-Content -Path $sample -Value 'Say "Hello from Windows SDK"' -Encoding UTF8

        & flow.exe check $sample
        Assert-True ($LASTEXITCODE -eq 0) 'flow.exe check failed'

        $runOut = & flow.exe run $sample
        Assert-True ($LASTEXITCODE -eq 0 -and ($runOut -join '') -eq 'Hello from Windows SDK') "flow.exe run unexpected output: $runOut"

        $bytecode = Join-Path $tempWork 'hello with spaces.flowb'
        & flow.exe build $sample -o $bytecode
        Assert-True ($LASTEXITCODE -eq 0 -and (Test-Path $bytecode)) 'flow.exe build failed'

        & flowvm.exe check $bytecode
        Assert-True ($LASTEXITCODE -eq 0) 'flowvm.exe check failed'

        $vmOut = & flowvm.exe $bytecode
        Assert-True ($LASTEXITCODE -eq 0 -and ($vmOut -join '') -eq 'Hello from Windows SDK') "flowvm.exe unexpected output: $vmOut"

        # Exercise flow-action.cmd launcher helper with spaces in filename (non-interactive)
        $env:FLOW_NO_PAUSE = '1'
        $actOut = & (Join-Path $binDir 'flow-action.cmd') run $sample
        Assert-True ($LASTEXITCODE -eq 0 -and (($actOut -join "`n") -match 'Hello from Windows SDK')) 'flow-action.cmd run failed'
        Remove-Item Env:FLOW_NO_PAUSE -ErrorAction SilentlyContinue
    } finally {
        $env:PATH = $savedPath
        Remove-Item -Path $tempWork -Recurse -Force -ErrorAction SilentlyContinue
    }

    # 4. In-place silent upgrade: PATH must still have zero duplicates and associations intact
    $upgradeProc = Start-Process -FilePath $installerFull -ArgumentList '/S' -Wait -PassThru
    Assert-True ($upgradeProc.ExitCode -eq 0) "Upgrade install failed with exit code $($upgradeProc.ExitCode)"
    Assert-FlowInstalled -SdkDir $InstallDir -ExpectedFlowDefault $thirdPartyProgId

    # 5. Silent uninstall: Flow keys, PATH, and files removed; third-party .flow default & UserChoice intact
    $uninstaller = Join-Path $InstallDir 'uninstall.exe'
    $uninstallProc = Start-Process -FilePath $uninstaller -ArgumentList '/S' -Wait -PassThru
    Assert-True ($uninstallProc.ExitCode -eq 0) "Uninstall failed with exit code $($uninstallProc.ExitCode)"

    # Wait briefly for NSIS self-deleting uninstaller cleanup
    for ($i = 0; $i -lt 20; $i++) {
        if (-not (Test-Path $InstallDir)) { break }
        Start-Sleep -Milliseconds 250
    }

    Assert-True (-not (Test-Path $InstallDir)) "Install directory still exists after uninstall: $InstallDir"
    Assert-True (-not (Test-Path 'HKCU:\Software\Classes\Flow.SourceFile')) 'Flow.SourceFile key not removed'
    Assert-True (-not (Test-Path 'HKCU:\Software\Classes\Flow.BytecodeFile')) 'Flow.BytecodeFile key not removed'
    Assert-True (-not (Test-Path 'HKCU:\Software\Flow')) 'HKCU\Software\Flow key not removed'
    Assert-True (-not (Test-Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Flow')) 'Uninstall key not removed'
    Assert-True ($null -eq (Get-ItemProperty -Path 'HKCU:\Software\RegisteredApplications' -Name 'Flow' -ErrorAction SilentlyContinue)) 'RegisteredApplications\Flow not removed'

    # Third-party default and UserChoice must remain untouched
    Assert-RegValue 'HKCU:\Software\Classes\.flow' '(default)' $thirdPartyProgId
    if (-not $hadUserChoice) {
        Assert-RegValue $userChoiceKey 'ProgId' $thirdPartyProgId
    }

    $normalizedBin = (Join-Path $InstallDir 'bin').TrimEnd('\')
    $remaining = @(Get-UserPathEntries | Where-Object { $_ -ieq $normalizedBin })
    Assert-True ($remaining.Count -eq 0) "PATH still contains '$normalizedBin' after uninstall"

    Write-Host "ALL WINDOWS INSTALLER TESTS PASSED (clean install, no-Rust execution, upgrade, uninstall, default-app preservation)"
} finally {
    # Clean up only the mock keys we seeded for this test
    if ($null -eq $preExistingFlowDefault) {
        Remove-ItemProperty -Path 'HKCU:\Software\Classes\.flow' -Name '(default)' -ErrorAction SilentlyContinue
        if ((Test-Path 'HKCU:\Software\Classes\.flow') -and
            ((Get-ChildItem 'HKCU:\Software\Classes\.flow').Count -eq 0) -and
            ((Get-Item 'HKCU:\Software\Classes\.flow').Property.Count -eq 0)) {
            Remove-Item -Path 'HKCU:\Software\Classes\.flow' -ErrorAction SilentlyContinue
        }
    } else {
        Set-ItemProperty -Path 'HKCU:\Software\Classes\.flow' -Name '(default)' -Value $preExistingFlowDefault -ErrorAction SilentlyContinue
    }
    if (-not $hadUserChoice -and (Test-Path $userChoiceKey)) {
        Remove-Item -Path $userChoiceKey -Recurse -Force -ErrorAction SilentlyContinue
    }
}
