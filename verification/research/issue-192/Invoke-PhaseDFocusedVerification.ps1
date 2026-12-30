[CmdletBinding()]
param(
    [string]$VerifyReceipt,
    [switch]$ReuseVerifiedBuild,
    [switch]$RunSpring,
    [switch]$RunAngularRoleLifecycle,
    [switch]$RecordProductionInventory,
    [switch]$RunSpringRegistration,
    [string]$SpringCapture,
    [string]$SpringRegistrationReceipt,
    [string]$DurableCapture,
    [switch]$VerifyClrBaseReceipts,
    [switch]$M1Controls,
    [string]$ClrCatalogCapture,
    [string]$JvmFixture,
    [string]$JvmInventory,
    [string]$ClrVerbFixture,
    [string]$MatchedHttpFixture,
    [string]$MatchedBaselineBuild,
    [switch]$CheckPublicationDocuments
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$workspace = (Resolve-Path (Join-Path $PSScriptRoot '../../..')).Path
Push-Location -LiteralPath $workspace
try {
    if ($ReuseVerifiedBuild -and -not $VerifyReceipt) {
        throw '-ReuseVerifiedBuild requires -VerifyReceipt'
    }
    if ($VerifyClrBaseReceipts -and (-not $VerifyReceipt -or -not $DurableCapture)) {
        throw '-VerifyClrBaseReceipts requires -VerifyReceipt and a fresh standard -DurableCapture'
    }
    if ($RecordProductionInventory -and $VerifyReceipt) {
        throw '-RecordProductionInventory belongs on the focused build invocation'
    }
    if ($SpringCapture -and -not $RunSpring) {
        throw '-SpringCapture requires -RunSpring'
    }
    if ($RunSpringRegistration -and -not $RunSpring) {
        throw '-RunSpringRegistration requires -RunSpring'
    }
    if ($SpringCapture) {
        $SpringCapture = (Resolve-Path -LiteralPath $SpringCapture).Path
        $enrollmentPath = Join-Path $SpringCapture 'java-capture-enrollment.json'
        $enrollment = Get-Content -Raw -LiteralPath $enrollmentPath | ConvertFrom-Json
        foreach ($pin in @($enrollment, $enrollment.resolved_dependencies)) {
            if (-not $pin.path -or @($pin.sha256).Count -ne 32 -or
                (Get-FileHash -LiteralPath $pin.path -Algorithm SHA256).Hash -ine
                    [Convert]::ToHexString([byte[]]$pin.sha256)) {
                throw "A saved Spring compiler input no longer matches $enrollmentPath"
            }
        }
    }
    if ($SpringRegistrationReceipt) {
        if (-not $RunSpring -or -not $SpringCapture -or $RunSpringRegistration) {
            throw '-SpringRegistrationReceipt requires -RunSpring and -SpringCapture without -RunSpringRegistration'
        }
        $SpringRegistrationReceipt = (Resolve-Path -LiteralPath $SpringRegistrationReceipt).Path
        $registration = Get-Content -Raw -LiteralPath $SpringRegistrationReceipt | ConvertFrom-Json
        if ($registration.status -cne 'pass' -or $registration.scope -cne 'controlled-spring-mvc-registration') {
            throw 'Expected a passing controlled Spring registration receipt'
        }
        $registrationDirectory = Split-Path -Parent $SpringRegistrationReceipt
        $runtimePins = @{
            'registrations.tsv' = $registration.registrations_sha256
            'runtime-classpath.txt' = $registration.classpath_report_sha256
        }
        foreach ($pin in $runtimePins.GetEnumerator()) {
            $inputPath = Join-Path $registrationDirectory $pin.Key
            if (-not $pin.Value -or (Get-FileHash -LiteralPath $inputPath -Algorithm SHA256).Hash -ine $pin.Value) {
                throw "The saved Spring registration receipt does not match $inputPath"
            }
        }
    }
    if ([bool]$JvmFixture -ne [bool]$JvmInventory) {
        throw '-JvmFixture and -JvmInventory must be supplied together'
    }
    if ([bool]$MatchedHttpFixture -ne [bool]$MatchedBaselineBuild) {
        throw '-MatchedHttpFixture and -MatchedBaselineBuild must be supplied together'
    }
    if ($MatchedHttpFixture) {
        $MatchedHttpFixture = (Resolve-Path -LiteralPath $MatchedHttpFixture).Path
        $MatchedBaselineBuild = (Resolve-Path -LiteralPath $MatchedBaselineBuild).Path
        $matchedBaseline = Get-Content -Raw -LiteralPath $MatchedBaselineBuild | ConvertFrom-Json
        if (-not $matchedBaseline.Path -or -not $matchedBaseline.Hash -or
            (Get-FileHash -LiteralPath $matchedBaseline.Path).Hash -ne $matchedBaseline.Hash) {
            throw 'The matched Phase D baseline executable does not match its receipt'
        }
        $null = Resolve-Path -LiteralPath (Join-Path $MatchedHttpFixture 'semantic-shadow.json')
        $null = Resolve-Path -LiteralPath '.clean-ctx/pcg-documents/profile.json'
    }
    if ($ClrVerbFixture) {
        $ClrVerbFixture = (Resolve-Path -LiteralPath $ClrVerbFixture).Path
        $null = Resolve-Path -LiteralPath (Join-Path $ClrVerbFixture 'semantic-shadow.json')
        $null = Resolve-Path -LiteralPath '.clean-ctx/pcg-documents/profile.json'
    }
    if ($CheckPublicationDocuments) {
        $documentProfile = (Resolve-Path -LiteralPath '.clean-ctx/pcg-documents/profile.json').Path
    }
    if ($JvmFixture) {
        $JvmFixture = (Resolve-Path -LiteralPath $JvmFixture).Path
        $JvmInventory = (Resolve-Path -LiteralPath $JvmInventory).Path
        $null = Resolve-Path -LiteralPath (Join-Path $JvmFixture 'semantic-shadow.json')
        $null = Resolve-Path -LiteralPath '.clean-ctx/pcg-documents/profile.json'
    }
    if ($RunSpring -or $DurableCapture -or $ClrCatalogCapture -or $JvmFixture -or
        $RunAngularRoleLifecycle -or $MatchedHttpFixture -or $ClrVerbFixture) {
        $requiredTools = @('python')
        if ($RunSpring -and -not $SpringCapture) {
            $requiredTools += @('java', 'javac', 'mvn')
        } elseif ($RunSpringRegistration) {
            $requiredTools += @('java', 'javac', 'mvn')
        }
        foreach ($name in $requiredTools) {
            if (-not (Get-Command -Name $name -CommandType Application -ErrorAction SilentlyContinue)) {
                throw "The requested Phase D runtime checks require '$name' on PATH"
            }
        }
    }
    if ($DurableCapture) {
        $DurableCapture = (Resolve-Path -LiteralPath $DurableCapture).Path
        if (-not $VerifyReceipt) {
            $null = Resolve-Path -LiteralPath '.clean-ctx/pcg-documents/profile.json'
            & (Join-Path $PSScriptRoot 'Prepare-PhaseCHttpFixture.ps1') -CaptureRoot $DurableCapture -VerifyOnly
        }
    }
    if ($ClrCatalogCapture) {
        $ClrCatalogCapture = (Resolve-Path -LiteralPath $ClrCatalogCapture).Path
        if (-not $VerifyReceipt) {
            $null = Resolve-Path -LiteralPath '.clean-ctx/pcg-documents/profile.json'
            & (Join-Path $PSScriptRoot 'Prepare-PhaseCHttpFixture.ps1') -CaptureRoot $ClrCatalogCapture -VerifyOnly
        }
    }
    function Get-PhaseDSourceIdentity {
        $head = git rev-parse --verify HEAD
        if ($LASTEXITCODE -ne 0) { throw 'Cannot identify the source commit' }
        $paths = @(git -c core.quotepath=false diff --name-only --no-renames HEAD --)
        if ($LASTEXITCODE -ne 0) { throw 'Cannot enumerate changed tracked files' }
        $paths += git -c core.quotepath=false ls-files --others --exclude-standard
        if ($LASTEXITCODE -ne 0) { throw 'Cannot enumerate untracked files' }
        $files = foreach ($path in ($paths | Sort-Object -Unique)) {
            $sha = if (Test-Path -LiteralPath $path -PathType Leaf) {
                (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash
            } else { $null }
            [pscustomobject]@{ Path = $path; SHA256 = $sha }
        }
        [pscustomobject]@{ Commit = $head; ChangedFiles = @($files) }
    }
    $phaseDChecks = [ordered]@{
        protected_document_observation_refuses_added_and_removed_members = 1
        issue_192_protected_authority_requires_current_governed_whole_source = 1
        knowledge_integrity_does_not_depend_on_a_legacy_response_projection = 1
        knowledge_publication_detects_index_corruption_instead_of_silently_repairing_it = 1
        issue_192_spring_semantic_members_are_scanned_once_for_combined_roles = 1
        test_high_fidelity_autowired = 1
        test_low_fidelity_no_autowired = 1
        autowired_field_maps_controller_to_the_injected_service_type = 1
        spring_rest_controller_with_mappings_e2e = 1
        test_all_mapping_annotations = 1
        spring_marker_kind_from_token = 1
        'spring_meta::tests::markers_tests::test_rest_controller_line' = 2
        'spring_meta::tests::markers_tests::test_controller_line' = 1
        issue_192_spring_capture_detection_matches_source_only = 1
        issue_192_java_annotation_receipt_requires_unique_span_and_classpath_origin = 1
        issue_192_java_route_recipe_preserves_missing_and_competing_members = 1
        issue_192_java_endpoint_projections_coalesce_only_agreeing_routes = 1
        issue_192_java_endpoint_projection_preserves_competing_catalog_rules = 1
        issue_192_http_candidate_selection_is_independent_of_native_witness_type = 1
        semantic_http_batch_comparison_uses_artifact_facts_and_refuses_overstatement = 1
        semantic_http_positional_selection_keeps_proof_before_spread = 1
        semantic_catalog_http_endpoint_requires_its_own_proof_and_domain_revision = 1
        issue_192_csharp_attribute_receipt_requires_exact_occurrence_and_revision = 1
        issue_192_http_reference_receipt_checks_produced_occurrence_and_assembly_revision = 1
        issue_192_reconciled_http_facts_follow_canonical_owner_replacement = 1
        issue_192_http_restore_receipt_requires_current_binding_authority_and_partitions = 1
        issue_192_durable_http_empty_partition_retires_only_subscribers_and_rolls_back = 1
        r11_aspnet_attributes_resolve_role_route_and_actions_for_every_supported_spelling = 1
        r11_aspnet_attribute_shadows_and_competing_imports_fail_closed = 1
        r12_migrated_consumers_converge_in_one_compilation_generation = 1
        restore_rejects_csharp_semantic_projection_generation_mismatch = 1
        csharp_structured_headers_version_existing_producer_keys = 1
        semantic_http_aspnet_artifact_retains_exact_action_and_positional_template = 1
        ci_runtime_complete_ = 2
        semantic_catalog_http_recipe_slots_change_across_sqlite_activations = 1
        semantic_catalog_receipt_reproves_claim_after_compatible_activation_only = 1
        semantic_rule_candidates_preserve_unknown_through_negation_and_composition = 1
        semantic_rule_candidates_unknown_blocks_only_the_affected_slot = 1
        semantic_rule_candidates_reconcile_claims_without_hiding_independent_slots = 1
        semantic_catalog_shadow_compares_the_angular_class_role_family_at_artifact_boundary = 1
        semantic_catalog_shadow_owner_roles_coalesce_or_refuse = 1
        semantic_catalog_shadow_enrollment_pins_trust_scope_and_compares_native_roles = 1
        issue_192_angular_role_is_shared_by_constructor_injection_and_members = 1
        issue_192_angular_mixed_owners_share_package_observation = 1
        issue_192_class_role_generation_preserves_canonical_compatibility = 1
        issue_192_mvc_action_plan_changes_only_semantic_compatibility = 1
        semantic_catalog_knowledge_release_changes_rules_over_retained_native_versions = 1
        issue_162_provider_directive_owner_refusals_and_strategy_preservation = 1
        issue_162_provider_value_reference_refusals_repair_and_noncanonical_boundary = 1
        issue_162_view_provider_position_ = 2
        issue_162_standalone_authority_ = 3
        extracts_component_decorator_with_selector = 1
        extracts_injectable_decorator = 1
        extracts_ngmodule_decorator = 1
        extracts_directive_decorator = 1
        extracts_pipe_decorator = 1
        issue_162_module_alias_trace = 2
        semantic_native_coverage_inventory_has_dispositions_and_traceable_controls = 1
        semantic_native_coverage_framework_claims_follow_native_obligations = 1
        engineering_constitution_candidate_uses_existing_typed_authority_links = 1
    }
    if ($M1Controls) {
        $phaseDChecks = [ordered]@{
            issue_192_clr_written_bases_reuse_class_owned_compilation_inputs = 1
            issue_192_clr_direct_base_observation_preserves_operand_and_owner = 1
            issue_192_clr_source_interface_competes_with_external_identity_at_exact_arity = 1
            issue_192_csharp_base_receipt_requires_compiler_manifest_and_unique_span = 1
            issue_192_csharp_attribute_receipt_requires_exact_occurrence_and_revision = 1
            issue_192_service_names_preserve_compatibility_order_and_coalesce = 1
            issue_192_automapper_ignore_uses_nearest_written_member_in_order = 1
            issue_192_signalr_marker_and_graph_share_written_signatures = 1
            written_signalr_operation_markers_preserve_suffix_scope_and_order = 1
            issue_192_spring_semantic_members_are_scanned_once_for_combined_roles = 1
            issue_192_java_shared_field_annotation_projects_each_exact_declarator = 1
            semantic_catalog_member_release_reuses_native_export_proof = 1
            issue_162_member_identity_admission_refuses_forged_pairs_and_duplicate_evidence = 1
            issue_162_member_identity_duplicate_fields_remain_refused = 1
            angular_signal_queries_content_descendants_is_independent_written_evidence = 1
            semantic_catalog_ngrx_activation_pins_previous_plan_and_retires_recipe = 1
            issue_192_ngrx_dependencies_reuse_written_import_index = 1
            issue_192_ngrx_registration_recipe_pins_compatible_native_selection = 1
        }
    }
    if ($VerifyReceipt) {
        $expectedChecks = @($phaseDChecks.Keys) + @('clippy', 'build')
        $recordedChecks = @(Get-Content -Raw -LiteralPath (Join-Path $VerifyReceipt 'results.json') | ConvertFrom-Json)
        if ($recordedChecks.Count -ne $expectedChecks.Count) {
            throw 'The Phase D receipt does not cover the current focused verification batch'
        }
        for ($index = 0; $index -lt $expectedChecks.Count; $index++) {
            $check = $recordedChecks[$index]
            if ($check.Check -cne $expectedChecks[$index] -or $null -eq $check.ExitCode -or
                $check.ExitCode -ne 0 -or $check.ExpectedResult -isnot [bool] -or -not $check.ExpectedResult) {
                throw "The Phase D receipt lacks a successful result for $($expectedChecks[$index])"
            }
            if ($index -lt $phaseDChecks.Count -and
                $check.PassedTests -ne $phaseDChecks[$check.Check]) {
                throw "The Phase D receipt records an incorrect test count for $($check.Check)"
            }
        }
        $before = Get-Content -Raw -LiteralPath (Join-Path $VerifyReceipt 'source-before.json') | ConvertFrom-Json
        $recorded = Get-Content -Raw -LiteralPath (Join-Path $VerifyReceipt 'source-after.json') | ConvertFrom-Json
        if (($before | ConvertTo-Json -Depth 4 -Compress) -cne ($recorded | ConvertTo-Json -Depth 4 -Compress)) {
            throw 'The Phase D receipt recorded a source change during the focused build'
        }
        $current = Get-PhaseDSourceIdentity
        $buildSource = $recorded
        if ($ReuseVerifiedBuild) {
            $operatorOnly = @(
                'verification/research/issue-192/Invoke-PhaseDFocusedVerification.ps1',
                'verification/research/issue-192/Invoke-JvmLifecycleVerification.ps1',
                'verification/research/issue-192/verify_http_lifecycle.py',
                'verification/research/issue-192/verify_angular_role_lifecycle.py',
                'verification/research/issue-192/java-annotation-evidence/verify_capture.py'
                'verification/research/issue-192/java-annotation-evidence/verify_spring_shadow.py'
                'verification/research/issue-192/java-annotation-evidence/capture_maven.py'
                'verification/research/issue-192/java-annotation-evidence/verify_spring_registration.py'
                'verification/research/issue-192/java-annotation-evidence/enroll_spring_lifecycle.py'
                'verification/research/issue-192/java-annotation-evidence/ObserveSpringRegistration.java'
                'verification/research/issue-192/java-annotation-evidence/spring-fixture/pom.xml'
                'verification/research/issue-192/COMPLETION_PLAN.md'
                'verification/research/issue-192/PHASE_E.md'
            )
            $builtInputs = @($recorded.ChangedFiles | Where-Object Path -CNotIn $operatorOnly)
            $currentInputs = @($current.ChangedFiles | Where-Object Path -CNotIn $operatorOnly)
            if ($recorded.Commit -cne $current.Commit -or
                (ConvertTo-Json -InputObject $builtInputs -Depth 4 -Compress) -cne
                (ConvertTo-Json -InputObject $currentInputs -Depth 4 -Compress)) {
                $changed = @(Compare-Object -ReferenceObject (@($builtInputs) + @([pscustomobject]@{ Path = ''; SHA256 = '' })) `
                    -DifferenceObject (@($currentInputs) + @([pscustomobject]@{ Path = ''; SHA256 = '' })) `
                    -Property Path, SHA256 -CaseSensitive |
                    Select-Object -ExpandProperty Path -Unique)
                $details = @()
                if ($recorded.Commit -cne $current.Commit) {
                    $details += "HEAD changed from $($recorded.Commit) to $($current.Commit)."
                }
                if ($changed.Count) {
                    $details += "Changed inputs: $($changed -join ', ')."
                }
                throw "Build inputs changed since the focused verification. $($details -join ' ') Rerun without -VerifyReceipt and -ReuseVerifiedBuild to generate a fresh receipt."
            }
            $recorded = $current
        }
        if (($recorded | ConvertTo-Json -Depth 4 -Compress) -cne ($current | ConvertTo-Json -Depth 4 -Compress)) {
            throw 'The current worktree differs from the Phase D build receipt'
        }
        $binary = Get-Content -Raw -LiteralPath (Join-Path $VerifyReceipt 'binary.json') | ConvertFrom-Json
        if ((Get-FileHash -LiteralPath $binary.Path -Algorithm SHA256).Hash -ne $binary.Hash) {
            throw 'The current executable differs from the Phase D build receipt'
        }
        $durableFailure = $null
        if ($CheckPublicationDocuments) {
            try {
                $descriptionPath = Join-Path $VerifyReceipt 'publication-describe.json'
                & $binary.Path pcg documents describe --profile $documentProfile |
                    Set-Content -LiteralPath $descriptionPath -Encoding utf8NoBOM
                if ($LASTEXITCODE -ne 0) { throw "Document description failed. See $descriptionPath" }
                $description = Get-Content -Raw -LiteralPath $descriptionPath | ConvertFrom-Json
                if ($description.diagnostics.Count -or -not $description.descriptor.accepted_state_digest -or
                    $description.descriptor.accepted_state_digest -cne $description.descriptor.proposed_state_digest) {
                    throw "Publication documents need reconciliation. See $descriptionPath"
                }
                $requests = Join-Path $VerifyReceipt 'publication-context-requests.json'
                $authorities = @(
                    'AUTH.ENGINEERING_CONSTITUTION',
                    'AUTH.HTTP_DURABLE_RELATIONSHIPS',
                    'AUTH.ANGULAR_CLASS_ROLE_CATALOG'
                )
                $queries = @($authorities | ForEach-Object {
                    @{ workspaceRoot = $workspace; mode = 'context'; id = $_; maxNodes = 128; maxEdges = 512 }
                })
                ConvertTo-Json -InputObject $queries -Depth 4 |
                    Set-Content -LiteralPath $requests -Encoding utf8NoBOM
                $knowledge = Join-Path $VerifyReceipt ('publication-knowledge-' + [Guid]::NewGuid().ToString('N'))
                $documentLaunch = "$knowledge-launch"
                [void][IO.Directory]::CreateDirectory($documentLaunch)
                @{
                    cbm = @{ enabled = $false; auto_launch = $false }
                    proxy = @{ auto_start = $false }
                    cache = @{ enabled = $false }
                    persistence = @{ enabled = $false }
                } | ConvertTo-Json -Depth 4 |
                    Set-Content -LiteralPath (Join-Path $documentLaunch '.clean-ctx.json') -Encoding utf8NoBOM
                & (Join-Path $workspace 'verification/pcg-175/invoke-workspace-knowledge.ps1') `
                    -WorkspaceRoot $workspace -Profile $documentProfile -Binary $binary.Path `
                    -Requests $requests -OutputRoot $knowledge -LaunchDirectory $documentLaunch
                $documentReceiptPath = Join-Path $knowledge 'receipt.json'
                $documentReceipt = Get-Content -Raw -LiteralPath $documentReceiptPath | ConvertFrom-Json
                if ($documentReceipt.process_exit_code -ne 0 -or $documentReceipt.binary_sha256 -ine $binary.Hash -or
                    ($documentReceipt.queries.node -join '|') -cne ($authorities -join '|') -or
                    ($documentReceipt.queries | Where-Object {
                        $_.result_state -cne 'ready' -or -not $_.catalog_current -or
                        -not $_.complete -or $_.diagnostics.Count
                    })) {
                    throw "Authority context verification failed. See $documentReceiptPath"
                }
            } catch {
                $durableFailure = $_.Exception.Message
            }
            if (($recorded | ConvertTo-Json -Depth 4 -Compress) -cne
                ((Get-PhaseDSourceIdentity) | ConvertTo-Json -Depth 4 -Compress)) {
                throw 'Source identity changed during publication document verification'
            }
        }
        if ($MatchedHttpFixture) {
            try {
                & (Join-Path $PSScriptRoot 'Invoke-MatchedHttpPublication.ps1') `
                    -Fixture $MatchedHttpFixture -PhaseDBuild $MatchedBaselineBuild `
                    -PhaseEBuild (Join-Path $VerifyReceipt 'binary.json') `
                    -OwnerProfile '.clean-ctx/pcg-documents/profile.json'
            } catch {
                $durableFailure = (@($durableFailure, $_.Exception.Message) -ne $null) -join "`n"
            }
            if (($recorded | ConvertTo-Json -Depth 4 -Compress) -cne
                ((Get-PhaseDSourceIdentity) | ConvertTo-Json -Depth 4 -Compress)) {
                throw 'Source identity changed during matched HTTP publication'
            }
        }
        if ($ClrCatalogCapture) {
            try {
                & (Join-Path $PSScriptRoot 'Invoke-ClrCatalogAttributeVerification.ps1') -VerifyReceipt $VerifyReceipt -CaptureRoot $ClrCatalogCapture
            } catch {
                $durableFailure = (@($durableFailure, $_.Exception.Message) -ne $null) -join "`n"
            }
            if (($recorded | ConvertTo-Json -Depth 4 -Compress) -cne
                ((Get-PhaseDSourceIdentity) | ConvertTo-Json -Depth 4 -Compress)) {
                throw 'Source identity changed during CLR catalog lifecycle verification'
            }
        }
        if ($ClrVerbFixture) {
            $verbLog = Join-Path $VerifyReceipt ('clr-verb-parity-' + [Guid]::NewGuid().ToString('N') + '.log')
            $ownerProfile = (Resolve-Path -LiteralPath '.clean-ctx/pcg-documents/profile.json').Path
            python (Join-Path $PSScriptRoot 'verify_http_lifecycle.py') --binary $binary.Path `
                --binary-sha256 $binary.Hash --fixture $ClrVerbFixture --owner-profile $ownerProfile `
                --clr-verb-parity 2>&1 | Tee-Object -FilePath $verbLog | Out-Host
            if ($LASTEXITCODE -ne 0) {
                $durableFailure = (@($durableFailure, "CLR verb parity failed. See $verbLog") -ne $null) -join "`n"
            }
            if (($recorded | ConvertTo-Json -Depth 4 -Compress) -cne
                ((Get-PhaseDSourceIdentity) | ConvertTo-Json -Depth 4 -Compress)) {
                throw 'Source identity changed during CLR verb verification'
            }
        }
        if ($DurableCapture) {
            $fixture = Join-Path $workspace ('target/issue-192-durable-release-' + [Guid]::NewGuid().ToString('N'))
            $durableReceipt = "$fixture.json"
            $durableLog = "$fixture.log"
            $durable = [ordered]@{
                Status = 'pending'
                FocusedReceipt = (Resolve-Path -LiteralPath $VerifyReceipt).Path
                Binary = $binary
                CaptureDirectory = $DurableCapture
                Fixture = $fixture
                Log = $durableLog
                LifecycleReceipt = (Join-Path $fixture 'lifecycle/receipt.json')
                ExitCode = $null
            }
            Write-Host "Phase D durable release receipt: $durableReceipt"
            try {
                $ownerProfile = (Resolve-Path -LiteralPath '.clean-ctx/pcg-documents/profile.json').Path
                & (Join-Path $PSScriptRoot 'Prepare-PhaseCHttpFixture.ps1') -CaptureRoot $DurableCapture -OutputRoot $fixture
                python (Join-Path $PSScriptRoot 'verify_http_lifecycle.py') --binary $binary.Path `
                    --binary-sha256 $binary.Hash --fixture $fixture --owner-profile $ownerProfile --knowledge-release 2>&1 |
                    Tee-Object -FilePath $durableLog | Out-Host
                $durable.ExitCode = $LASTEXITCODE
                if ($durable.ExitCode -ne 0) { throw "Phase D durable release verification failed. See $durableLog" }
                $producerLog = "$durableLog.clr-producer"
                $baseReceiptArgs = if ($VerifyClrBaseReceipts) { @('--verify-clr-bases') } else { @() }
                python (Join-Path $PSScriptRoot 'verify_http_lifecycle.py') --binary $binary.Path `
                    --binary-sha256 $binary.Hash --fixture $fixture --owner-profile $ownerProfile --clr-producer-release @baseReceiptArgs 2>&1 |
                    Tee-Object -FilePath $producerLog | Out-Host
                $durable['ProducerExitCode'] = $LASTEXITCODE
                $durable['ProducerLog'] = $producerLog
                $producerRun = Get-ChildItem -LiteralPath $fixture -Directory -Filter 'clr-producer-release-*' |
                    Select-Object -First 1
                if ($producerRun) {
                    $durable['ProducerLifecycleReceipt'] = Join-Path $producerRun.FullName 'receipt.json'
                }
                if ($durable.ProducerExitCode -ne 0) {
                    throw "Phase D CLR producer lifecycle verification failed. See $producerLog"
                }
                $durable.Status = 'pass'
            } catch {
                $durable.Status = 'failed'
                $durable['Failure'] = $_.Exception.Message
                $durableFailure = (@($durableFailure, $durable['Failure']) -ne $null) -join "`n"
                Write-Host $durable['Failure']
            } finally {
                $durable | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $durableReceipt -Encoding utf8NoBOM
            }
            if (($recorded | ConvertTo-Json -Depth 4 -Compress) -cne
                ((Get-PhaseDSourceIdentity) | ConvertTo-Json -Depth 4 -Compress)) {
                throw 'Source identity changed during durable release verification'
            }
        }
        if ($JvmFixture) {
            $jvmLog = Join-Path $workspace ('target/issue-192-jvm-lifecycle-' + [Guid]::NewGuid().ToString('N') + '.log')
            $ownerProfile = (Resolve-Path -LiteralPath '.clean-ctx/pcg-documents/profile.json').Path
            python (Join-Path $PSScriptRoot 'verify_http_lifecycle.py') --binary $binary.Path `
                --binary-sha256 $binary.Hash --fixture $JvmFixture --owner-profile $ownerProfile `
                --jvm-inventory $JvmInventory 2>&1 | Tee-Object -FilePath $jvmLog | Out-Host
            if ($LASTEXITCODE -ne 0) {
                $durableFailure = (@($durableFailure, "Phase D JVM lifecycle verification failed. See $jvmLog") -ne $null) -join "`n"
            }
            if (($recorded | ConvertTo-Json -Depth 4 -Compress) -cne
                ((Get-PhaseDSourceIdentity) | ConvertTo-Json -Depth 4 -Compress)) {
                throw 'Source identity changed during JVM lifecycle verification'
            }
        }
        if ($RunAngularRoleLifecycle) {
            $angularOutput = Join-Path $workspace ('target/issue-192-angular-role-' + [Guid]::NewGuid().ToString('N'))
            $ownerProfile = (Resolve-Path -LiteralPath '.clean-ctx/pcg-documents/profile.json').Path
            python (Join-Path $PSScriptRoot 'verify_angular_role_lifecycle.py') --binary $binary.Path `
                --binary-sha256 $binary.Hash --owner-profile $ownerProfile --output $angularOutput
            if ($LASTEXITCODE -ne 0) {
                $durableFailure = (@($durableFailure, "Phase D Angular role lifecycle verification failed. See $angularOutput") -ne $null) -join "`n"
            }
            if (($recorded | ConvertTo-Json -Depth 4 -Compress) -cne
                ((Get-PhaseDSourceIdentity) | ConvertTo-Json -Depth 4 -Compress)) {
                throw 'Source identity changed during Angular role lifecycle verification'
            }
        }
        if ($RunSpring) {
            $javaEvidence = Join-Path $PSScriptRoot 'java-annotation-evidence'
            $javaFixture = Join-Path $javaEvidence 'spring-fixture'
            $runId = [Guid]::NewGuid().ToString('N')
            $targetDir = (Resolve-Path -LiteralPath target).Path
            $capture = if ($SpringCapture) { $SpringCapture } else { Join-Path $targetDir "issue-192-spring-$runId" }
            $shadow = Join-Path $targetDir "issue-192-spring-shadow-$runId"
            $runReceipt = Join-Path $targetDir "issue-192-spring-$runId.json"
            $captureLog = Join-Path $targetDir "issue-192-spring-$runId.capture.log"
            $collectorControl = Join-Path $targetDir "issue-192-javac-control-$runId"
            $collectorLog = "$collectorControl.log"
            $shadowLog = Join-Path $targetDir "issue-192-spring-$runId.shadow.log"
            $registration = Join-Path $targetDir "issue-192-spring-registration-$runId"
            $receipt = [ordered]@{
                Status = 'pending'
                FocusedReceipt = (Resolve-Path -LiteralPath $VerifyReceipt).Path
                Source = $recorded
                BuildSource = $buildSource
                Binary = $binary
                CaptureDirectory = $capture
                CaptureReused = [bool]$SpringCapture
                CaptureLog = if ($SpringCapture) { $null } else { $captureLog }
                CaptureExitCode = $null
                CollectorControlReceipt = if ($SpringCapture) { $null } else { Join-Path $collectorControl 'receipt.json' }
                CollectorControlLog = if ($SpringCapture) { $null } else { $collectorLog }
                CollectorControlExitCode = $null
                ShadowLog = $shadowLog
                ShadowExitCode = $null
                SpringReceipt = (Join-Path $shadow 'receipt.json')
                RegistrationReceipt = if ($RunSpringRegistration) { Join-Path $registration 'receipt.json' } else { $SpringRegistrationReceipt }
                RegistrationReused = [bool]$SpringRegistrationReceipt
                RegistrationLog = if ($RunSpringRegistration) { "$registration.log" }
                RegistrationExitCode = $null
            }
            Write-Host "Spring verification receipt: $runReceipt"
            try {
                if (-not $SpringCapture) {
                    python (Join-Path $javaEvidence 'verify_capture.py') --output $collectorControl 2>&1 |
                        Tee-Object -FilePath $collectorLog | Out-Host
                    $receipt.CollectorControlExitCode = $LASTEXITCODE
                    if ($receipt.CollectorControlExitCode -ne 0) { throw "Java collector control failed. See $collectorLog" }
                    $testedCollector = Get-Content -Raw -LiteralPath $receipt.CollectorControlReceipt | ConvertFrom-Json
                    python (Join-Path $javaEvidence 'capture_maven.py') `
                        --pom (Join-Path $javaFixture 'pom.xml') `
                        --source (Join-Path $javaFixture 'OrdersController.java') `
                        --demands (Join-Path $javaFixture 'demands.txt') `
                        --evaluated-main-sources --collector-sha256 $testedCollector.collector_sha256 --output $capture 2>&1 |
                        Tee-Object -FilePath $captureLog | Out-Host
                    $receipt.CaptureExitCode = $LASTEXITCODE
                    if ($receipt.CaptureExitCode -ne 0) { throw "Spring compiler capture failed. See $captureLog" }
                }
                if ((Get-FileHash -LiteralPath $binary.Path -Algorithm SHA256).Hash -ne $binary.Hash) {
                    throw 'The executable changed during Spring compiler capture'
                }
                if ($RunSpringRegistration) {
                    python (Join-Path $javaEvidence 'verify_spring_registration.py') `
                        --capture $capture --output $registration 2>&1 |
                        Tee-Object -FilePath $receipt.RegistrationLog | Out-Host
                    $receipt.RegistrationExitCode = $LASTEXITCODE
                    if ($receipt.RegistrationExitCode -ne 0) {
                        throw "Spring registration control failed. See $($receipt.RegistrationLog)"
                    }
                    $registry = Get-Content -Raw -LiteralPath $receipt.RegistrationReceipt | ConvertFrom-Json
                    if ($registry.status -cne 'pass' -or $registry.scope -cne 'controlled-spring-mvc-registration') {
                        throw "Invalid Spring registration receipt: $($receipt.RegistrationReceipt)"
                    }
                }
                $registrationArgs = @()
                if ($receipt.RegistrationReceipt) {
                    $registrationArgs = @('--registration-receipt', $receipt.RegistrationReceipt)
                }
                python (Join-Path $javaEvidence 'verify_spring_shadow.py') `
                    --binary $binary.Path --binary-sha256 $binary.Hash --capture $capture --output $shadow @registrationArgs 2>&1 |
                    Tee-Object -FilePath $shadowLog | Out-Host
                $receipt.ShadowExitCode = $LASTEXITCODE
                if ($receipt.ShadowExitCode -ne 0) { throw "Spring production verification failed. See $shadowLog" }
                $result = Get-Content -Raw -LiteralPath $receipt.SpringReceipt | ConvertFrom-Json
                if ($result.status -cne 'pass' -or $result.binary_sha256 -ne $binary.Hash) {
                    throw "Spring receipt did not verify the focused build: $($receipt.SpringReceipt)"
                }
                $receipt['SourceAfter'] = Get-PhaseDSourceIdentity
                if (($recorded | ConvertTo-Json -Depth 4 -Compress) -cne
                    ($receipt.SourceAfter | ConvertTo-Json -Depth 4 -Compress)) {
                    throw 'Source identity changed during Spring production verification'
                }
                $receipt.Status = 'pass'
            } catch {
                $receipt.Status = 'failed'
                $receipt['Failure'] = $_.Exception.Message
                throw
            } finally {
                $receipt | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $runReceipt -Encoding utf8NoBOM
            }
            if ($durableFailure) { throw $durableFailure }
            return $runReceipt
        }
        if ($durableFailure) { throw $durableFailure }
        return $binary.Path
    }
    $receiptPrefix = if ($M1Controls) { 'issue-192-m1' } else { 'issue-192-phase-d' }
    $phaseDEvidence = Join-Path $workspace ("target/$receiptPrefix-" + [Guid]::NewGuid().ToString('N'))
    [IO.Directory]::CreateDirectory($phaseDEvidence) | Out-Null
    $phaseDStart = Get-PhaseDSourceIdentity
    $phaseDStart | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $phaseDEvidence 'source-before.json') -Encoding utf8NoBOM
    $phaseDResults = foreach ($check in $phaseDChecks.GetEnumerator()) {
        $logName = $check.Key.Replace('::', '.') + '.txt'
        $log = Join-Path $phaseDEvidence $logName
        cargo test --all-features --lib $check.Key 2>&1 | Tee-Object -FilePath $log | Out-Host
        $exitCode = $LASTEXITCODE
        $summary = @(Select-String -LiteralPath $log -Pattern '^test result: ok\. ([0-9]+) passed; 0 failed;')
        $passedTests = if ($summary.Count -eq 1) { [int]$summary[0].Matches[0].Groups[1].Value }
        $passed = $passedTests -eq $check.Value
        $diagnostic = if ($exitCode -ne 0 -or -not $passed) {
            $failure = Select-String -LiteralPath $log -Pattern '^error(?:\[|:)|^thread .* panicked at' -Context 0, 3 |
                Select-Object -First 1
            if ($failure) {
                (@($failure.Line) + $failure.Context.PostContext) -join "`n"
            } else {
                Select-String -LiteralPath $log -Pattern '^test result:' |
                    Select-Object -First 1 -ExpandProperty Line
            }
        }
        [pscustomobject]@{
            Check = $check.Key
            ExitCode = $exitCode
            ExpectedResult = $passed
            PassedTests = $passedTests
            Log = $log
            Diagnostic = $diagnostic
        }
        if ($exitCode -ne 0 -and -not (Select-String -LiteralPath $log -Pattern '^test result:' -Quiet)) {
            break
        }
    }
    if (@($phaseDResults).Count -eq $phaseDChecks.Count) {
        cargo clippy --all-targets --all-features -- -D warnings 2>&1 |
            Tee-Object -FilePath (Join-Path $phaseDEvidence 'clippy.txt') | Out-Host
        $lintExitCode = $LASTEXITCODE
        $phaseDResults = @($phaseDResults) + [pscustomobject]@{
            Check = 'clippy'
            ExitCode = $lintExitCode
            ExpectedResult = $lintExitCode -eq 0
        }
    }
    $phaseDBinary = $null
    if (@($phaseDResults).Count -eq ($phaseDChecks.Count + 1) -and
        -not ($phaseDResults | Where-Object { $_.ExitCode -ne 0 -or -not $_.ExpectedResult })) {
        $buildLog = Join-Path $phaseDEvidence 'build.jsonl'
        cargo build --all-features --bin clean-ctx --message-format=json-render-diagnostics |
            Set-Content -LiteralPath $buildLog -Encoding utf8NoBOM
        $buildExitCode = $LASTEXITCODE
        $artifacts = @(Get-Content -LiteralPath $buildLog | ForEach-Object {
            $entry = ConvertFrom-Json -InputObject $_
            if ($entry.reason -eq 'compiler-artifact' -and $entry.target.name -eq 'clean-ctx' -and $entry.executable) {
                $entry.executable
            }
        })
        if ($buildExitCode -eq 0 -and $artifacts.Count -eq 1 -and
            (Test-Path -LiteralPath $artifacts[0] -PathType Leaf)) {
            $phaseDBinary = Get-FileHash -LiteralPath $artifacts[0] -Algorithm SHA256 |
                Select-Object Path, Hash
        }
        $phaseDResults = @($phaseDResults) + [pscustomobject]@{
            Check = 'build'
            ExitCode = $buildExitCode
            ExpectedResult = $null -ne $phaseDBinary
        }
    }
    ConvertTo-Json -InputObject @($phaseDResults) | Set-Content -LiteralPath (Join-Path $phaseDEvidence 'results.json') -Encoding utf8NoBOM
    if ($RecordProductionInventory -and $phaseDBinary) {
        $inventoryPath = Join-Path $phaseDEvidence 'production-inventory.json'
        $baselines = @('7f8b6c73dffbc86ffa9d90ce26418ab46be0b2e8', 'c99f2b9c')
        if ($MatchedHttpFixture) { $baselines += 'a048aada' }
        $inventory = @(& (Join-Path $PSScriptRoot 'Measure-ProductionInventory.ps1') -Baseline $baselines)
        ConvertTo-Json -InputObject $inventory -Depth 4 |
            Set-Content -LiteralPath $inventoryPath -Encoding utf8NoBOM
        Write-Host "Phase D production inventory: $inventoryPath"
    }
    $phaseDEnd = Get-PhaseDSourceIdentity
    $phaseDEnd | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $phaseDEvidence 'source-after.json') -Encoding utf8NoBOM
    Write-Host "Phase D focused receipt: $(Join-Path $phaseDEvidence 'results.json')"
    if (($phaseDStart | ConvertTo-Json -Depth 4 -Compress) -cne ($phaseDEnd | ConvertTo-Json -Depth 4 -Compress)) {
        throw 'Source identity changed during Phase D verification'
    }
    if (@($phaseDResults).Count -ne ($phaseDChecks.Count + 2) -or ($phaseDResults | Where-Object { $_.ExitCode -ne 0 -or -not $_.ExpectedResult })) {
        throw 'Phase D focused verification is incomplete or failed'
    }
    $phaseDBinary | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $phaseDEvidence 'binary.json') -Encoding utf8NoBOM
    Write-Host "Phase D verified build: $($phaseDBinary.Path)"
    if ($RunSpring -or $DurableCapture -or $ClrCatalogCapture -or $JvmFixture -or
        $RunAngularRoleLifecycle -or $MatchedHttpFixture -or $ClrVerbFixture -or $CheckPublicationDocuments) {
        & $PSCommandPath -VerifyReceipt $phaseDEvidence -RunSpring:$RunSpring `
            -RunAngularRoleLifecycle:$RunAngularRoleLifecycle `
            -SpringCapture $SpringCapture -DurableCapture $DurableCapture -ClrCatalogCapture $ClrCatalogCapture -RunSpringRegistration:$RunSpringRegistration `
            -SpringRegistrationReceipt $SpringRegistrationReceipt -JvmFixture $JvmFixture -JvmInventory $JvmInventory `
            -MatchedHttpFixture $MatchedHttpFixture -MatchedBaselineBuild $MatchedBaselineBuild -ClrVerbFixture $ClrVerbFixture `
            -CheckPublicationDocuments:$CheckPublicationDocuments
    } else {
        Write-Output $phaseDEvidence
    }
} finally {
    Pop-Location
}
