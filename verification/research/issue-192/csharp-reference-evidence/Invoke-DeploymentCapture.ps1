[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$FixtureAssembly,
    [Parameter(Mandatory)][ValidatePattern('^[0-9a-fA-F]{64}$')][string]$ImageSha256,
    [Parameter(Mandatory)][string]$ManifestPath
)

$ErrorActionPreference = 'Stop'
$assembly = [IO.Path]::GetFullPath($FixtureAssembly)
if ([IO.Path]::GetFileName($assembly) -cnotin @('EndpointEvidenceFixture.dll', 'EndpointVerbFixture.dll')) {
    throw 'Select the compiled Issue #192 endpoint fixture'
}
$expected = $ImageSha256.ToLowerInvariant()
if ((Get-FileHash -LiteralPath $assembly).Hash.ToLowerInvariant() -cne $expected) {
    throw 'The endpoint fixture image does not match the compiler capture'
}
$manifest = [IO.Path]::GetFullPath($ManifestPath)
if (Test-Path -LiteralPath $manifest) { throw 'Select a fresh runtime manifest path' }
$deploymentText = (& dotnet $assembly) -join "`n"
$captureExit = $LASTEXITCODE
if ($captureExit -ne 0) { throw "Endpoint registration capture failed with exit $captureExit" }
if ((Get-FileHash -LiteralPath $assembly).Hash.ToLowerInvariant() -cne $expected) {
    throw 'The compiled service image changed during registration capture'
}
$manifestData = $deploymentText | ConvertFrom-Json
if ($manifestData.schema -ne 1 -or $manifestData.service_image.assembly_hash -cne $expected -or
    [string]::IsNullOrWhiteSpace($manifestData.runtime.framework_description) -or
    [string]::IsNullOrWhiteSpace($manifestData.runtime.mvc_assembly_identity) -or
    [string]::IsNullOrWhiteSpace($manifestData.runtime.mvc_informational_version)) {
    throw 'The runtime manifest did not prove the pinned image'
}
[IO.File]::WriteAllText($manifest, $deploymentText, [Text.UTF8Encoding]::new($false))
