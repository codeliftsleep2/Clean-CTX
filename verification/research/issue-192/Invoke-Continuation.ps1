[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
$baseline = '7f8b6c73dffbc86ffa9d90ce26418ab46be0b2e8'
$repository = (Resolve-Path (Join-Path $PSScriptRoot '../../..')).Path
$output = Join-Path $repository ('target/issue-192-continuation-' + [guid]::NewGuid())
$overlay = Join-Path $output 'source'
New-Item -ItemType Directory -Force $overlay | Out-Null
$archive = Join-Path $output 'baseline.tar'
git -C $repository archive --format=tar "--output=$archive" $baseline
if ($LASTEXITCODE -ne 0) { throw "git archive failed for $baseline" }
tar -xf $archive -C $overlay
if ($LASTEXITCODE -ne 0) { throw 'Baseline extraction failed' }

$native = Join-Path $overlay 'src/issue_192_native'
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'native') -Destination $native -Recurse
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'continuation') -Destination $native -Recurse
$expected = @{
    'mod.rs' = '99659CA9BEB9D5D92586C4B544C7B1DEBD700584343D00860A4D6F3CACBE0FE9'
    'adapters.rs' = '4D25E87705BEF6004CD177D4D550855D792DF6300A60B1121B19F3D59E7C035B'
    'typescript.json' = 'D554D09555EBA5555215725C6353E9B2981415526903EC561389845841AEC56F'
    'csharp.json' = 'B84FC80C1C48F7FF320AE73CE102F835A4A0AADB1BED2FBFB40B55BFFB18706B'
}
foreach ($file in $expected.Keys) {
    if ((Get-FileHash (Join-Path $native $file)).Hash -ne $expected[$file]) {
        throw "Experiment E identity mismatch in $file"
    }
}
$adapterEntry = @"

#[path = "continuation/mod.rs"]
mod continuation;
"@
Add-Content -LiteralPath (Join-Path $native 'adapters.rs') -Encoding utf8NoBOM -Value $adapterEntry
$libraryEntry = @"

#[cfg(test)]
#[path = "issue_192_native/mod.rs"]
mod issue_192_native;

#[cfg(test)]
#[path = "issue_192_native/continuation/counts.rs"]
mod issue_192_counts;
"@
Add-Content -LiteralPath (Join-Path $overlay 'src/lib.rs') -Encoding utf8NoBOM -Value $libraryEntry

function Add-Observation([string]$relative, [string]$anchor, [string]$counter) {
    $file = Join-Path $overlay $relative
    $source = Get-Content -Raw -LiteralPath $file
    if ([regex]::Matches($source, [regex]::Escape($anchor)).Count -ne 1) {
        throw "Unstable observation anchor $relative"
    }
    $prefix = "        #[cfg(test)]" + [Environment]::NewLine +
        "        crate::issue_192_counts::$counter();" + [Environment]::NewLine
    Set-Content -LiteralPath $file -Value $source.Replace($anchor, $prefix + $anchor) -Encoding utf8NoBOM -NoNewline
}
Add-Observation 'src/ir/typescript_resolution/references.rs' '        let captured = self.host.read(file)?;' 'reference'
Add-Observation 'src/ir/typescript_resolution/module_resolution.rs' '        let file = self.resolution_file(file).ok_or("Source outside scope")?;' 'module'

Push-Location $overlay
try {
    Write-Host "Issue #192 continuation pinned to $baseline. Receipt $output"
    cargo test --locked --all-features --lib issue_192_native_continuation -- --nocapture 2>&1 |
        Tee-Object -FilePath (Join-Path $output 'run.log')
    $result = $LASTEXITCODE
    Set-Content -LiteralPath (Join-Path $output 'exit-code.txt') -Value $result -Encoding utf8NoBOM
    if ($result -ne 0) { throw "Continuation failed with status $result" }
} finally {
    Pop-Location
}
