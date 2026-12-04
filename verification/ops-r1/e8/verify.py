"""Operator-owned E8 checkpoint builds, focused gates and local stdio measurements.

No field execution, full suite, AF-PERF, commits or publication. Existing Windows
Job Object/watchdog and schema-validating stdio drivers own all child runtimes.
"""
import argparse
import hashlib
import importlib.util
import json
import re
from pathlib import Path
import shutil
import subprocess
import zipfile

ROOT = Path(__file__).resolve().parents[3]


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def save(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=2), encoding="utf-8")


def sources(root):
    files = sorted(p for p in (root / "src").rglob("*") if p.is_file())
    files += [root / n for n in ["Cargo.toml", "Cargo.lock", "build.rs"] if (root / n).exists()]
    return [{"path": str(p.relative_to(root)), "sha256": sha(p)} for p in files]


def material(directory):
    results = {}
    for path in sorted(directory.rglob("*.response.json")):
        value = json.loads(path.read_bytes()).get("result", {}).get("structuredContent")
        if isinstance(value, dict) and "rule_version" in value:
            assert value["execution"]["state"] == "completed", path
            assert value["response_completeness"]["state"] == "complete", path
            value.pop("execution")
            results[path.parent.name] = value
    assert len(results) == 2, "Expected complete inline and compact results"
    return results


def main(options):
    assert Path.cwd().resolve() == ROOT, "Run from the Clean-CTX root"
    out = options.output.resolve()
    assert out.is_relative_to((ROOT / "target/ops-r1").resolve())
    out.mkdir(parents=True, exist_ok=False)
    spec = importlib.util.spec_from_file_location("bounded", ROOT / "verification/ops-r1/e1/measure.py")
    bounded = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(bounded)
    frozen = sources(ROOT)
    save(out / "candidate-sources.json", frozen)
    definition_files = [Path(__file__), ROOT / "verification/ops-r1/e7-r2/measure_compact.py",
                        ROOT / "verification/ops-r1/e1/measure.py", ROOT / "verification/ops-r1/e6c/stdio.py"]
    definitions = {str(p.relative_to(ROOT)): sha(p) for p in definition_files}
    save(out / "verification-definitions.json", definitions)

    def unchanged():
        assert sources(ROOT) == frozen, "Candidate source drift; retain failed receipts"
        assert all(sha(ROOT / name) == digest for name, digest in definitions.items()), "Driver drift"

    def run(name, command, seconds=180, mib=512):
        result = bounded.bounded(command, out / name, seconds, mib)
        print(name, result["exit_code"], flush=True)
        if result["exit_code"] != 0:
            # Cargo JSON diagnostics go to stdout, not the progress-only stderr.
            # Surface the error while preserving the complete original receipts.
            diagnostics = []
            for line in (out / name / "stdout.txt").read_text(encoding="utf-8").splitlines():
                try:
                    item = json.loads(line)
                except ValueError:
                    continue
                if item.get("reason") == "compiler-message" and item["message"]["level"] == "error":
                    diagnostics.append(item["message"].get("rendered", item["message"]["message"]))
            if diagnostics:
                print("\n".join(diagnostics)[:12000], flush=True)
        assert result["exit_code"] == 0, f"Inspect {out / name}; no automatic retry"
        unchanged()

    reused = options.reuse_a_receipts.resolve(strict=True) if options.reuse_a_receipts else None
    if reused is not None:
        assert reused != out and reused.is_relative_to((ROOT / "target/ops-r1").resolve())
        for receipt in sorted(reused.glob("a-*/receipt.json")):
            assert json.loads(receipt.read_text(encoding="utf-8"))["exit_code"] == 0, receipt
        required = ["a-build-tests", "a-regressions", "a-control-e6b_", "a-control-e6c_",
                    "a-control-e7_r1_", "a-control-e7_r2_", "a-control-e7_r3_", "a-clippy", "a-build-mcp"]
        assert all((reused / name / "receipt.json").exists() for name in required)
        identities = json.loads((reused / "a-identities.json").read_text(encoding="utf-8"))
        assert sha(reused / "a.exe") == identities["executable_sha256"]
        assert sha(reused / "a-tests.exe") == identities["test_executable_sha256"]
        assert sha(reused / "a-sources.json") == identities["source_manifest_sha256"]
        reference_identity = json.loads((reused / "reference-identity.json").read_text(encoding="utf-8"))
        assert sha(reused / "reference.exe") == reference_identity["sha256"]
        stage_a = reused / "source-a"
        frozen_a = json.loads((reused / "a-sources.json").read_text(encoding="utf-8"))
        assert sources(stage_a) == frozen_a, "Retained A source drift"
        checkpoint_identity = json.loads((reused / "a-checkpoint-identity.json").read_text(encoding="utf-8"))
        for row in checkpoint_identity["files"]:
            assert sha(options.a_source / row["path"]) == row["sha256"], "Selected A differs from verified A"
        for name in ["a.exe", "a-tests.exe", "a-identities.json", "a-sources.json",
                     "a-checkpoint-identity.json", "reference.exe", "reference-identity.json", "e8-a-measurements.json"]:
            shutil.copy2(reused / name, out / name)
        retained = json.loads((reused / "e8-a-measurements.json").read_text(encoding="utf-8"))
        assert len(retained) == 2 * options.samples, "Retained A sample membership differs"
        expected_material = material(reused / "a-candidate-0")
        for row in retained:
            assert material(reused / row["case"]) == expected_material, row["case"]
        save(out / "reused-a-evidence.json", {"directory":str(reused),
            "source_manifest_sha256":identities["source_manifest_sha256"],
            "measurements_sha256":sha(reused / "e8-a-measurements.json"),
            "qualification":"Only A/reference evidence reused; prior B rows invalid"})
    else:
        # Materialize the preserved A source into an isolated archival build tree.
        # The operator checkout, index and refs are never rewritten.
        checkpoint = options.a_source.resolve(strict=True)
        identity_path = checkpoint.parent / "identity.json"
        identity = json.loads(identity_path.read_text(encoding="utf-8"))
        for row in identity["files"]:
            assert sha(checkpoint / row["path"]) == row["sha256"], "A checkpoint drift"
        archive = out / "base.zip"
        subprocess.run(["git", "archive", "--format=zip", "--output", str(archive), identity["base_commit"]],
                       cwd=ROOT, check=True, timeout=120)
        stage_a = out / "source-a"
        stage_a.mkdir()
        with zipfile.ZipFile(archive) as zipped:
            for item in zipped.infolist():
                assert (stage_a / item.filename).resolve().is_relative_to(stage_a.resolve())
            zipped.extractall(stage_a)
        for row in identity["files"]:
            destination = stage_a / row["path"]
            destination.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(checkpoint / row["path"], destination)
        frozen_a = sources(stage_a)
        save(out / "a-sources.json", frozen_a)
        shutil.copy2(identity_path, out / "a-checkpoint-identity.json")
        reference = options.baseline.resolve(strict=True)
        shutil.copy2(reference, out / "reference.exe")
        save(out / "reference-identity.json", {"path": str(reference), "sha256": sha(reference),
             "qualification": "Historical executable; no exact-artifact field acceptance inferred"})

    def build(stage, root):
        manifest = str(root / "Cargo.toml")
        # Keep A/B Cargo artifacts disjoint; archive each exact executable.
        common = ["--manifest-path", manifest, "--target-dir", str(ROOT / ("target/e8-build-" + stage + "-r3"))]
        run(stage + "-build-tests", ["cargo", "test", "--lib", "--all-features", "--no-run",
            "--message-format=json", *common, "--config", "profile.test.opt-level=1",
            "--config", 'profile.test.package."*".opt-level=3',
            "--config", "profile.test.debug-assertions=true", "--config", "profile.test.overflow-checks=true"], 1800, 8192)
        test = archive_executable(stage + "-build-tests", "clean_ctx", stage + "-tests.exe")
        assert artifact_manifests[stage + "-build-tests"] == (root / "Cargo.toml").resolve()
        run(stage + "-registration", [str(test), "e8_", "--list"])
        expected_tests = set()
        for path in [root / "src/tests/ir/resolver_evidence_e8_capture.rs"] + ([] if stage == "a" else [
                root / "src/tests/ir/resolver_evidence_e8_parallel.rs", root / "src/tests/mcp/resolver_evidence_e8.rs"]):
            expected_tests.update(re.findall(r"fn (e8_[A-Za-z0-9_]+)\(", path.read_text(encoding="utf-8")))
        assert len(expected_tests) == (4 if stage == "a" else 13)
        listing = (out / (stage + "-registration") / "stdout.txt").read_text(encoding="utf-8")
        assert all("::" + name + ": test" in listing for name in expected_tests), "Required E8 tests missing from executable"
        run(stage + "-regressions", [str(test), "e8_a_" if stage == "a" else "e8_",
            "--test-threads=1", "--nocapture"])
        outcomes = (out / (stage + "-regressions") / "stdout.txt").read_text(encoding="utf-8")
        assert all("::" + name + " ..." in outcomes for name in expected_tests), "Missing E8 execution outcome"
        assert re.search(r"test result: ok\. \d+ passed; 0 failed; 0 ignored;", outcomes)
        for pattern in ["e6b_", "e6c_", "e7_r1_", "e7_r2_", "e7_r3_"]:
            run(stage + "-control-" + pattern, [str(test), pattern, "--test-threads=1"])
        run(stage + "-clippy", ["cargo", "clippy", "--lib", "--tests", "--all-features",
            *common, "--", "-D", "warnings"], 1200, 8192)
        run(stage + "-build-mcp", ["cargo", "build", "--bin", "clean-ctx", "--all-features",
            "--message-format=json", *common], 1800, 8192)
        binary = archive_executable(stage + "-build-mcp", "clean-ctx", stage + ".exe")
        assert artifact_manifests[stage + "-build-mcp"] == (root / "Cargo.toml").resolve()
        assert sources(stage_a) == frozen_a, "A source drift"
        save(out / (stage + "-identities.json"), {"source_manifest_sha256": sha(out / ("a-sources.json" if stage == "a" else "candidate-sources.json")),
            "test_executable_sha256": sha(test), "executable_sha256": sha(binary)})
        return binary

    artifact_manifests = {}

    def archive_executable(directory, name, destination):
        matches = []
        for line in (out / directory / "stdout.txt").read_text(encoding="utf-8").splitlines():
            try:
                item = json.loads(line)
            except ValueError:
                continue
            if item.get("reason") == "compiler-artifact" and item.get("executable") and item["target"]["name"] == name:
                matches.append(Path(item["executable"]))
                artifact_manifests[directory] = Path(item["manifest_path"]).resolve()
        assert len(matches) == 1, f"Exact executable identity required: {matches}"
        result = out / destination
        shutil.copy2(matches[0], result)
        return result

    run("file-sizes", ["pwsh", "-NoProfile", "-File", "scripts/check-file-sizes.ps1"], 60)
    run("utf8", ["pwsh", "-NoProfile", "-File", "scripts/check-utf8.ps1"], 60)
    a = out / "a.exe" if reused is not None else build("a", stage_a)
    fixture = reused / "a-reference-0/workspace" if reused is not None else None
    expected = expected_material if reused is not None else None
    fixture_digest = sha(reused / "a-reference-0/fixture-identities.json") if reused is not None else None
    measurements = retained.copy() if reused is not None else []

    def measure(label, binary, workers):
        nonlocal fixture, expected, fixture_digest
        directory = out / label
        command = ["python", "-X", "utf8", str(ROOT / "verification/ops-r1/e7-r2/measure_compact.py"),
            "--binary", str(binary), "--output", str(directory), "--workers", str(workers),
            "--retained-mib", "512", "--response-mib", "32"]
        if fixture is not None:
            command += ["--workspace-root", str(fixture)]
        run(label + "-watchdog", command)
        if fixture is None:
            fixture = directory / "workspace"
        values = material(directory)
        if expected is None:
            expected = values
        assert values == expected, f"Material evidence changed: {label}"
        digest = sha(directory / "fixture-identities.json")
        if fixture_digest is None:
            fixture_digest = digest
        assert digest == fixture_digest, "Fixture identity changed"
        results = json.loads((directory / "comparison.json").read_text(encoding="utf-8"))
        for row in results:
            assert row["execution"]["effective_limits"]["active_expensive_tasks"] == workers
            if label.startswith("b-"):
                window = row["stages"].get("capture_window")
                assert window is not None, "B binary did not expose its capture window"
                assert 1 <= window["active_peak"] <= workers
                assert window["snapshots_read"] == window["complete_scans"] == 1000
        measurements.append({"case": label, "workers": workers, "binary_sha256": sha(binary), "results": results})

    # Establish A before building/measuring B. Newly written local fixtures are
    # not OS-cold evidence. Historical reference has no per-call FS counters.
    if reused is None:
        for sample in range(options.samples):
            measure(f"a-reference-{sample}", out / "reference.exe", 1)
            measure(f"a-candidate-{sample}", a, 1)
    save(out / "e8-a-measurements.json", measurements.copy())
    b = build("b", ROOT)
    assert sha(a) != sha(b), "A and B executables must be independently attributable"
    assert sha(out / "a-tests.exe") != sha(out / "b-tests.exe"), "A/B test artifact collision"
    for sample in range(options.samples):
        for workers in [1, 2, 4, 8]:
            measure(f"b-workers-{workers}-{sample}", b, workers)
    save(out / "measurements.json", measurements)
    save(out / "result.json", {"status": "focused operator gates and local comparisons passed",
         "material_equivalence": True, "field": "not run", "CI": "not run",
         "baseline_filesystem_counts": "unavailable; frozen tracked capture control supplies before counts",
         "cold_OS_mechanism": "not reproduced by these fixtures"})
    print("Return target receipts for review. This is not field or CI acceptance.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "target/ops-r1/e8-20261204/operator-r3")
    parser.add_argument("--a-source", type=Path, default=ROOT / "target/ops-r1/e8-20261204/e8-a-r2/source")
    parser.add_argument("--baseline", type=Path, default=ROOT / "target/ops-r1/e7-r3-20261203/candidate.exe")
    parser.add_argument("--reuse-a-receipts", type=Path, help="Reuse verified A receipts; never reuse prior B evidence")
    parser.add_argument("--samples", type=int, choices=[1, 2, 3], default=3)
    main(parser.parse_args())
