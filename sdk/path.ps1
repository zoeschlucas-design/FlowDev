param([switch]$Remove)
$ErrorActionPreference = 'Stop'
$bin = Join-Path $PSScriptRoot 'bin'
$current = [Environment]::GetEnvironmentVariable('Path', 'User')
$entries = @($current -split ';' | Where-Object { $_ -and $_ -ne $bin })
if (!$Remove) { $entries = @($bin) + $entries }
[Environment]::SetEnvironmentVariable('Path', ($entries -join ';'), 'User')
