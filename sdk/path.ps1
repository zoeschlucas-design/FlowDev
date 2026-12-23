param([switch]$Remove)
$ErrorActionPreference = 'Stop'

$bin = (Join-Path $PSScriptRoot 'bin').TrimEnd('\')
$current = [Environment]::GetEnvironmentVariable('Path', 'User')
if ($null -eq $current) { $current = '' }

$entries = @()
$seen = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
foreach ($item in ($current -split ';')) {
    $trimmed = $item.Trim()
    if (-not $trimmed) { continue }
    $normalized = $trimmed.TrimEnd('\')
    if ($normalized -ieq $bin) { continue }
    if ($seen.Add($normalized)) {
        $entries += $trimmed
    }
}

if (-not $Remove) {
    $entries = @($bin) + $entries
}

[Environment]::SetEnvironmentVariable('Path', ($entries -join ';'), 'User')

# Notify Explorer and open shells of the environment change without blocking.
try {
    $sig = @'
[DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
public static extern IntPtr SendMessageTimeout(
    IntPtr hWnd, uint Msg, UIntPtr wParam, string lParam,
    uint fuFlags, uint uTimeout, out UIntPtr lpdwResult);
'@
    $user32 = Add-Type -MemberDefinition $sig -Name 'FlowEnvBroadcast' -Namespace 'FlowSdk' -PassThru -ErrorAction SilentlyContinue
    if ($user32) {
        $result = [UIntPtr]::Zero
        [void]$user32::SendMessageTimeout([IntPtr]0xffff, 0x001A, [UIntPtr]::Zero, 'Environment', 0x0002, 2000, [ref]$result)
    }
} catch {
    # Non-fatal if restricted by policy; NSIS also broadcasts WM_SETTINGCHANGE.
}
