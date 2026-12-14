[CmdletBinding()]
param(
    [string]$VerifyReceipt,
    [switch]$ReuseVerifiedBuild,
    [switch]$Offline
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
if ($ReuseVerifiedBuild -and -not $VerifyReceipt) {
    throw '-ReuseVerifiedBuild requires -VerifyReceipt'
}
if ($VerifyReceipt) { $VerifyReceipt = (Resolve-Path -LiteralPath $VerifyReceipt).Path }
$workspace = (Resolve-Path (Join-Path $PSScriptRoot '../../..')).Path
$evidence = Join-Path $PSScriptRoot 'java-annotation-evidence'
$fixture = Join-Path $workspace ('target/issue-192-jvm-live-' + [Guid]::NewGuid().ToString('N'))
$project = Join-Path $fixture 'server'
$inputs = Join-Path $fixture 'inputs'
$source = Join-Path $project 'OrdersController.java'
$peer = Join-Path $project 'OrdersPeer.java'
$pom = Join-Path $project 'pom.xml'
$demands = Join-Path $project 'demands.txt'
$offlineArguments = if ($Offline) { @('--offline') } else { @() }
foreach ($tool in @('python', 'java', 'javac', 'mvn')) {
    if (-not (Get-Command -Name $tool -CommandType Application -ErrorAction SilentlyContinue)) {
        throw "JVM lifecycle verification requires '$tool' on PATH"
    }
}
$null = Resolve-Path -LiteralPath (Join-Path $workspace '.clean-ctx/pcg-documents/profile.json')
$null = New-Item -Path $project, $inputs -ItemType Directory
foreach ($file in @('OrdersController.java', 'pom.xml', 'demands.txt')) {
    Copy-Item -LiteralPath (Join-Path $evidence "spring-fixture/$file") -Destination $project
}
'final class OrdersPeer { OrdersController controller; }' | Set-Content -LiteralPath $peer -Encoding utf8NoBOM
Write-Host "JVM lifecycle fixture: $fixture"
$receiptPath = Join-Path $fixture 'run-receipt.json'
$receipt = [ordered]@{
    Status = 'pending'
    Fixture = $fixture
    LifecycleReceipt = Join-Path $fixture 'jvm-lifecycle/receipt.json'
    Steps = @()
}
Write-Host "JVM lifecycle run receipt: $receiptPath"

function Invoke-Collector {
    param([string]$Script, [string[]]$Arguments, [string]$Label)
    $log = Join-Path $inputs "$Label.log"
    python (Join-Path $evidence $Script) @Arguments 2>&1 | Tee-Object -FilePath $log | Out-Host
    $exitCode = $LASTEXITCODE
    $receipt.Steps += @{ Name = $Label; ExitCode = $exitCode; Log = $log }
    if ($exitCode -ne 0) { throw "$Label failed. See $log" }
}

try {
$initial = Join-Path $inputs 'initial'
$runtime = Join-Path $inputs 'runtime'
Invoke-Collector -Script 'capture_maven.py' -Label 'initial-compiler' -Arguments (@(
    '--pom', $pom, '--source', $source, '--demands', $demands,
    '--evaluated-main-sources', '--output', $initial
) + $offlineArguments)
Invoke-Collector -Script 'verify_spring_registration.py' -Label 'runtime-registration' -Arguments (@(
    '--capture', $initial, '--output', $runtime, '--fixture', $project
) + $offlineArguments)

$build = Join-Path $runtime 'compile-root-observation.json'
$classpath = Join-Path $initial 'maven-resolved.txt'
$captures = @()
foreach ($file in @($source, $peer)) {
    $name = [IO.Path]::GetFileNameWithoutExtension($file)
    $capture = Join-Path $inputs $name
    Invoke-Collector -Script 'capture_maven.py' -Label "$name-observed-compiler" -Arguments @(
        '--pom', $pom, '--source', $file, '--demands', $demands, '--output', $capture,
        '--compile-root-observation', $build, '--observed-classpath', $classpath
    )
    $captures += @('--capture', (Join-Path $capture 'java-capture-enrollment.json'))
}
Invoke-Collector -Script 'enroll_spring_lifecycle.py' -Label 'service-enrollment' -Arguments (@(
    '--fixture', $fixture, '--workspace', $workspace, '--registration', (Join-Path $runtime 'receipt.json'),
    '--build-observation', $build, '--compile-classpath', $classpath
) + $captures)

$runner = @{
    JvmFixture = $fixture
    JvmInventory = Join-Path $fixture 'jvm-enrollment/service-inventory.json'
}
if ($VerifyReceipt) { $runner.VerifyReceipt = $VerifyReceipt }
if ($ReuseVerifiedBuild) { $runner.ReuseVerifiedBuild = $true }
& (Join-Path $PSScriptRoot 'Invoke-PhaseDFocusedVerification.ps1') @runner
$lifecycle = Get-Content -Raw -LiteralPath $receipt.LifecycleReceipt | ConvertFrom-Json
foreach ($check in @('publication', 'cold_restore', 'stale_runtime_refusal',
    'changed_source_membership_refusal', 'empty_partition_subscription',
    'missing_peer_capture_refusal', 'restored_evidence_recovery',
    'owner_retirement', 'unrelated_checkpoint_preservation')) {
    if ($lifecycle.$check -cne 'pass') { throw "Incomplete JVM lifecycle check: $check" }
}
$receipt.Status = 'pass'
} catch {
    $receipt.Status = 'failed'
    $receipt['Failure'] = $_.Exception.Message
    throw
} finally {
    $receipt | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $receiptPath -Encoding utf8NoBOM
}
