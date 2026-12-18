[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$CaptureRoot,
    [Parameter(Mandatory, ParameterSetName = 'Prepare')][string]$OutputRoot,
    [Parameter(Mandatory, ParameterSetName = 'Verify')][switch]$VerifyOnly,
    [switch]$BuiltInVerbs
)

$ErrorActionPreference = 'Stop'
$workspace = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../../..')).Path
$capture = (Resolve-Path -LiteralPath $CaptureRoot).Path
if (-not $VerifyOnly) {
    $output = [IO.Path]::GetFullPath($OutputRoot)
    $target = (Resolve-Path -LiteralPath (Join-Path $workspace 'target')).Path
    if (-not $output.StartsWith($target + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase) -or
        (Test-Path -LiteralPath $output)) {
        throw 'Select a fresh fixture directory under the repository target directory'
    }
}

function Read-Json([string]$Path) {
    Get-Content -Raw -LiteralPath $Path | ConvertFrom-Json -AsHashtable
}

function Write-Json([string]$Path, $Value) {
    [IO.File]::WriteAllText($Path, (ConvertTo-Json -InputObject $Value -Depth 20))
}

function Get-Sha256([string]$Path) {
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

$enrollment = Read-Json (Join-Path $capture 'evaluated-references-enrollment.json')
foreach ($pin in @($enrollment, $enrollment.symbols, $enrollment.compiled_image, $enrollment.deployment)) {
    if ($null -eq $pin -or $pin.sha256.Count -ne 32 -or
        (Get-Sha256 $pin.path) -cne [Convert]::ToHexString([byte[]]$pin.sha256).ToLowerInvariant()) {
        throw 'A required SDK or runtime capture pin is missing or stale'
    }
}
$evaluated = Read-Json $enrollment.path
$compiler = Read-Json $enrollment.symbols.path
$deployment = Read-Json $enrollment.deployment.path
$attributes = @($compiler.runs.results | Where-Object ruleId -CEQ 'CCTX0192')
$actions = @($attributes | ForEach-Object { $_.message.text | ConvertFrom-Json -AsHashtable })
$expectedCount = if ($BuiltInVerbs) { 7 } else { 1 }
$readActions = @($actions | Where-Object { $_.operation -ceq 'OrdersController::Read(System.Int32)' })
if ($actions.Count -ne $expectedCount -or $readActions.Count -ne 1) {
    throw 'Compiler receipt does not describe the requested fixture'
}
$action = $readActions[0]
$reference = @($evaluated.Items.ReferencePath | Where-Object FullPath -CEQ $action.assembly)
$nativePackage = $null
$nativeVersion = $null
if ($reference.Count -eq 1) {
    if ($action.type -ceq 'Microsoft.AspNetCore.Mvc.HttpGetAttribute' -and
        $reference[0].FrameworkReferenceName -ceq 'Microsoft.AspNetCore.App') {
        $nativePackage = $reference[0].FrameworkReferenceName
        $nativeVersion = $reference[0].FrameworkReferenceVersion
    } elseif ($action.type -ceq 'CleanCtx.Fixture.CatalogGetAttribute' -and
        $reference[0].NuGetPackageId -ceq 'CleanCtx.Fixture.CatalogAttribute' -and
        $reference[0].NuGetPackageVersion -ceq '1.0.0' -and -not $reference[0].FrameworkReferenceName) {
        $nativePackage = $reference[0].NuGetPackageId
        $nativeVersion = $reference[0].NuGetPackageVersion
    }
}
if (-not $nativePackage -or [string]::IsNullOrWhiteSpace($nativeVersion) -or
    $action.operation -cne 'OrdersController::Read(System.Int32)' -or
    $deployment.service -cne 'orders' -or $deployment.registrations.Count -ne $expectedCount -or
    @($deployment.registrations | Where-Object operation -CEQ $action.operation).Count -ne 1 -or
    (Get-Sha256 $action.source) -cne $action.source_hash) {
    throw 'The compiler and deployment receipts no longer describe the expected fixture operation'
}
if ($VerifyOnly) {
    Write-Host "Durable release capture pins are current: $capture"
    return
}

$project = Join-Path $output 'client'
$packagePath = Join-Path $project 'node_modules/@angular/common'
[IO.Directory]::CreateDirectory($packagePath) | Out-Null
$core = Join-Path $project 'node_modules/@angular/core'
[IO.Directory]::CreateDirectory($core) | Out-Null
$runtimeCopy = Join-Path $output 'deployment.json'
[IO.File]::Copy($enrollment.deployment.path, $runtimeCopy)
$enrollment.deployment.path = $runtimeCopy
$source = "import { HttpClient } from '@angular/common/http';`nexport class OrdersClient {`n  constructor(private readonly http: HttpClient) {}`n  read() { return this.http.get('/orders/42'); }`n}`n"
$invocation = "this.http.get('/orders/42')"
$client = Join-Path $project 'orders-client.ts'
[IO.File]::WriteAllText($client, $source)
[IO.File]::WriteAllText((Join-Path $packagePath 'http.d.ts'), 'export declare class HttpClient { get(path: string): unknown; }')
Write-Json (Join-Path $packagePath 'package.json') @{
    name = '@angular/common'; version = '20.1.2'; exports = @{ './http' = @{ types = './http.d.ts' } }
}
[IO.File]::WriteAllText((Join-Path $core 'index.d.ts'), 'export declare function Injectable(metadata?: unknown): any;')
Write-Json (Join-Path $core 'package.json') @{ name = '@angular/core'; version = '20.1.2'; types = 'index.d.ts' }
Write-Json (Join-Path $project 'tsconfig.json') @{
    compilerOptions = @{ module = 'esnext'; moduleResolution = 'bundler'; moduleDetection = 'legacy'; noLib = $true; types = @() }
}

$domain = @{
    schema = 1; operator_abi = 1; namespace = 'http-domain'; revision = 1
    http_domain = 'fixed_segments'; descriptors = @(); rules = @()
}
function New-KnowledgePackage(
    [string]$Namespace, [string]$Subject, $Output, [string]$NativePackage,
    [string]$Export, [string]$Version, [string]$Claim
) {
    $slot = "${Namespace}:http"
    @{
        schema = 1; operator_abi = 1; namespace = $Namespace; revision = 1
        descriptors = @(@{ name = $slot; revision = 1; subject = $Subject; output = $Output; cardinality = 'unique_per_slot' })
        rules = @(@{
            id = 'orders-read'; native_package = $NativePackage; export = $Export
            descriptor = $slot; descriptor_revision = 1; claim = $Claim
            recognition = ,@(
                @{ atom = @{ kind = 'package_export' }; negated = $false }
                @{ atom = @{ kind = 'exact_version'; value = $Version }; negated = $false }
            )
        })
    }
}
$consumer = New-KnowledgePackage 'fixture-angular' 'invocation' @{
    http_consumer_to_endpoint = @{ domain_revision = 1; destination = 'declaration' }
} '@angular/common' 'HttpClient.get' '20.1.2' '{"method":"GET","path_argument":0}'
$endpoint = New-KnowledgePackage 'fixture-aspnet' 'declaration' @{
    http_endpoint = @{ domain_revision = 1 }
} $nativePackage $action.type $nativeVersion 'GET'
if ($BuiltInVerbs) {
    $endpoint.rules = @(foreach ($verb in @('Get', 'Post', 'Put', 'Delete', 'Patch', 'Head', 'Options')) {
        $identity = "Microsoft.AspNetCore.Mvc.Http${verb}Attribute"
        $matches = @($actions | Where-Object { $_.type -ceq $identity })
        if ($matches.Count -ne 1 -or $matches[0].assembly -cne $action.assembly -or
            $matches[0].source -cne $action.source -or $matches[0].source_hash -cne $action.source_hash) {
            throw "Missing exact fixture compiler evidence for $identity"
        }
        @{
            id = "orders-$($verb.ToLowerInvariant())"; native_package = $nativePackage
            export = $identity; descriptor = 'fixture-aspnet:http'; descriptor_revision = 1
            claim = $verb.ToUpperInvariant(); recognition = $endpoint.rules[0].recognition
        }
    })
}
$packages = @($domain, $consumer, $endpoint)
$approved = @($packages | ForEach-Object {
    $file = Join-Path $output "$($_.namespace).json"
    Write-Json $file $_
    @{
        revision = @{ namespace = $_.namespace; revision = $_.revision }
        sha256 = @([Convert]::FromHexString((Get-Sha256 $file)))
    }
})
$start = $source.IndexOf($invocation, [StringComparison]::Ordinal)
$profile = Join-Path $output 'semantic-shadow.json'
Write-Json $profile @{
    schema = 1; workspace = $workspace; database = (Join-Path $output 'catalog.sqlite')
    expected_epoch = 1; expected_packages = @($approved.revision); approved = $approved; revoked = @()
    max_packages = 3; max_package_bytes = 16384; max_candidates_per_key = 8; max_expression_nodes = 8
    evaluated_references = $enrollment
    http_bindings = @(@{
        consumer = @{ source = $client; source_hash = (Get-Sha256 $client); start = $start; end = $start + $invocation.Length }
        destination = @{
            source = $action.source; source_hash = $action.source_hash
            start = $action.action_start; end = $action.action_end; name = 'Read'; kind = 'method_declaration'
        }
        project = $evaluated.Properties.MSBuildProjectFullPath
        domain_revision = 1; service = $deployment.service
    })
}
"Fixture profile: $profile"
