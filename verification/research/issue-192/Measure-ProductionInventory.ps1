[CmdletBinding()]
param(
    [string]$Baseline = '7f8b6c73dffbc86ffa9d90ce26418ab46be0b2e8'
)

$ErrorActionPreference = 'Stop'
$repository = (Resolve-Path (Join-Path $PSScriptRoot '../../..')).Path

function Get-Category([string]$path) {
    switch -Regex ($path) {
        '^(?:src/(?:angular_meta|spring_meta|dotnet_meta)/|src/(?:mcp|layers|workspace)/.*(?:angular|spring|dotnet|ngrx))' { return 'Framework-specific' }
        '^src/(?:ir|compression|layers|mcp|workspace)/.*(?:typescript|csharp|java|rust)' { return 'Language-specific' }
        '^src/semantic_intelligence(?:/|\.rs$)' { return 'Shared semantic infrastructure' }
        default { return 'Other production Rust' }
    }
}

function Test-ProductionSource([string]$path) {
    return $path -match '^(?:src|proxy/src)/.*\.rs$' -and
        $path -notmatch '(?:^|/)(?:tests|test_support|fixtures|generated|vendor)(?:/|[_.])'
}

$revision = git -C $repository rev-parse --verify $Baseline
if ($LASTEXITCODE -ne 0) { throw "Cannot resolve baseline $Baseline" }
# This counts physical source lines, including documentation and inline cfg(test)
# scaffolding. Tracked test trees, research, generated and vendor paths are excluded.
$base = git -C $repository -c core.quotepath=false grep -c '^' $revision -- src proxy/src
if ($LASTEXITCODE -ne 0) { throw "Cannot enumerate baseline $revision" }
$baselineRows = foreach ($line in $base) {
    if ($line -match '^[^:]+:(.+):([0-9]+)$' -and (Test-ProductionSource $Matches[1])) {
        $path = $Matches[1]
        [pscustomobject]@{ Path = $path; Category = Get-Category $path; Lines = [int]$Matches[2] }
    }
}

$paths = git -C $repository -c core.quotepath=false ls-files --cached --others --exclude-standard -- src proxy/src
if ($LASTEXITCODE -ne 0) { throw 'Cannot enumerate worktree' }
$currentRows = foreach ($path in ($paths | Sort-Object -Unique)) {
    if (Test-ProductionSource $path) {
        $file = Join-Path $repository $path
        if (Test-Path -LiteralPath $file -PathType Leaf) {
            [pscustomobject]@{ Path = $path; Category = Get-Category $path; Lines = [IO.File]::ReadAllLines($file).Length }
        }
    }
}

$snapshots = [ordered]@{ Baseline = @($baselineRows); Worktree = @($currentRows) }
foreach ($entry in $snapshots.GetEnumerator()) {
    $entry.Value | Group-Object Category | Sort-Object Name | ForEach-Object {
        [pscustomobject]@{
            Snapshot = $entry.Key; BaselineCommit = $revision; Category = $_.Name
            Files = $_.Count; Lines = ($_.Group | Measure-Object Lines -Sum).Sum
        }
    }
}

$currentPaths = [Collections.Generic.HashSet[string]]::new([string[]]$currentRows.Path)
foreach ($row in $baselineRows) {
    if (-not $currentPaths.Contains($row.Path)) {
        [pscustomobject]@{ Snapshot = 'Absent from worktree'; BaselineCommit = $revision; Category = $row.Category; Files = 1; Lines = $row.Lines; Path = $row.Path }
    }
}
