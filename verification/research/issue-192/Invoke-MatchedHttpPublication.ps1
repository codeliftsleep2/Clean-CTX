[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Fixture,
    [Parameter(Mandatory)][string]$PhaseCBuild,
    [Parameter(Mandatory)][string]$PhaseDBuild,
    [Parameter(Mandatory)][string]$OwnerProfile
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$fixtureRoot = (Resolve-Path -LiteralPath $Fixture).Path
$profile = (Resolve-Path -LiteralPath $OwnerProfile).Path
$phaseC = Get-Content -Raw -LiteralPath $PhaseCBuild | ConvertFrom-Json
$phaseD = Get-Content -Raw -LiteralPath $PhaseDBuild | ConvertFrom-Json
foreach ($build in @(
    @{ Name = 'phase-c'; Binary = $phaseC.path; Hash = $phaseC.sha256 },
    @{ Name = 'phase-d'; Binary = $phaseD.Path; Hash = $phaseD.Hash }
)) {
    if (-not $build.Binary -or -not $build.Hash -or
        (Get-FileHash -LiteralPath $build.Binary).Hash -ne $build.Hash) {
        throw "Build identity check failed for $($build.Name)"
    }
}

$run = [Guid]::NewGuid().ToString('N')
$driver = Join-Path $PSScriptRoot 'verify_http_lifecycle.py'
$comparator = Join-Path $PSScriptRoot 'compare_http_publication.py'
python $driver --binary $phaseC.path --binary-sha256 $phaseC.sha256 --fixture $fixtureRoot `
    --owner-profile $profile --measure-publication phase-c --publication-run-id $run
if ($LASTEXITCODE -ne 0) { throw 'Phase C publication measurement failed' }
python $driver --binary $phaseD.Path --binary-sha256 $phaseD.Hash --fixture $fixtureRoot `
    --owner-profile $profile --measure-publication phase-d --publication-run-id $run
if ($LASTEXITCODE -ne 0) { throw 'Phase D publication measurement failed' }

$summary = python $comparator (Join-Path $fixtureRoot "phase-c-$run") (Join-Path $fixtureRoot "phase-d-$run") `
    --phase-c-sha256 $phaseC.sha256 --phase-d-sha256 $phaseD.Hash
if ($LASTEXITCODE -ne 0) { throw 'Matched publication comparison failed' }
$receipt = Join-Path $fixtureRoot "matched-publication-$run.json"
$summary | Set-Content -LiteralPath $receipt -Encoding utf8NoBOM
Write-Host "Matched publication receipt: $receipt"
