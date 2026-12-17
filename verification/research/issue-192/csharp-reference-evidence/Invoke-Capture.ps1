[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$OutputRoot,
    [switch]$CompilerOnly,
    [switch]$CatalogAttribute
)

$ErrorActionPreference = 'Stop'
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
$rows = @($log.runs.results | Where-Object ruleId -CEQ 'CCTX0192')
if ($log.version -cne '2.1.0' -or $rows.Count -ne 1) { throw 'Expected one exact compiler attribute receipt' }
$symbol = $rows[0].message.text | ConvertFrom-Json
$compilationRows = @($log.runs.results | Where-Object ruleId -CEQ 'CCTX0193')
if ($compilationRows.Count -ne 1) { throw 'Expected one compiler input receipt' }
$compilation = $compilationRows[0].message.text | ConvertFrom-Json
if ($compilation.assembly -cne $symbol.application_assembly -or
    @($compilation.sources).Count -eq 0 -or @($compilation.references).Count -eq 0) {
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
if (@($expectedReference).Count -ne 1 -or
    $symbol.type -cne $expectedAttribute -or
    $symbol.operation -cne 'OrdersController::Read(System.Int32)' -or
    $symbol.assembly -cne @($expectedReference)[0].FullPath -or
    $symbol.assembly_hash -cne (Get-FileHash -LiteralPath $symbol.assembly).Hash.ToLowerInvariant()) {
    throw 'Compiler receipt did not join to the expected evaluated reference'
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
$methods = @($registrations[0].http_methods)
if ($manifest.service -cne 'orders' -or $manifest.observed_endpoints -ne 1 -or $registrations.Count -ne 1 -or
    $manifest.service_image.assembly_identity -cne $compilation.assembly -or
    $manifest.service_image.assembly_hash -cne $assemblyHash -or
    $manifest.service_image.module_mvid -cne $registrations[0].module_mvid -or
    $registrations[0].operation -cne $symbol.operation -or
    $registrations[0].assembly_identity -cne $symbol.application_assembly -or
    $registrations[0].assembly_hash -cne $assemblyHash -or
    $methods.Count -ne 1 -or $methods[0] -cne 'GET' -or
    $registrations[0].route_template -cnotin @('orders/{id}', '/orders/{id}')) {
    throw 'Deployment action did not independently match the compiler operation'
}

$pin.deployment = Get-Pin $deployment
[IO.File]::WriteAllText($enrollment, ($pin | ConvertTo-Json -Depth 6), $utf8)
