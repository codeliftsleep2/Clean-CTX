"""Originating-machine E7-R3 invocation; one explicitly chosen case, no retries.

Reuses the established 60-second / 512-MiB aggregate Job Object field driver.
This verification wrapper never builds or modifies the accepted executable.
"""
import argparse
import copy
import importlib.util
import json
from pathlib import Path
import sys

EXPECTED = "9c4f4212cc263ddce428bfa5a3b87b98d78289c6b83668077b70cc8eb29e0055"
HERE = Path(__file__).resolve().parent


def load_driver():
    spec = importlib.util.spec_from_file_location("accepted_field_driver", HERE / "field_once.py")
    driver = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(driver)
    driver.EXPECTED = EXPECTED
    driver.__file__ = str(Path(__file__).resolve())
    return driver


def prepare(args, driver):
    original = driver.load(args.request_json)
    arguments = original["params"]["arguments"]
    assert arguments["contract_version"] == 2
    budget = arguments["budget"]
    assert budget["response_bytes"] > 4 * 1024 * 1024, "Use the previously successful larger allowance"
    workspace = Path(arguments["workspaceRoot"]).resolve(strict=True)
    output = args.output.resolve()
    assert not output.is_relative_to(workspace), "Receipts stay outside application sources"
    output.mkdir(parents=True, exist_ok=False)
    identities = {"original_request_sha256": driver.sha(args.request_json), "cases": {}}
    for case, representation in [("B", 2), ("C", 2)]:
        request = copy.deepcopy(original)
        item = request["params"]["arguments"]
        item["response_representation_version"] = representation
        if case == "C":
            item["budget"]["response_bytes"] = 4 * 1024 * 1024
            item["budget"]["finalization"]["response_bytes"] = 4 * 1024 * 1024
        path = output / f"request-{case}.json"
        driver.save(path, request)
        identities["cases"][case] = {"sha256": driver.sha(path), "budget": item["budget"]}
    driver.save(output / "preparation.json", identities)


def main():
    driver = load_driver()
    if len(sys.argv) > 1 and sys.argv[1] == "prepare":
        parser = argparse.ArgumentParser(description="Derive only B/C request differences; does not start MCP")
        parser.add_argument("--request-json", type=Path, required=True)
        parser.add_argument("--output", type=Path, required=True)
        prepare(parser.parse_args(sys.argv[2:]), driver)
        return
    # The existing driver invokes this script with --worker inside its Job Object.
    # Keep that transport and lifecycle implementation intact.
    try:
        driver.main()
    finally:
        if "--worker" not in sys.argv and "--output" in sys.argv:
            output = Path(sys.argv[sys.argv.index("--output") + 1])
            receipt_path = output / "receipt.json"
            if receipt_path.exists():
                receipt = driver.load(receipt_path)
                receipt["category"] = "E7-R3 accepted executable; one originating MCP request, not incident closure"
                driver.save(receipt_path, receipt)
            response_path = output / "actual-mcp/absent-discovery.response.json"
            if response_path.exists():
                response = driver.load(response_path)
                structured = response.get("result", {}).get("structuredContent")
                driver.save(output / "response-summary.json", {
                    "error": response.get("error"),
                    "structured_compact_utf8_bytes": None if structured is None else len(
                        json.dumps(structured, ensure_ascii=False, separators=(",", ":")).encode("utf-8")),
                    "representation_version": None if structured is None else structured.get("representation_version", 1),
                    "note": "Full response, stage diagnostics and qualification evidence remain on originating machine",
                })


if __name__ == "__main__":
    main()
