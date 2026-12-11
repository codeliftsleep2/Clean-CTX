[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
$baseline = '7f8b6c73dffbc86ffa9d90ce26418ab46be0b2e8'
$repository = (Resolve-Path (Join-Path $PSScriptRoot '../../..')).Path
$output = Join-Path $repository ('target/issue-192-native-' + [guid]::NewGuid())
$overlay = Join-Path $output 'source'
New-Item -ItemType Directory -Force $overlay | Out-Null
$archive = Join-Path $output 'baseline.tar'
git -C $repository archive --format=tar "--output=$archive" $baseline
if ($LASTEXITCODE -ne 0) { throw "git archive failed for $baseline" }
tar -xf $archive -C $overlay
if ($LASTEXITCODE -ne 0) { throw 'Baseline extraction failed' }

$probe = Join-Path $overlay 'src/issue_192_native'
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'native') -Destination $probe -Recurse
$entry = @"

#[cfg(test)]
#[path = "issue_192_native/mod.rs"]
mod issue_192_native;
"@
Add-Content -LiteralPath (Join-Path $overlay 'src/lib.rs') -Encoding utf8NoBOM -Value $entry

Push-Location $overlay
try {
    Write-Host "Issue #192 pinned baseline $baseline. Receipt $output"
    cargo test --locked --all-features --lib issue_192_native_cross_language -- --nocapture 2>&1 |
        Tee-Object -FilePath (Join-Path $output 'run.log')
    $result = $LASTEXITCODE
    Set-Content -LiteralPath (Join-Path $output 'exit-code.txt') -Value $result -Encoding utf8NoBOM
    if ($result -ne 0) { throw "Native probe failed with status $result" }
} finally {
    Pop-Location
}
