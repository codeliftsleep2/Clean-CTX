"""Compare matched HTTP publication evidence across adjacent phases."""

import argparse
import json
import re
from pathlib import Path


def read(directory, name):
    return json.loads((directory / name).read_text(encoding="utf-8"))


def compare(baseline, candidate, baseline_sha256, candidate_sha256, candidate_phase="phase-d"):
    before_key, after_key = ("phase_d", "phase_e") if candidate_phase == "phase-e" else ("phase_c", "phase_d")
    binaries = []
    for directory in (baseline, candidate):
        if read(directory, "receipt.json") != {"publication": "pass"}:
            raise ValueError(f"{directory}: expected a successful publication-only receipt")
        binaries.append(read(directory, "binary.json"))

    for record, expected_hash in zip(binaries, (baseline_sha256, candidate_sha256), strict=True):
        if not re.fullmatch(r"[0-9a-fA-F]{64}", expected_hash):
            raise ValueError("Expected a complete SHA-256 from the corresponding build receipt")
        if record["sha256"] != expected_hash.lower():
            raise ValueError(f"{record['path']}: executable SHA-256 differs from the pinned build")
    if binaries[0]["sha256"] == binaries[1]["sha256"]:
        raise ValueError("The baseline and candidate receipts identify the same executable")

    inputs = read(baseline, "publication-inputs.json")
    if not inputs or inputs != read(candidate, "publication-inputs.json"):
        raise ValueError("Publication input manifests differ")

    left = read(baseline, "published.json")
    right = read(candidate, "published.json")
    for key in ("snapshot", "subscriptions"):
        if not left.get(key) or left[key] != right.get(key):
            raise ValueError(f"Published {key} differ")

    left_samples = read(baseline, "publication-timings.json")
    right_samples = read(candidate, "publication-timings.json")
    expected = (
        ("catalog-v1", "initialize_install_and_activate"),
        ("publish", "initialize"),
        ("publish", "provide_code_context"),
        ("publish", "provide_code_context"),
    )
    for samples in (left_samples, right_samples):
        if tuple((row["session"], row["operation"]) for row in samples) != expected:
            raise ValueError("Unexpected publication measurement sequence")

    measurements = {}
    for label, before, after in zip(
        ("catalog_setup", "initialize", "endpoint_context", "caller_context"),
        left_samples, right_samples, strict=True,
    ):
        for row in (before, after):
            if type(row.get("duration_ns")) is not int or row["duration_ns"] <= 0:
                raise ValueError(f"{label}: invalid elapsed time")
        measurements[label] = {before_key: before, after_key: after}

    result = {
        before_key: {"directory": str(baseline), **binaries[0]},
        after_key: {"directory": str(candidate), **binaries[1]},
        "matched_inputs": len(inputs),
        "matched_subscriptions": len(left["subscriptions"]),
        "measurements": measurements,
    }
    if candidate_phase == "phase-e":
        work = {
            label: read(directory, "publication-work.json")
            for label, directory in ((before_key, baseline), (after_key, candidate))
        }
        if not all(work.values()):
            raise ValueError("Phase E comparison requires composition work observations from both runs")
        result["composition_work"] = work
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--baseline-sha256", "--phase-c-sha256", required=True)
    parser.add_argument("--candidate-sha256", "--phase-d-sha256", required=True)
    parser.add_argument("--candidate-phase", choices=("phase-d", "phase-e"), default="phase-d")
    args = parser.parse_args()
    print(json.dumps(compare(
        args.baseline, args.candidate, args.baseline_sha256, args.candidate_sha256, args.candidate_phase,
    ), indent=2))
