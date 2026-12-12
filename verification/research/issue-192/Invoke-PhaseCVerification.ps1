[CmdletBinding()]
param([Parameter(Mandatory)][string]$OutputRoot)

$ErrorActionPreference = 'Stop'
$workspace = (Resolve-Path (Join-Path $PSScriptRoot '../../..')).Path
$output = [IO.Path]::GetFullPath($OutputRoot)
if (Test-Path -LiteralPath $output) { throw 'Select a fresh Phase C evidence directory' }
[IO.Directory]::CreateDirectory($output) | Out-Null

$filters = @(
    'issue_192_dependency_batch_preserves_each_expected_revision',
    'issue_192_compatible_publication_refuses_changed_dependency_and_allows_retry',
    'issue_192_durable_baseline_rolls_back_a_stale_dependency_replacement',
    'older_in_flight_restore_cannot_replace_newer_same_owner_publication',
    'issue_192_restore_rechecks_changed_dependency_before_installing_live_state',
    'issue_192_restore_rechecks_changed_owner_before_installing_live_state',
    'requested_root_refresh_retracts_proven_cross_root_dependents',
    'cross_file_exact_call_is_file_order_independent',
    'issue_192_csharp_partition_observations_are_reused_only_within_one_lookup',
    'issue_192_evaluated_references_distinguish_packs_and_packages',
    'issue_192_evaluated_project_coverage_detects_new_csharp_sources',
    'issue_192_csharp_attribute_receipt_requires_exact_occurrence_and_revision',
    'issue_192_http_reference_receipt_checks_produced_occurrence_and_assembly_revision',
    'issue_192_reconciled_http_facts_follow_canonical_owner_replacement',
    'issue_192_protected_authority_requires_current_governed_whole_source',
    'issue_192_durable_http_empty_partition_retires_only_subscribers_and_rolls_back',
    'issue_192_http_restore_receipt_requires_current_binding_authority_and_partitions',
    'semantic_catalog_http_recipe_slots_change_across_sqlite_activations',
    'semantic_catalog_receipt_reproves_claim_after_compatible_activation_only',
    'semantic_http_batch_comparison_uses_artifact_facts_and_refuses_overstatement'
)

$capture = Join-Path $PSScriptRoot 'csharp-reference-evidence/Invoke-Capture.ps1'
$results = [Collections.Generic.List[object]]::new()
$PSNativeCommandUseErrorActionPreference = $false
Push-Location -LiteralPath $workspace
try {
    & pwsh -NoProfile -File $capture -OutputRoot (Join-Path $output 'sdk') 2>&1 |
        Tee-Object -FilePath (Join-Path $output 'sdk.txt')
    $results.Add([ordered]@{ check = 'sdk-and-runtime-capture'; exit_code = $LASTEXITCODE })
    $testBinaryAvailable = $true
    foreach ($filter in $filters) {
        if (-not $testBinaryAvailable) {
            $results.Add([ordered]@{ check = $filter; skipped = 'test binary unavailable' })
            continue
        }
        $log = Join-Path $output "$filter.txt"
        & cargo test --all-features --lib $filter 2>&1 |
            Tee-Object -FilePath $log
        $status = $LASTEXITCODE
        if ($status -ne 0 -and -not (Select-String -LiteralPath $log -Pattern '^test result:' -Quiet)) {
            $testBinaryAvailable = $false
        }
        if ($status -eq 0 -and -not (Select-String -LiteralPath $log -Pattern '^test result: ok\. 1 passed; 0 failed;' -Quiet)) {
            $status = 1
        }
        $results.Add([ordered]@{ check = $filter; exit_code = $status })
    }
    if ($testBinaryAvailable) {
        & cargo clippy --all-features --lib --tests -- -D warnings 2>&1 |
            Tee-Object -FilePath (Join-Path $output 'clippy.txt')
        $results.Add([ordered]@{ check = 'clippy'; exit_code = $LASTEXITCODE })
    } else {
        $results.Add([ordered]@{ check = 'clippy'; skipped = 'test binary unavailable' })
    }
} finally {
    Pop-Location
    [IO.File]::WriteAllText((Join-Path $output 'results.json'), (ConvertTo-Json -InputObject @($results.ToArray()) -Depth 3))
}
if ($results | Where-Object { $_.exit_code -ne 0 }) { exit 1 }
