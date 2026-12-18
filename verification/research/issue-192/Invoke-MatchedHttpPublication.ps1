[CmdletBinding(DefaultParameterSetName = 'PhaseCD')]
param(
    [Parameter(Mandatory)][string]$Fixture,
    [Parameter(Mandatory, ParameterSetName = 'PhaseCD')][string]$PhaseCBuild,
    [Parameter(Mandatory)][string]$PhaseDBuild,
    [Parameter(Mandatory, ParameterSetName = 'PhaseDE')][string]$PhaseEBuild,
    [Parameter(Mandatory)][string]$OwnerProfile
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$fixtureRoot = (Resolve-Path -LiteralPath $Fixture).Path
$profile = (Resolve-Path -LiteralPath $OwnerProfile).Path
$phaseD = Get-Content -Raw -LiteralPath $PhaseDBuild | ConvertFrom-Json
$phaseDIdentity = @{ Name = 'phase-d'; Binary = $phaseD.Path; Hash = $phaseD.Hash }
if ($PSCmdlet.ParameterSetName -eq 'PhaseDE') {
    $phaseE = Get-Content -Raw -LiteralPath $PhaseEBuild | ConvertFrom-Json
    $baseline = $phaseDIdentity
    $candidate = @{ Name = 'phase-e'; Binary = $phaseE.Path; Hash = $phaseE.Hash }
} else {
    $phaseC = Get-Content -Raw -LiteralPath $PhaseCBuild | ConvertFrom-Json
    $baseline = @{ Name = 'phase-c'; Binary = $phaseC.path; Hash = $phaseC.sha256 }
    $candidate = $phaseDIdentity
}
foreach ($build in @($baseline, $candidate)) {
    if (-not $build.Binary -or -not $build.Hash -or
        (Get-FileHash -LiteralPath $build.Binary).Hash -ne $build.Hash) {
        throw "Build identity check failed for $($build.Name)"
    }
}

$run = [Guid]::NewGuid().ToString('N')
$driver = Join-Path $PSScriptRoot 'verify_http_lifecycle.py'
$comparator = Join-Path $PSScriptRoot 'compare_http_publication.py'
foreach ($build in @($baseline, $candidate)) {
    python $driver --binary $build.Binary --binary-sha256 $build.Hash --fixture $fixtureRoot `
        --owner-profile $profile --measure-publication $build.Name --publication-run-id $run
    if ($LASTEXITCODE -ne 0) { throw "$($build.Name) publication measurement failed" }
}
$summary = python $comparator (Join-Path $fixtureRoot "$($baseline.Name)-$run") `
    (Join-Path $fixtureRoot "$($candidate.Name)-$run") `
    --baseline-sha256 $baseline.Hash --candidate-sha256 $candidate.Hash --candidate-phase $candidate.Name
if ($LASTEXITCODE -ne 0) { throw 'Matched publication comparison failed' }
$receipt = Join-Path $fixtureRoot "matched-publication-$run.json"
$summary | Set-Content -LiteralPath $receipt -Encoding utf8NoBOM
Write-Host "Matched publication receipt: $receipt"
