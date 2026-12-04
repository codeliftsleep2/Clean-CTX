"""Operator-owned focused E7-R3 verification; no field execution or full suite.

Run once from the Clean-CTX root. All child runs use the existing bounded helper.
Fresh receipts are mandatory; failed runs are retained, never automatically retried.
"""
import hashlib
import importlib.util
import json
from pathlib import Path
import shutil

ROOT = Path(__file__).resolve().parents[3]
OUT = ROOT / "target/ops-r1/e7-r3-20261203"
BASELINE = ROOT / "target/ops-r1/e7-r2-implementation-20261203/clean-ctx.exe"
BASELINE_SHA = "9bdc144a47cc7329444278a41850047cb8fe97fc6de4c63ce9c7bfa271fb9272"


def main():
    spec = importlib.util.spec_from_file_location("bounded", ROOT / "verification/ops-r1/e1/measure.py")
    bounded = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(bounded)
    assert Path.cwd().resolve() == ROOT, "Run from the Clean-CTX root"
    assert bounded.sha(BASELINE) == BASELINE_SHA, "Accepted baseline executable required; do not rebuild it"
    assert not (OUT / "build-tests").exists(), "Fresh receipts required; no automatic retries"
    if (OUT / "baseline.exe").exists():
        assert bounded.sha(OUT / "baseline.exe") == BASELINE_SHA, "Archived baseline drift"
    else:
        shutil.copy2(BASELINE, OUT / "baseline.exe")
    files = sorted(p for p in (ROOT / "src").rglob("*") if p.is_file())
    files += [ROOT / name for name in ["Cargo.toml", "Cargo.lock"]]
    build_script = ROOT / "build.rs"
    has_build_script = build_script.is_file()
    if has_build_script:
        files.append(build_script)
    files += sorted((ROOT / "verification/ops-r1/e7-r2/schemas").glob("*.json"))
    files += [Path(__file__).resolve(), ROOT / "verification/ops-r1/e7-r2/measure_compact.py"]
    manifest = [{"path": str(p.relative_to(ROOT)), "sha256": bounded.sha(p)} for p in files]
    bounded.save(OUT / "sources.json", manifest)

    def unchanged():
        assert build_script.is_file() == has_build_script, "Build-script presence changed"
        assert all(bounded.sha(ROOT / row["path"]) == row["sha256"] for row in manifest), "Source drift"

    def run(name, command, seconds, mib=512):
        result = bounded.bounded(command, OUT / name, seconds, mib)
        print(name, result["exit_code"], flush=True)
        assert result["exit_code"] == 0, f"Inspect {OUT / name}; no automatic retry"
        unchanged()

    def archive(directory, target, destination):
        for line in (OUT / directory / "stdout.txt").read_text(encoding="utf-8").splitlines():
            try:
                artifact = json.loads(line)
            except ValueError:
                continue
            if artifact.get("reason") == "compiler-artifact" and artifact.get("executable") and artifact["target"]["name"] == target:
                shutil.copy2(artifact["executable"], OUT / destination)
        assert (OUT / destination).exists()

    run("file-sizes", ["powershell", "-NoProfile", "-File", "scripts/check-file-sizes.ps1"], 60)
    run("build-tests", ["cargo", "test", "--lib", "--all-features", "--no-run", "--message-format=json",
        "--config", "profile.test.opt-level=1", "--config", 'profile.test.package."*".opt-level=3',
        "--config", "profile.test.debug-assertions=true", "--config", "profile.test.overflow-checks=true"], 1500, 8192)
    archive("build-tests", "clean_ctx", "tests.exe")
    run("new-regressions", [str(OUT / "tests.exe"), "e7_r3_", "--test-threads=1", "--nocapture"], 180)
    patterns = ["e6b_", "source_observations::tests::", "request_budget::tests::", "direct_identity::tests::",
                "claim_composition::tests::", "tests_batch",
                "issue_162_resolver_registration_required_publication_failure_is_not_empty_success",
                "issue_162_resolver_registration_complete_admission_rejects_missing_extra_crossed",
                "e6c_", "e7_r1_", "e7_r2_"]
    for index, pattern in enumerate(patterns):
        run(f"control-{index}", [str(OUT / "tests.exe"), pattern, "--test-threads=1",
                                 "--skip", "transport_reservation_tests"], 180)
    run("clippy", ["cargo", "clippy", "--lib", "--all-features", "--", "-D", "warnings"], 900, 8192)
    run("build-mcp", ["cargo", "build", "--bin", "clean-ctx", "--all-features", "--message-format=json"], 1500, 8192)
    archive("build-mcp", "clean-ctx", "candidate.exe")
    bounded.save(OUT / "identities.json", {
        "baseline_executable_sha256": bounded.sha(OUT / "baseline.exe"),
        "candidate_executable_sha256": bounded.sha(OUT / "candidate.exe"),
        "test_executable_sha256": bounded.sha(OUT / "tests.exe"),
        "source_manifest_sha256": bounded.sha(OUT / "sources.json"),
    })
    fixture = None
    for retained in [512, 192]:
        for label in ["baseline", "candidate"]:
            case = f"comparison-{label}-{retained}"
            command = ["python", "-X", "utf8", str(ROOT / "verification/ops-r1/e7-r2/measure_compact.py"),
                       "--binary", str(OUT / f"{label}.exe"), "--output", str(OUT / case),
                       "--retained-mib", str(retained)]
            if fixture is not None:
                command += ["--workspace-root", str(fixture)]
            if retained == 192:
                command += ["--response-mib", "32"]
                if label == "baseline":
                    command += ["--allow-retention-refusal"]
            run(case + "-watchdog", command, 180)
            if fixture is None:
                fixture = OUT / case / "workspace"
    hashes = [hashlib.sha256((OUT / f"comparison-{label}-{retained}/fixture-identities.json").read_bytes()).hexdigest()
              for retained in [512, 192] for label in ["baseline", "candidate"]]
    assert len(set(hashes)) == 1, "Fixture changed between comparisons"
    print("Focused gates and identical-fixture comparisons complete; return receipts for review.")


if __name__ == "__main__":
    main()
