[CmdletBinding()]
param(
    [string]$VerifyReceipt,
    [switch]$ReuseVerifiedBuild,
    [switch]$Offline,
    [switch]$MultiplePrefixes,
    [string]$ClrCatalogCapture,
    [switch]$RecordProductionInventory,
    [string]$ReplayFixture
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false

function Confirm-LifecycleEvidence {
    param([string]$LifecycleReceipt, [switch]$MultiplePrefixes)

    $lifecycle = Get-Content -Raw -LiteralPath $LifecycleReceipt | ConvertFrom-Json
    foreach ($check in @('publication', 'cold_restore', 'stale_runtime_refusal',
        'changed_source_membership_refusal', 'empty_partition_subscription',
        'missing_peer_capture_refusal', 'restored_evidence_recovery',
        'producer_knowledge_retirement', 'producer_knowledge_restore',
        'owner_retirement', 'unrelated_checkpoint_preservation')) {
        if ($lifecycle.$check -cne 'pass') { throw "Incomplete JVM lifecycle check: $check" }
    }
    if ($MultiplePrefixes) {
        $publishedPath = Join-Path (Split-Path -Parent $LifecycleReceipt) 'published.json'
        $published = Get-Content -Raw -LiteralPath $publishedPath | ConvertFrom-Json
        $observations = @($published.snapshot.http_observations | ForEach-Object { $_.observation })
        $expectedRules = @('read', 'read-equivalent')
        if ($observations.Count -ne $expectedRules.Count) {
            throw 'Expected one published JVM observation per consumer rule'
        }
        $registrationIdentity = $null
        foreach ($rule in $expectedRules) {
            $claims = @($observations | Where-Object { $_.consumer_claim.slot -ceq "fixture-angular:${rule}" })
            if ($claims.Count -ne 1 -or @($claims[0].consumer_claim.origins).Count -ne 1 -or
                $claims[0].consumer_claim.origins[0].namespace -cne 'fixture-angular' -or
                $claims[0].consumer_claim.origins[0].rule -cne $rule) {
                throw "Expected distinct consumer provenance for $rule"
            }
            $registration = $claims[0].deployment.jvm_registration
            if ($null -eq $registration -or $registration.binary_owner -cne 'OrdersController' -or
                $registration.method_name -cne 'root' -or $registration.descriptor -cne '()Ljava/lang/String;' -or
                $registration.method -cne 'GET' -or $registration.route_template -cne '/legacy') {
                throw "The published JVM proof for $rule must identify the observed GET /legacy root registration"
            }
            $identity = ConvertTo-Json -InputObject $registration -Depth 8 -Compress
            if ($null -ne $registrationIdentity -and $identity -cne $registrationIdentity) {
                throw 'The equivalent consumer rules must retain identical JVM registration evidence'
            }
            $registrationIdentity = $identity
        }
        return $registration.route_template
    }
}

if ($ReplayFixture) {
    if ($VerifyReceipt -or $ReuseVerifiedBuild -or $Offline -or $MultiplePrefixes -or
        $ClrCatalogCapture -or $RecordProductionInventory) {
        throw '-ReplayFixture uses the settings recorded by the original JVM run'
    }
    $fixture = (Resolve-Path -LiteralPath $ReplayFixture).Path
    $priorPath = Join-Path $fixture 'run-receipt.json'
    $prior = Get-Content -Raw -LiteralPath $priorPath | ConvertFrom-Json
    if ($prior.MultiplePrefixes -ne $true -or $prior.Status -cne 'failed' -or
        $prior.Failure -cne 'The published JVM proof must identify the observed GET /legacy root registration') {
        throw 'Replay requires a multi-prefix run that reached the superseded final assertion'
    }
    $lifecyclePath = Join-Path $fixture 'jvm-lifecycle/receipt.json'
    $snapshotPath = Join-Path $fixture 'jvm-lifecycle/published.json'
    $binaryPath = Join-Path $fixture 'jvm-lifecycle/binary.json'
    $alternative = Confirm-LifecycleEvidence $lifecyclePath -MultiplePrefixes
    $replayPath = Join-Path $fixture ('assertion-replay-' + [Guid]::NewGuid().ToString('N') + '.json')
    [ordered]@{
        Status = 'pass'
        Kind = 'retained-evidence-assertion-replay'
        PublishedAlternative = $alternative
        Executable = Get-Content -Raw -LiteralPath $binaryPath | ConvertFrom-Json
        Evidence = @(Get-FileHash -LiteralPath $priorPath, $lifecyclePath, $snapshotPath, $binaryPath)
    } | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $replayPath -Encoding utf8NoBOM
    Write-Host "JVM assertion replay receipt: $replayPath"
    return
}

if ($ReuseVerifiedBuild -and -not $VerifyReceipt) {
    throw '-ReuseVerifiedBuild requires -VerifyReceipt'
}
if ($RecordProductionInventory -and $VerifyReceipt) {
    throw '-RecordProductionInventory requires a fresh focused build'
}
if ($ClrCatalogCapture) {
    $ClrCatalogCapture = (Resolve-Path -LiteralPath $ClrCatalogCapture).Path
    & (Join-Path $PSScriptRoot 'Prepare-PhaseCHttpFixture.ps1') -CaptureRoot $ClrCatalogCapture -VerifyOnly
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
$prefixArguments = @()
if ($MultiplePrefixes) {
    $original = '@RequestMapping(path = "/api", value = "/api")'
    $sourceText = [IO.File]::ReadAllText($source)
    if (-not $sourceText.Contains($original)) { throw 'Expected the single-prefix Spring fixture' }
    [IO.File]::WriteAllText($source, $sourceText.Replace(
        $original, '@RequestMapping(path = {"/api", "/legacy"}, value = {"/api", "/legacy"})'
    ))
    $prefixArguments = @('--multiple-prefixes')
}
'final class OrdersPeer { OrdersController controller; }' | Set-Content -LiteralPath $peer -Encoding utf8NoBOM
Write-Host "JVM lifecycle fixture: $fixture"
$receiptPath = Join-Path $fixture 'run-receipt.json'
$receipt = [ordered]@{
    Status = 'pending'
    Fixture = $fixture
    LifecycleReceipt = Join-Path $fixture 'jvm-lifecycle/receipt.json'
    MultiplePrefixes = [bool]$MultiplePrefixes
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
) + $offlineArguments + $prefixArguments)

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
if ($ClrCatalogCapture) { $runner.ClrCatalogCapture = $ClrCatalogCapture }
if ($RecordProductionInventory) { $runner.RecordProductionInventory = $true }
& (Join-Path $PSScriptRoot 'Invoke-PhaseDFocusedVerification.ps1') @runner
$receipt.PublishedAlternative = Confirm-LifecycleEvidence $receipt.LifecycleReceipt -MultiplePrefixes:$MultiplePrefixes
$receipt.Status = 'pass'
} catch {
    $receipt.Status = 'failed'
    $receipt['Failure'] = $_.Exception.Message
    throw
} finally {
    $receipt | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $receiptPath -Encoding utf8NoBOM
}
