[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$VerifyReceipt,
    [string]$CaptureRoot
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$workspace = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../../..')).Path
$focused = (Resolve-Path -LiteralPath $VerifyReceipt).Path
$binary = Get-Content -Raw -LiteralPath (Join-Path $focused 'binary.json') | ConvertFrom-Json
if ((Get-FileHash -LiteralPath $binary.Path -Algorithm SHA256).Hash -ine $binary.Hash) {
    throw 'The executable differs from the verified Phase D build'
}
$owner = (Resolve-Path -LiteralPath (Join-Path $workspace '.clean-ctx/pcg-documents/profile.json')).Path
$run = Join-Path $workspace ('target/issue-192-clr-catalog-' + [Guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($run)
$capture = if ($CaptureRoot) { (Resolve-Path -LiteralPath $CaptureRoot).Path } else { Join-Path $run 'capture' }
$fixture = Join-Path $run 'fixture'
$receiptPath = Join-Path $run 'receipt.json'
$receipt = [ordered]@{
    Status = 'pending'
    FocusedReceipt = $focused
    Binary = $binary
    CaptureDirectory = $capture
    Fixture = $fixture
    CaptureReused = [bool]$CaptureRoot
    LifecycleLog = Join-Path $run 'lifecycle.log'
}
Write-Host "CLR catalog verification receipt: $receiptPath"
try {
    if (-not $CaptureRoot) {
        $receipt['CaptureLog'] = Join-Path $run 'capture.log'
        $collector = Join-Path $PSScriptRoot 'csharp-reference-evidence/Invoke-Capture.ps1'
        & $collector -OutputRoot $capture -CatalogAttribute 2>&1 |
            Tee-Object -FilePath $receipt.CaptureLog | Out-Host
    }
    & (Join-Path $PSScriptRoot 'Prepare-PhaseCHttpFixture.ps1') -CaptureRoot $capture -OutputRoot $fixture
    $arguments = @(
        '--binary', $binary.Path, '--binary-sha256', $binary.Hash, '--fixture', $fixture,
        '--owner-profile', $owner, '--clr-catalog-attribute'
    )
    python (Join-Path $PSScriptRoot 'verify_http_lifecycle.py') @arguments 2>&1 |
        Tee-Object -FilePath $receipt.LifecycleLog | Out-Host
    $receipt['ExitCode'] = $LASTEXITCODE
    $lifecycle = Get-ChildItem -LiteralPath $fixture -Directory -Filter 'clr-producer-release-*' |
        Select-Object -First 1
    if ($lifecycle) { $receipt['LifecycleReceipt'] = Join-Path $lifecycle.FullName 'receipt.json' }
    if ($receipt.ExitCode -ne 0) { throw "CLR catalog lifecycle failed. See $($receipt.LifecycleLog)" }
    $checks = Get-Content -Raw -LiteralPath $receipt.LifecycleReceipt | ConvertFrom-Json -AsHashtable
    $requiredChecks = @(
        'publication', 'cold_restore', 'stale_runtime_refusal',
        'owner_retirement', 'unrelated_checkpoint_preservation',
        'catalog_attribute_absent_before_activation', 'catalog_attribute_published_after_activation',
        'enrolled_mvc_action_projection', 'mvc_stale_plan_restore_refused',
        'mvc_catalog_edge_and_cold_restore', 'producer_knowledge_retirement',
        'producer_knowledge_restore'
    )
    if ($checks.Count -ne $requiredChecks.Count -or
        @($requiredChecks | Where-Object { $checks[$_] -cne 'pass' }).Count) {
        throw 'The CLR catalog lifecycle receipt is incomplete'
    }
    $receipt.Status = 'pass'
} catch {
    $receipt.Status = 'fail'
    $receipt['Failure'] = $_.Exception.Message
    throw
} finally {
    $receipt | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $receiptPath -Encoding utf8NoBOM
}
