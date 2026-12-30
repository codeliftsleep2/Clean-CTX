[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$OutputRoot,
    [switch]$CompilerOnly,
    [switch]$CatalogAttribute,
    [switch]$BuiltInVerbs
)

$ErrorActionPreference = 'Stop'
if ($BuiltInVerbs -and $CatalogAttribute) { throw 'Select one fixture' }
$utf8 = [Text.UTF8Encoding]::new($false, $true)
$output = [IO.Path]::GetFullPath($OutputRoot)
if (Test-Path -LiteralPath $output) { throw 'Use a fresh evidence output directory' }
[void][IO.Directory]::CreateDirectory($output)
$artifacts = Join-Path $output 'artifacts'
$project = Join-Path $PSScriptRoot 'ReferenceEvidence.csproj'
$fixture = Join-Path $PSScriptRoot 'fixture/EndpointEvidenceFixture.csproj'
$demands = Join-Path $PSScriptRoot 'fixture/clean-ctx-attribute-demands.txt'
$expectedSource = Join-Path $PSScriptRoot 'fixture/Program.cs'
$expectedAttribute = 'Microsoft.AspNetCore.Mvc.HttpGetAttribute'
$restoreProperties = @()
if ($BuiltInVerbs) {
    $fixture = Join-Path $PSScriptRoot 'verb-fixture/EndpointVerbFixture.csproj'
    $demands = Join-Path $PSScriptRoot 'verb-fixture/clean-ctx-attribute-demands.txt'
    $expectedSource = Join-Path $PSScriptRoot 'verb-fixture/Program.cs'
}
if ($CatalogAttribute) {
    $fixture = Join-Path $PSScriptRoot 'catalog-fixture/EndpointCatalogFixture.csproj'
    $demands = Join-Path $PSScriptRoot 'catalog-fixture/clean-ctx-attribute-demands.txt'
    $expectedSource = Join-Path $PSScriptRoot 'catalog-fixture/Program.cs'
    $expectedAttribute = 'CleanCtx.Fixture.CatalogGetAttribute'
    $feed = Join-Path $output 'feed'
    $cache = Join-Path $output 'packages'
    $package = Join-Path $PSScriptRoot 'catalog-attribute/CatalogAttribute.csproj'
    & dotnet pack $package --nologo --artifacts-path $artifacts --output $feed
    if ($LASTEXITCODE -ne 0) { throw "Catalog attribute package build failed with exit $LASTEXITCODE" }
    $restoreProperties = @("-property:RestoreSources=$feed", "-property:RestorePackagesPath=$cache")
}
$sarif = Join-Path $output 'compiler.sarif'
$fixtureHash = (Get-FileHash -LiteralPath $fixture).Hash.ToLowerInvariant()

& dotnet build $project --nologo --artifacts-path $artifacts
if ($LASTEXITCODE -ne 0) { throw "Reference observer build failed with exit $LASTEXITCODE" }
$analyzer = Join-Path $artifacts 'bin/ReferenceEvidence/debug/ReferenceEvidence.dll'
if (-not (Test-Path -LiteralPath $analyzer -PathType Leaf)) { throw 'Expected analyzer artifact was not built' }

$arguments = @(
    'msbuild', $fixture, '-restore', '-target:Build', '-nologo', '-verbosity:quiet',
    '-getProperty:MSBuildProjectFullPath,MSBuildAllProjects,NETCoreSdkVersion,TargetFramework,TargetPath,Configuration,RuntimeIdentifier',
    '-getItem:Compile,ReferencePath',
    "-property:ArtifactsPath=$artifacts",
    "-property:CleanCtxReferenceEvidenceAnalyzer=$analyzer",
    "-property:CleanCtxReferenceEvidenceDemands=$demands",
    "-property:CleanCtxReferenceEvidenceLog=$sarif"
) + $restoreProperties
$evaluatedText = (& dotnet @arguments) -join "`n"
$buildExit = $LASTEXITCODE
$evaluation = Join-Path $output 'evaluated.json'
[IO.File]::WriteAllText($evaluation, $evaluatedText, $utf8)
if ($buildExit -ne 0) { throw "Fixture build failed with exit $buildExit" }
$evaluated = $evaluatedText | ConvertFrom-Json
if ([string]::IsNullOrWhiteSpace($evaluated.Properties.NETCoreSdkVersion)) {
    throw 'The evaluated fixture did not report its SDK version'
}
if ($fixtureHash -cne (Get-FileHash -LiteralPath $fixture).Hash.ToLowerInvariant()) {
    throw 'The fixture project changed during capture'
}
$buildInputs = @($fixture)
$buildInputs += @($evaluated.Properties.MSBuildAllProjects -split ';' | Where-Object { $_ })
$buildWitnesses = @($buildInputs | Sort-Object -Unique | ForEach-Object {
    if (-not [IO.Path]::IsPathFullyQualified($_)) { throw 'Build input path is not absolute' }
    @{ file_path = $_; source_hash = (Get-FileHash -LiteralPath $_).Hash.ToLowerInvariant() }
})
$assembly = $evaluated.Properties.TargetPath
$packReferences = @($evaluated.Items.ReferencePath | Where-Object {
    $_.FrameworkReferenceName -ceq 'Microsoft.AspNetCore.App' -and
    [IO.Path]::GetFileName($_.FullPath) -ceq 'Microsoft.AspNetCore.Mvc.Core.dll'
})
if ($packReferences.Count -ne 1 -or -not $packReferences[0].FrameworkReferenceVersion) {
    throw 'Expected one evaluated ASP.NET MVC reference-pack receipt'
}

$log = [IO.File]::ReadAllText($sarif, $utf8) | ConvertFrom-Json
$expectedOperations = @{
    Read = @($expectedAttribute, 'GET')
}
if ($BuiltInVerbs) {
    $expectedOperations.Create = @('Microsoft.AspNetCore.Mvc.HttpPostAttribute', 'POST')
    $expectedOperations.Replace = @('Microsoft.AspNetCore.Mvc.HttpPutAttribute', 'PUT')
    $expectedOperations.Remove = @('Microsoft.AspNetCore.Mvc.HttpDeleteAttribute', 'DELETE')
    $expectedOperations.Update = @('Microsoft.AspNetCore.Mvc.HttpPatchAttribute', 'PATCH')
    $expectedOperations.Head = @('Microsoft.AspNetCore.Mvc.HttpHeadAttribute', 'HEAD')
    $expectedOperations.Options = @('Microsoft.AspNetCore.Mvc.HttpOptionsAttribute', 'OPTIONS')
}
$rows = @($log.runs.results | Where-Object ruleId -CEQ 'CCTX0192')
if ($log.version -cne '2.1.0' -or $rows.Count -ne $expectedOperations.Count) {
    throw 'Compiler attribute receipt count differs from the fixture operations'
}
$symbols = @($rows | ForEach-Object { $_.message.text | ConvertFrom-Json })
$compilationRows = @($log.runs.results | Where-Object ruleId -CEQ 'CCTX0193')
if ($compilationRows.Count -ne 1) { throw 'Expected one compiler input receipt' }
$compilation = $compilationRows[0].message.text | ConvertFrom-Json
if (@($compilation.sources).Count -eq 0 -or @($compilation.references).Count -eq 0) {
    throw 'Compiler input receipt has incomplete scope'
}
$evaluatedSources = @($evaluated.Items.Compile | ForEach-Object { [IO.Path]::GetFullPath($_.FullPath) })
$compilerSources = @($compilation.sources | ForEach-Object { [IO.Path]::GetFullPath($_.path) })
if ($evaluatedSources.Count -ne 1 -or $compilerSources.Count -ne 1 -or
    $compilerSources[0] -ne $evaluatedSources[0] -or
    $compilerSources[0] -ne $expectedSource) {
    throw 'The bounded fixture must prove the same complete source membership at evaluation and compilation'
}
foreach ($inputFile in @($compilation.sources) + @($compilation.references)) {
    if ($inputFile.hash -cne (Get-FileHash -LiteralPath $inputFile.path).Hash.ToLowerInvariant()) {
        throw 'A compiler input changed after capture'
    }
}
$expectedReference = if ($CatalogAttribute) {
    @($evaluated.Items.ReferencePath | Where-Object {
        $_.NuGetPackageId -ceq 'CleanCtx.Fixture.CatalogAttribute' -and
        $_.NuGetPackageVersion -ceq '1.0.0'
    })
} else { $packReferences }
if (@($expectedReference).Count -ne 1) { throw 'Expected one fixture reference' }
$referenceFile = @($expectedReference)[0].FullPath
$referenceHash = (Get-FileHash -LiteralPath $referenceFile).Hash.ToLowerInvariant()
foreach ($name in $expectedOperations.Keys) {
    $operation = "OrdersController::${name}(System.Int32)"
    $matched = @($symbols | Where-Object operation -CEQ $operation)
    if ($matched.Count -ne 1 -or $matched[0].type -cne $expectedOperations[$name][0] -or
        $matched[0].application_assembly -cne $compilation.assembly -or
        $matched[0].assembly -cne $referenceFile -or $matched[0].assembly_hash -cne $referenceHash) {
        throw "Compiler receipt did not join to the expected evaluated reference for $operation"
    }
}

if (-not $CatalogAttribute -and -not $BuiltInVerbs) {
    $baseRows = @($log.runs.results | Where-Object ruleId -CEQ 'CCTX0194')
    if ($baseRows.Count -ne 2) { throw 'Expected compiler class and generic interface base receipts' }
    $baseSymbols = @($baseRows | ForEach-Object { $_.message.text | ConvertFrom-Json })
    $sourceText = [IO.File]::ReadAllText($expectedSource, $utf8)
    $sourceBytes = $utf8.GetBytes($sourceText)
    $sourceHash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($sourceBytes)).ToLowerInvariant()
    $expectedBases = @(
        @{ Type = 'Microsoft.AspNetCore.Mvc.ControllerBase'; Written = 'ControllerBase'; Kind = 'Class'; Arity = 0; Pack = 'Microsoft.AspNetCore.App' }
        @{ Type = 'System.IEquatable`1'; Written = 'IEquatable<int>'; Kind = 'Interface'; Arity = 1; Pack = 'Microsoft.NETCore.App' }
    )
    foreach ($expected in $expectedBases) {
        $matchesBase = @($baseSymbols | Where-Object type -CEQ $expected.Type)
        if ($matchesBase.Count -ne 1) { throw "Expected one compiler receipt for $($expected.Type)" }
        $base = $matchesBase[0]
        $reference = @($evaluated.Items.ReferencePath | Where-Object {
            $_.FullPath -eq $base.assembly -and $_.FrameworkReferenceName -ceq $expected.Pack -and
            $_.FrameworkReferenceVersion
        })
        if ($base.source -ne $expectedSource -or $base.start -lt 0 -or
            $base.end -le $base.start -or $base.end -gt $sourceBytes.Length -or
            $utf8.GetString($sourceBytes, $base.start, ($base.end - $base.start)) -cne $expected.Written -or
            $base.arity -ne $expected.Arity -or $base.kind -cne $expected.Kind -or
            $reference.Count -ne 1 -or $base.source_hash -cne $sourceHash -or
            $base.assembly_hash -cne (Get-FileHash -LiteralPath $reference[0].FullPath).Hash.ToLowerInvariant()) {
            throw "Compiler base receipt differs from the source or evaluated reference for $($expected.Type)"
        }
    }
}

function Get-Pin([string]$Path) {
    $hex = (Get-FileHash -LiteralPath $Path).Hash
    @{ path = $Path; sha256 = @([Convert]::FromHexString($hex)) }
}
$pin = Get-Pin $evaluation
$pin.symbols = Get-Pin $sarif
$pin.build_inputs = $buildWitnesses
$pin.compiled_image = Get-Pin $assembly
$enrollment = Join-Path $output 'evaluated-references-enrollment.json'
if ($CompilerOnly) {
    [IO.File]::WriteAllText($enrollment, ($pin | ConvertTo-Json -Depth 6), $utf8)
    return
}

$assemblyHash = [Convert]::ToHexString([byte[]]$pin.compiled_image.sha256).ToLowerInvariant()
$deployment = Join-Path $output 'deployment.json'
& (Join-Path $PSScriptRoot 'Invoke-DeploymentCapture.ps1') -FixtureAssembly $assembly -ImageSha256 $assemblyHash -ManifestPath $deployment
$manifest = [IO.File]::ReadAllText($deployment, $utf8) | ConvertFrom-Json
$registrations = @($manifest.registrations)
if ($manifest.service -cne 'orders' -or $manifest.observed_endpoints -ne $expectedOperations.Count -or
    $registrations.Count -ne $expectedOperations.Count -or
    $manifest.service_image.assembly_identity -cne $compilation.assembly -or
    $manifest.service_image.assembly_hash -cne $assemblyHash) {
    throw 'Deployment image or endpoint count differs from the compiler capture'
}
foreach ($name in $expectedOperations.Keys) {
    $operation = "OrdersController::${name}(System.Int32)"
    $matched = @($registrations | Where-Object operation -CEQ $operation)
    if ($matched.Count -ne 1) { throw "Expected one deployment registration for $operation" }
    $registration = $matched[0]
    $methods = @($registration.http_methods)
    if ($manifest.service_image.module_mvid -cne $registration.module_mvid -or
        $registration.assembly_identity -cne $compilation.assembly -or
        $registration.assembly_hash -cne $assemblyHash -or
        $methods.Count -ne 1 -or $methods[0] -cne $expectedOperations[$name][1] -or
        $registration.route_template -cnotin @('orders/{id}', '/orders/{id}')) {
        throw "Deployment registration differs from the compiler operation for $operation"
    }
}

$pin.deployment = Get-Pin $deployment
[IO.File]::WriteAllText($enrollment, ($pin | ConvertTo-Json -Depth 6), $utf8)
