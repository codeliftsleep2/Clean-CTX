# Operator-run only. Capture one nonempty Cargo test filter for later review.
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidateNotNullOrEmpty()]
    [ValidatePattern('^[a-zA-Z0-9_:]+$')]
    [string]$Filter
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../..')).Path
$runName = '{0}-{1}' -f (Get-Date -Format 'yyyyMMdd-HHmmss'), ([guid]::NewGuid().ToString('N'))
$run = Join-Path $repo "target/focused-rust-tests/$runName"
New-Item -ItemType Directory -Path $run -Force | Out-Null

$log = Join-Path $run 'cargo.log'
$receiptPath = Join-Path $run 'receipt.json'
$cargoArguments = @('test', '--all-features', '--lib', $Filter, '--', '--nocapture')
$receipt = [ordered]@{
    workspace = $repo
    command = 'cargo'
    arguments = $cargoArguments
    started_at = (Get-Date).ToString('o')
    ended_at = $null
    state = 'running'
    cargo_exit_code = $null
    test_summaries = @()
    error = $null
    log = 'cargo.log'
}

function Write-Receipt {
    $temporary = "$receiptPath.tmp"
    [IO.File]::WriteAllText($temporary, ($receipt | ConvertTo-Json -Depth 4), [Text.UTF8Encoding]::new($false))
    [IO.File]::Move($temporary, $receiptPath, $true)
}

Write-Receipt
Write-Host "Test log and receipt: $run"
$exitCode = 1
Push-Location -LiteralPath $repo
try {
    & cargo @cargoArguments 2>&1 | Tee-Object -FilePath $log
    $receipt.cargo_exit_code = $LASTEXITCODE
    $receipt.test_summaries = @(Select-String -LiteralPath $log -Pattern '^test result:' | ForEach-Object Line)
    if ($receipt.cargo_exit_code -ne 0) {
        $receipt.state = 'failed'
        $exitCode = $receipt.cargo_exit_code
    } elseif ($receipt.test_summaries -match '^test result: ok\. [1-9][0-9]* passed;') {
        $receipt.state = 'passed'
        $exitCode = 0
    } else {
        $receipt.state = 'no_passing_test_summary'
    }
} catch {
    $receipt.state = 'capture_error'
    $receipt.error = $_.Exception.Message
} finally {
    Pop-Location
    $receipt.ended_at = (Get-Date).ToString('o')
    Write-Receipt
}
Write-Host "Result: $($receipt.state). Receipt: $receiptPath"
exit $exitCode
