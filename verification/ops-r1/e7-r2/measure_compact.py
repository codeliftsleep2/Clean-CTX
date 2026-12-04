"""Four bounded local MCP comparisons, not originating-workspace acceptance.

Run through the existing external Job Object/watchdog helper, never directly.
One 1,000-source / ~17 MB fixture; fresh MCP process per representation/allowance.
"""
import argparse
import copy
import importlib.util
import json
import threading
import queue
import time
from pathlib import Path

import jsonschema

ROOT = Path(__file__).resolve().parents[3]


def module(name, relative):
    spec = importlib.util.spec_from_file_location(name, ROOT / relative)
    value = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(value)
    return value


def main(binary, output, workspace_root=None, retained_mib=512, response_mib=(4, 32), allow_retention_refusal=False, workers=1):
    client = module("e6c_client", "verification/ops-r1/e6c/stdio.py")
    output.mkdir(exist_ok=False)
    root = workspace_root or output / "workspace"
    text = "export const unsupported={...other};/*" + " " * 17000 + "*/"
    if workspace_root is None:
        root.mkdir()
        for n in range(1000):
            client.write(root, f"feature{n:04}_{'x'*64}/source.ts", text)
        client.write(root, "node_modules/@types/node/index.d.ts", "declare class Broken {")
    else:
        assert root.is_dir() and len(list(root.glob("feature*/source.ts"))) == 1000
    budget = copy.deepcopy(client.BUDGET)
    budget.update(elapsed_ms=45000, source_bytes=32 << 20, support_bytes=2 << 20,
                  retained_bytes=retained_mib << 20, active_expensive_tasks=workers,
                  traversal_units=2000000, traversal_edges=200000,
                  validation_bytes=64 << 20, validation_checks=200000)
    budget["finalization"].update(elapsed_ms=10000, validation_bytes=32 << 20,
                                  validation_checks=100000)
    schemas = ROOT / "verification/ops-r1/e7-r2/schemas"
    response_schema = json.loads((schemas / "response.schema.json").read_text())
    class Replies(queue.Queue):
        def get(self, block=True, timeout=None):
            return super().get(block=block, timeout=50)
    results = []
    comparable = {}
    private_module = module("field_memory", "verification/ops-r1/e7-r2/field_once.py")
    for allowance in [mib << 20 for mib in response_mib]:
        ceiling = copy.deepcopy(budget)
        ceiling["response_bytes"] = allowance
        ceiling["finalization"]["response_bytes"] = allowance
        for representation in [1, 2]:
            label = f"response-{allowance}-representation-{representation}"
            connection = client.Client(binary, output / label, True, ceiling)
            connection.responses = Replies()
            private, release_private = private_module.private_reader(connection.process.pid)
            private_samples = []
            private_stop = threading.Event()
            def sample_private():
                while not private_stop.wait(0.01):
                    try:
                        private_samples.append({"time": time.perf_counter(), "private_committed_bytes": private()})
                    except OSError:
                        break
            private_thread = threading.Thread(target=sample_private, daemon=True)
            private_thread.start()
            try:
                connection.rpc("initialize", dict(protocolVersion="2025-11-25", capabilities={},
                    clientInfo={"name": "MaxHeadRoom-E7R2-local", "version": "1"}), "initialize")
                connection.send("notifications/initialized", {}, "initialized", True)
                tools = connection.rpc("tools/list", {}, "tools-list")["result"]["tools"]
                tool = next(t for t in tools if t["name"] == "workspace_query")
                args = dict(workspaceRoot=str(root), type="resolver_registrations", contract_version=2,
                            direction="forward", selector_basis="route_literal", route_path="absent",
                            budget=copy.deepcopy(ceiling), response_representation_version=representation)
                jsonschema.validate(args, tool["inputSchema"])
                answer = connection.rpc("tools/call", {"name": "workspace_query", "arguments": args}, label)
                record = dict(case=label, response_allowance=allowance,
                              representation=representation, error=answer.get("error"))
                if "result" in answer:
                    value = answer["result"]["structuredContent"]
                    assert value["execution"]["effective_limits"]["active_expensive_tasks"] == workers, "Experimental worker limit was not effective"
                    jsonschema.validate(value, response_schema)
                    jsonschema.validate(value, tool["outputSchema"])
                    model = answer["result"]["content"][0]["text"]
                    assert json.loads(model) == value
                    record.update(structured_bytes=len(json.dumps(value, ensure_ascii=False,
                                      separators=(",", ":")).encode("utf-8")),
                                  model_text_bytes=len(model.encode("utf-8")),
                                  matching=value["matching_records"], conclusion=value["search_conclusion"],
                                  response_completeness=value["response_completeness"],
                                  progress=value["examined_scope"].get("discovery_progress"),
                                  inventory_state=value["coverage"]["inventory"]["state"],
                                  written_state=value["coverage"]["supported_written_source"]["state"],
                                  execution=value["execution"])
                    if allowance == 32 << 20:
                        comparable[representation] = value
                    assert value["search_conclusion"]["state"] == "not_observed_unknown"
                    if representation == 2:
                        assert value["examined_scope"]["discovery_progress"]["eligible_source_paths_discovered"] == 1000
                else:
                    assert (representation == 1 and allowance == 4 << 20) or allow_retention_refusal, answer
                    assert answer["error"]["code"] == -32004
                    if allow_retention_refusal and allowance != 4 << 20:
                        assert "RetainedBytes" in answer["error"]["message"], answer
                receipt = connection.receipts[-1]
                window = [s["working_set_bytes"] for s in connection.samples if receipt["started_seconds"] <= s["time"] <= receipt["ended_seconds"]] if connection.samples and "time" in connection.samples[0] else []
                record.update(wire_bytes=receipt["wire_bytes"], roundtrip_us=receipt["roundtrip_us"], query_window_peak_working_set=max(window,default=None))
            finally:
                connection.close()
                private_stop.set()
                private_thread.join(timeout=1)
                release_private()
                client.save(output / label / "private-commit.json", private_samples)
            record["sampled_mcp_peak_private_commit"] = max((x["private_committed_bytes"] for x in private_samples), default=0)
            record["sampled_mcp_peak_working_set"] = max(
                (s["working_set_bytes"] for s in connection.samples), default=0)
            diagnostics = (output / label / "stderr.txt").read_text(encoding="utf-8")
            for line in diagnostics.splitlines():
                if line.startswith("[resolver-evidence-v2] transport_framing_reservation="):
                    record["transport_reservations"] = {
                        key: int(value) for key, value in
                        (part.split("=", 1) for part in line.split()[1:])
                    }
                if line.startswith("[resolver-evidence-v2] wire_bytes="):
                    record["transport_buffers"] = {
                        key: int(value) for key, value in
                        (part.split("=", 1) for part in line.split()[1:])
                    }
                if line.startswith("[resolver-evidence-v2] stages="):
                    record["stages"] = json.loads(line.split("stages=", 1)[1])["costs"]
                if line.startswith("[resolver-evidence-v2] counts="):
                    counts = json.loads(line.split("counts=", 1)[1])["counts"]
                    record["counts"] = counts
                    assert counts["program_attempts"] == counts["automatic_type_calls"] == counts["dependency_parses"] == 0
            results.append(record)
    for field in ["observations", "interpretations", "direct_evidence", "obligations", "failures", "matching_records"] if len(comparable) == 2 else []:
        assert comparable[1][field] == comparable[2][field], field
    for domain in ["inventory", "supported_written_source", "angular", "workspace"] if len(comparable) == 2 else []:
        assert comparable[1]["coverage"][domain]["state"] == comparable[2]["coverage"][domain]["state"]
        assert comparable[1]["coverage"][domain]["omissions"] == comparable[2]["coverage"][domain]["omissions"]
    client.save(output / "comparison.json", results)
    client.save(output / "fixture-identities.json", [dict(path=str(p.relative_to(root)), sha256=client.sha(p))
                                                   for p in sorted(root.rglob("*")) if p.is_file()])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--workspace-root", type=Path)
    parser.add_argument("--retained-mib", type=int, default=512)
    parser.add_argument("--response-mib", type=int, nargs="+", default=[4, 32])
    parser.add_argument("--allow-retention-refusal", action="store_true")
    parser.add_argument("--workers", type=int, choices=[1, 2, 4, 8], default=1)
    options = parser.parse_args()
    main(options.binary.resolve(strict=True), options.output.resolve(),
         options.workspace_root.resolve(strict=True) if options.workspace_root else None,
         options.retained_mib, options.response_mib, options.allow_retention_refusal, options.workers)
