[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
$baseline = '7f8b6c73dffbc86ffa9d90ce26418ab46be0b2e8'
$repository = (Resolve-Path (Join-Path $PSScriptRoot '../../..')).Path
$output = Join-Path $repository ('target/issue-192-closure-' + [guid]::NewGuid())
$overlay = Join-Path $output 'source'
New-Item -ItemType Directory -Force $overlay | Out-Null
$archive = Join-Path $output 'baseline.tar'
git -C $repository archive --format=tar "--output=$archive" $baseline
if ($LASTEXITCODE -ne 0) { throw "git archive failed for $baseline" }
tar -xf $archive -C $overlay
if ($LASTEXITCODE -ne 0) { throw 'Baseline extraction failed' }

$native = Join-Path $overlay 'src/issue_192_closure'
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'closure') -Destination $native -Recurse
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'continuation/counts.rs') -Destination (Join-Path $native 'counts.rs')

$libraryEntry = @"

#[cfg(test)]
#[path = "issue_192_closure/mod.rs"]
mod issue_192_closure;

#[cfg(test)]
#[path = "issue_192_closure/counts.rs"]
mod issue_192_counts;
"@
Add-Content -LiteralPath (Join-Path $overlay 'src/lib.rs') -Encoding utf8NoBOM -Value $libraryEntry

function Expose-Oracle([string]$relative, [string]$anchor, [string]$replacement) {
    $file = Join-Path $overlay $relative
    $source = Get-Content -Raw -LiteralPath $file
    if ([regex]::Matches($source, [regex]::Escape($anchor)).Count -ne 1) {
        throw "Unstable oracle anchor $relative"
    }
    Set-Content -LiteralPath $file -Value $source.Replace($anchor, $replacement) -Encoding utf8NoBOM -NoNewline
}
Expose-Oracle 'src/mcp/tool_handlers/query.rs' 'mod angular_host_exposure;' 'pub(crate) mod angular_host_exposure;'
Expose-Oracle 'src/mcp/tool_handlers/query.rs' 'mod angular_member_queries;' 'pub(crate) mod angular_member_queries;'
Expose-Oracle 'src/mcp/tool_handlers/query/angular_host_exposure.rs' 'fn signal_alias(' 'pub(crate) fn signal_alias('
Expose-Oracle 'src/mcp/tool_handlers/query/angular_member_queries.rs' 'pub(super) fn append_signals(' 'pub(crate) fn append_signals('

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
    Write-Host "Issue #192 closure pinned to $baseline. Receipt $output"
    cargo test --locked --all-features --lib issue_192_native_closure -- --nocapture 2>&1 |
        Tee-Object -FilePath (Join-Path $output 'run.log')
    $result = $LASTEXITCODE
    Set-Content -LiteralPath (Join-Path $output 'exit-code.txt') -Value $result -Encoding utf8NoBOM
    if ($result -ne 0) { throw "Closure probe failed with status $result" }
} finally {
    Pop-Location
}
