"""Operator-only production stdio check using a prepared Issue #192 fixture."""

import argparse
from copy import deepcopy
import hashlib
from uuid import uuid4
import json
import os
from pathlib import Path
import queue
import sqlite3
import subprocess
import threading
import time
from contextlib import contextmanager


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8"))


def save(path, value):
    path.write_text(json.dumps(value, indent=2), encoding="utf-8")


def file_sha256(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def sample_private_commit(process):
    """Read Windows process-wide private commit at a response boundary."""
    if os.name != "nt":
        return None
    import ctypes
    from ctypes import wintypes

    class Counters(ctypes.Structure):
        _fields_ = [("size", wintypes.DWORD), ("faults", wintypes.DWORD)] + [
            (name, ctypes.c_size_t) for name in (
                "peak_working_set", "working_set", "peak_paged", "paged",
                "peak_nonpaged", "nonpaged", "pagefile", "peak_pagefile", "private_usage",
            )
        ]

    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    psapi = ctypes.WinDLL("psapi", use_last_error=True)
    kernel.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
    kernel.OpenProcess.restype = wintypes.HANDLE
    kernel.CloseHandle.argtypes = [wintypes.HANDLE]
    psapi.GetProcessMemoryInfo.argtypes = [
        wintypes.HANDLE, ctypes.POINTER(Counters), wintypes.DWORD,
    ]
    handle = kernel.OpenProcess(0x1000 | 0x10, False, process.pid)
    if not handle:
        return None
    try:
        counters = Counters(size=ctypes.sizeof(Counters))
        if psapi.GetProcessMemoryInfo(handle, ctypes.byref(counters), counters.size):
            return counters.private_usage
        return None
    finally:
        kernel.CloseHandle(handle)


@contextmanager
def session(binary, launch, env, output, label, timings=None):
    files = output / label
    files.mkdir()
    with (files / "stderr.txt").open("wb") as stderr:
        session_env = dict(env, CLEAN_CTX_STARTUP_TRACE_FILE=str(files / "startup.jsonl"))
        launched_at = time.perf_counter_ns()
        process = subprocess.Popen(
            [str(binary)], cwd=launch, env=session_env, stdin=subprocess.PIPE,
            stdout=subprocess.PIPE, stderr=stderr,
        )
        lines = queue.Queue()

        def receive():
            for line in process.stdout:
                lines.put(line)
            lines.put(None)

        threading.Thread(target=receive, daemon=True).start()
        sequence = 0

        def send(method, params, notification=False, expected_reason=None):
            nonlocal sequence
            sequence += 1
            request = {"jsonrpc": "2.0", "method": method, "params": params}
            if not notification:
                request["id"] = sequence
            save(files / f"{sequence}.request.json", request)
            sent_at = time.perf_counter_ns()
            process.stdin.write(json.dumps(request).encode("utf-8") + b"\n")
            process.stdin.flush()
            if notification:
                return None
            timeout = 120 if method == "initialize" else int(
                env.get("CLEAN_CTX_ISSUE_192_REQUEST_TIMEOUT_SECONDS", "40")
            )
            deadline = time.monotonic() + timeout
            while True:
                try:
                    line = lines.get(timeout=max(0, deadline - time.monotonic()))
                except queue.Empty as error:
                    raise RuntimeError(
                        f"{label}: {method} did not respond within {timeout}s; see {files}"
                    ) from error
                if line is None:
                    raise RuntimeError(f"{label}: server closed stdout")
                response = json.loads(line)
                if response.get("id") == sequence:
                    if timings is not None:
                        received_at = time.perf_counter_ns()
                        timings.append({
                            "session": label,
                            "operation": params.get("name", method),
                            "duration_ns": received_at - sent_at,
                            "process_private_commit_bytes": sample_private_commit(process),
                            **({"launch_to_response_ns": received_at - launched_at}
                               if method == "initialize" else {}),
                        })
                    save(files / f"{sequence}.response.json", response)
                    if expected_reason is not None:
                        error = response.get("error", {})
                        if error.get("data", {}).get("reason") != expected_reason:
                            raise RuntimeError(f"{label}: expected {expected_reason} for request {sequence}")
                        return error
                    if "error" in response or response.get("result", {}).get("isError"):
                        raise RuntimeError(f"{label}: request {sequence} failed")
                    return response["result"]

        failed = False
        try:
            send("initialize", {
                "protocolVersion": "2024-11-05", "capabilities": {},
                "clientInfo": {"name": "issue-192-http-lifecycle", "version": "1"},
            })
            send("notifications/initialized", {}, notification=True)
            yield lambda name, arguments, expected_reason=None: send("tools/call", {
                "name": name, "arguments": arguments,
            }, expected_reason=expected_reason)
        except BaseException:
            failed = True
            raise
        finally:
            shutdown = "normal"
            try:
                process.stdin.close()
            except BrokenPipeError:
                pass
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                shutdown = "killed"
                process.kill()
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    shutdown = "kill still pending"
            finally:
                if process.poll() is not None:
                    process.stdout.close()
                save(files / "process.json", {
                    "pid": process.pid, "shutdown": shutdown, "exit_code": process.returncode,
                })
            if not failed and (shutdown != "normal" or process.returncode):
                raise RuntimeError(f"{label}: server shutdown {shutdown}, exit {process.returncode}")


def checkpoint(database, owner, *, before_relationship_publication=False):
    with sqlite3.connect(database.as_uri() + "?mode=ro", uri=True) as connection:
        result = connection.execute(
            """
            SELECT s.context_id, s.semantic_version, s.edges_json
            FROM contexts c JOIN semantic_edge_snapshots s ON c.id = s.context_id
            WHERE lower(c.file_path) = lower(?) AND c.source_hash = s.source_hash
            ORDER BY c.updated_at DESC, s.semantic_version DESC LIMIT 1
            """,
            (str(owner),),
        ).fetchone()
        if result is None:
            return None
        context, version, encoded = result
        if before_relationship_publication and connection.execute(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?",
            ("semantic_partition_subscriptions",),
        ).fetchone() is None:
            return {"snapshot": json.loads(encoded), "subscriptions": []}
        subscriptions = connection.execute(
            """
            SELECT partition_key, revision FROM semantic_partition_subscriptions
            WHERE context_id = ? AND semantic_version = ? ORDER BY partition_key
            """,
            (context, version),
        ).fetchall()
    return {"snapshot": json.loads(encoded), "subscriptions": subscriptions}


def trace_events(output, label):
    for line in (output / label / "stderr.txt").read_text(encoding="utf-8").splitlines():
        if line.startswith("{"):
            yield json.loads(line).get("fields", {})


def commit_count(output, label, owner):
    return sum(
        event.get("message") == "Protected HTTP observations committed"
        and event.get("committed", 0) > 0
        and Path(event["owner"]) == owner
        for event in trace_events(output, label)
    )


def committed(output, label, owner):
    return commit_count(output, label, owner) > 0


def verify_knowledge_release(binary, launch, env, output, profile, enrollment,
                             database, caller, endpoint, source, published, unrelated, timings):
    """Activate a changed consumer rule and compare historical and fresh publication."""
    revised = read_json(output.parent / "fixture-angular.json")
    revised["revision"] += 1
    revised["rules"][0]["id"] = "orders-read-v2"
    equivalent = deepcopy(revised["rules"][0])
    equivalent["id"] = "orders-read-equivalent"
    irrelevant = deepcopy(revised["rules"][0])
    irrelevant.update(id="unrelated-api", export="HttpClient.unrelated")
    revised["rules"].extend([equivalent, irrelevant])
    package = output / "fixture-angular-v2.json"
    save(package, revised)
    new_revision = {"namespace": revised["namespace"], "revision": revised["revision"]}
    enrollment["expected_epoch"] += 1
    enrollment["expected_packages"] = [
        new_revision if item["namespace"] == revised["namespace"] else item
        for item in enrollment["expected_packages"]
    ]
    enrollment["approved"].append({
        "revision": new_revision,
        "sha256": list(hashlib.sha256(package.read_bytes()).digest()),
    })
    ticket = output / "catalog-ticket"
    ticket.write_text("1\n", encoding="utf-8")
    live_env = dict(env, CLEAN_CTX_SEMANTIC_SHADOW_RELOAD_TICKET=str(ticket))
    with session(binary, launch, live_env, output, "live-reload", timings) as call:
        call("restore_context", source(caller))
        if commit_count(output, "live-reload", caller) != 1:
            raise RuntimeError("The live reader did not establish the original relationship")
        save(profile, enrollment)
        with (output / "catalog-v2.txt").open("wb") as log:
            started_at = time.perf_counter_ns()
            subprocess.run(
                [str(binary), "semantic-shadow-catalog", "--profile", str(profile), "--package", str(package)],
                cwd=launch, env=env, stdout=log, stderr=subprocess.STDOUT, timeout=40, check=True,
            )
            timings.append({
                "session": "catalog-v2", "operation": "install_and_activate",
                "duration_ns": time.perf_counter_ns() - started_at,
            })
        next_ticket = ticket.with_suffix(".next")
        next_ticket.write_text("2\n", encoding="utf-8")
        next_ticket.replace(ticket)
        call("restore_context", source(caller))
    if not any(
        event.get("message") == "HTTP hydration batch shadow comparison"
        and event.get("catalog_epoch") == enrollment["expected_epoch"]
        and event.get("outcome") == "CapturedDeploymentMatch"
        for event in trace_events(output, "live-reload")
    ):
        raise RuntimeError("The live reader did not evaluate the changed catalog against current evidence")
    if commit_count(output, "live-reload", caller) != 1 or checkpoint(database, caller) != published:
        raise RuntimeError("The new release adopted obsolete live provenance or rewrote history")
    with session(binary, launch, env, output, "publish-v2", timings) as call:
        call("provide_code_context", dict(source(endpoint), fidelity="high"))
        call("provide_code_context", dict(source(caller), fidelity="high"))
    replacement = checkpoint(database, caller)
    save(output / "published-v2.json", replacement)
    if replacement is None or not committed(output, "publish-v2", caller):
        raise RuntimeError("The second knowledge release did not publish")
    observation, = replacement["snapshot"]["http_observations"]
    origins = observation["observation"]["consumer_claim"]["origins"]
    if {(origin["revision"], origin["rule"]) for origin in origins} != {
        (revised["revision"], "orders-read-v2"),
        (revised["revision"], "orders-read-equivalent"),
    }:
        raise RuntimeError("The second release did not publish its own provenance")
    work_fields = (
        "literal_selections", "literal_decodes", "invocation_slots", "comparisons",
        "manifest_checks", "reference_checks", "indexes_built",
    )

    def composition_work(label, epoch):
        return [
            {field: event[field] for field in work_fields}
            for event in trace_events(output, label)
            if event.get("message") == "HTTP composition work"
            and event.get("catalog_epoch") == epoch
        ]

    epoch = enrollment["expected_epoch"]
    baseline = composition_work("publish", epoch - 1)
    updated = composition_work("publish-v2", epoch)
    save(output / "knowledge-release-work.json", {"baseline": baseline, "updated": updated})
    if len(baseline) != 1 or baseline != updated:
        raise RuntimeError(f"Equivalent and irrelevant rules changed HTTP work: {baseline!r} -> {updated!r}")
    expected = {
        "literal_selections": 1, "literal_decodes": 0, "invocation_slots": 1,
        "comparisons": 1, "manifest_checks": 1, "indexes_built": 1,
    }
    if any(baseline[0][field] != count for field, count in expected.items()) or baseline[0]["reference_checks"] == 0:
        raise RuntimeError(f"Unexpected baseline HTTP work: {baseline!r}")
    if replacement["subscriptions"] != published["subscriptions"] or checkpoint(database, endpoint) != unrelated:
        raise RuntimeError("Knowledge activation altered compatible partitions or unrelated state")

    # A fresh caller publication against an admitted revision with the
    # applicable rule removed must retire only that relationship.
    revised["revision"] += 1
    revised["rules"] = [irrelevant]
    retired_package = output / "fixture-angular-v3.json"
    save(retired_package, revised)
    retired_revision = {"namespace": revised["namespace"], "revision": revised["revision"]}
    enrollment["expected_epoch"] += 1
    enrollment["expected_packages"] = [
        retired_revision if item["namespace"] == revised["namespace"] else item
        for item in enrollment["expected_packages"]
    ]
    enrollment["approved"].append({
        "revision": retired_revision,
        "sha256": list(hashlib.sha256(retired_package.read_bytes()).digest()),
    })
    save(profile, enrollment)
    with (output / "catalog-v3.txt").open("wb") as log:
        started_at = time.perf_counter_ns()
        subprocess.run(
            [str(binary), "semantic-shadow-catalog", "--profile", str(profile), "--package", str(retired_package)],
            cwd=launch, env=env, stdout=log, stderr=subprocess.STDOUT, timeout=40, check=True,
        )
        timings.append({
            "session": "catalog-v3", "operation": "install_and_activate",
            "duration_ns": time.perf_counter_ns() - started_at,
        })
    with session(binary, launch, env, output, "retire-rule", timings) as call:
        call("provide_code_context", dict(source(endpoint), fidelity="high"))
        call("provide_code_context", dict(source(caller), fidelity="high"))
    retired = checkpoint(database, caller)
    save(output / "retired-rule-checkpoint.json", retired)
    retirement = {
        "catalog_epoch": enrollment["expected_epoch"],
        "caller_checkpoint_present": retired is not None,
        "remaining_http_observations": (
            len(retired["snapshot"].get("http_observations", [])) if retired is not None else None
        ),
        "remaining_reverse_subscriptions": len(retired["subscriptions"]) if retired is not None else None,
        "unrelated_checkpoint_preserved": checkpoint(database, endpoint) == unrelated,
        "prior_observation_and_subscriptions_retained": (
            retired is not None
            and retired["snapshot"].get("http_observations") == replacement["snapshot"].get("http_observations")
            and retired["subscriptions"] == replacement["subscriptions"]
        ),
    }
    retirement["passed"] = (
        retirement["caller_checkpoint_present"]
        and retirement["remaining_http_observations"] == 0
        and retirement["remaining_reverse_subscriptions"] == 0
        and retirement["unrelated_checkpoint_preserved"]
    )
    save(output / "catalog-retirement-result.json", retirement)
    if not retirement["passed"]:
        raise RuntimeError("Removing a rule must retire its HTTP observation and preserve both owners")

    identity = file_sha256(binary)
    if identity != read_json(output / "binary.json")["sha256"]:
        raise RuntimeError("Clean-CTX executable changed during knowledge activation")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--binary-sha256")
    parser.add_argument("--fixture", type=Path, required=True)
    parser.add_argument("--owner-profile", type=Path, required=True)
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--knowledge-release", action="store_true")
    modes.add_argument("--clr-producer-release", action="store_true")
    modes.add_argument("--clr-verb-parity", action="store_true")
    modes.add_argument("--clr-catalog-attribute", dest="clr_producer_release",
                       action="store_const", const="catalog-attribute")
    modes.add_argument("--measure-publication", choices=("phase-c", "phase-d", "phase-e"))
    parser.add_argument("--publication-run-id")
    parser.add_argument("--verify-clr-bases", action="store_true",
                        help="Verify qualified compiler base receipts from the standard CLR fixture")
    modes.add_argument("--jvm-inventory", type=Path,
                       help="Disposable, enrolled JVM service inventory to stale during restore")
    args = parser.parse_args()
    if args.verify_clr_bases and args.clr_producer_release is not True:
        parser.error("--verify-clr-bases requires --clr-producer-release")
    if args.publication_run_id and (
        not args.measure_publication
        or len(args.publication_run_id) != 32
        or any(char not in "0123456789abcdef" for char in args.publication_run_id)
    ):
        parser.error("--publication-run-id requires --measure-publication and a lowercase UUID hex value")
    binary = args.binary.resolve(strict=True)
    owner_profile = args.owner_profile.resolve(strict=True)
    fixture = args.fixture.resolve(strict=True)
    profile = fixture / "semantic-shadow.json"
    enrollment = read_json(profile)
    root = Path(enrollment["workspace"]).resolve(strict=True)
    if not fixture.is_relative_to(root / "target"):
        raise RuntimeError("The fixture must be under the repository target directory")
    binding, = enrollment["http_bindings"]
    caller = Path(binding["consumer"]["source"]).resolve(strict=True)
    endpoint = Path(binding["destination"]["source"]).resolve(strict=True)
    peers = []
    if args.jvm_inventory:
        deployment = args.jvm_inventory.resolve(strict=True)
        if not deployment.is_relative_to(fixture):
            raise RuntimeError("The JVM inventory must be a disposable file inside the fixture")
        inventory = read_json(deployment)
        if inventory["service"] != binding["service"]:
            raise RuntimeError("JVM service inventory does not cover the enrolled binding")
        captures = enrollment["java_capture"]
        if not isinstance(captures, list) or len(captures) < 2 or any(
            Path(read_json(Path(capture["deployment"]["path"]))["inventory"]["observation"]["file_path"])
            .resolve(strict=True) != deployment for capture in captures
        ):
            raise RuntimeError("Every JVM capture must enroll the same service inventory")
        build = read_json(Path(inventory["build_observation"]["file_path"]))
        sources = {Path(row["file_path"]).resolve(strict=True) for row in build["sources"]}
        if endpoint not in sources or len(sources) < 2 or any(
            not path.is_relative_to(fixture) for path in sources
        ):
            raise RuntimeError("Expected a disposable multi-source JVM target including the endpoint")
        peers = sorted(sources - {endpoint})
        # Workspace hydration selects source owners by the queried written
        # name. A fixture peer must participate in that same acquisition.
        missing_peers = [path.name for path in peers if endpoint.stem not in path.read_text(encoding="utf-8")]
        if missing_peers:
            raise RuntimeError(f"JVM fixture peers lack the queried type reference: {', '.join(missing_peers)}")
    else:
        deployment = Path(enrollment["evaluated_references"]["deployment"]["path"]).resolve(strict=True)
    if (not args.jvm_inventory and deployment != fixture / "deployment.json") or caller.parent != fixture / "client":
        raise RuntimeError("Expected disposable fixture client and runtime evidence")
    output = fixture / ("jvm-lifecycle" if args.jvm_inventory else args.measure_publication or "lifecycle")
    if args.publication_run_id:
        output = fixture / f"{output.name}-{args.publication_run_id}"
    elif (args.jvm_inventory or args.measure_publication) and output.exists():
        output = fixture / f"{output.name}-{uuid4().hex}"
    if args.clr_producer_release:
        output = fixture / f"clr-producer-release-{uuid4().hex}"
    if args.clr_verb_parity:
        output = fixture / f"clr-verb-parity-{uuid4().hex}"
    new_attribute = args.clr_producer_release == "catalog-attribute"
    output.mkdir()
    if args.jvm_inventory or args.clr_producer_release or args.clr_verb_parity:
        enrollment["database"] = str(output / "catalog.sqlite")
        if new_attribute or args.clr_verb_parity:
            properties = read_json(Path(enrollment["evaluated_references"]["path"]))["Properties"]
            enrollment["mvc_actions"] = {
                "project": binding["project"],
                "domain_revision": binding["domain_revision"],
                "target_framework": properties["TargetFramework"],
                "configuration": properties.get("Configuration") or None,
                "runtime_identifier": properties.get("RuntimeIdentifier") or None,
                "owners": [binding["destination"]["source"]],
            }
        profile = output / "semantic-shadow.json"
        save(profile, enrollment)
    receipt = output / "receipt.json"
    checks = dict.fromkeys((
        "publication", "cold_restore", "stale_runtime_refusal",
        "owner_retirement", "unrelated_checkpoint_preservation",
    ), "pending")
    if args.jvm_inventory:
        checks["changed_source_membership_refusal"] = "pending"
        checks["empty_partition_subscription"] = "pending"
        checks["missing_peer_capture_refusal"] = "pending"
    if new_attribute:
        checks["catalog_attribute_absent_before_activation"] = "pending"
        checks["catalog_attribute_published_after_activation"] = "pending"
        checks["enrolled_mvc_action_projection"] = "pending"
        endpoint_package = fixture / "fixture-aspnet.json"
        endpoint_revision = read_json(endpoint_package)
        if [rule["export"] for rule in endpoint_revision["rules"]] != [
            "CleanCtx.Fixture.CatalogGetAttribute"
        ]:
            raise RuntimeError("Expected the separately packaged CLR attribute fixture")
        enrollment["expected_packages"] = [
            revision for revision in enrollment["expected_packages"]
            if revision["namespace"] != "fixture-aspnet"
        ]
        save(profile, enrollment)
    fixed_inputs = {}
    if args.knowledge_release or new_attribute:
        references = enrollment["evaluated_references"]
        fixed_paths = [
            caller, endpoint, deployment, owner_profile,
            *(Path(references[key]["path"]) for key in ("symbols", "compiled_image")),
            Path(references["path"]),
            *(Path(item["file_path"]) for item in references.get("build_inputs", [])),
            *(fixture / (item["namespace"] + ".json") for item in enrollment["expected_packages"]),
            *(caller.parent / relative for relative in (
                "tsconfig.json", "node_modules/@angular/common/package.json",
                "node_modules/@angular/common/http.d.ts", "node_modules/@angular/core/package.json",
                "node_modules/@angular/core/index.d.ts",
            )),
        ]
        if new_attribute:
            fixed_paths.append(endpoint_package)
        else:
            fixed_paths.append(profile)
        fixed_inputs = {str(path): file_sha256(path) for path in dict.fromkeys(fixed_paths)}
        save(output / "knowledge-release-inputs.json", fixed_inputs)
    if args.measure_publication:
        checks = {"publication": "pending"}
        matched_inputs = [
            caller, endpoint, deployment, owner_profile, profile,
            *(caller.parent / relative for relative in (
                "tsconfig.json",
                "node_modules/@angular/common/package.json",
                "node_modules/@angular/common/http.d.ts",
                "node_modules/@angular/core/package.json",
                "node_modules/@angular/core/index.d.ts",
            )),
            *(fixture / (revision["namespace"] + ".json")
              for revision in enrollment["expected_packages"]),
            *(Path(pin["path"]) for pin in (
                enrollment["evaluated_references"],
                enrollment["evaluated_references"]["symbols"],
                enrollment["evaluated_references"]["compiled_image"],
            )),
        ]
        matched_hashes = {str(path): file_sha256(path) for path in matched_inputs}
        save(output / "publication-inputs.json", matched_hashes)
        enrollment["database"] = str(output / "catalog.sqlite")
        profile = output / "semantic-shadow.json"
        save(profile, enrollment)
    save(receipt, checks)
    print(f"Lifecycle receipt: {receipt}", flush=True)
    if args.knowledge_release:
        checks["same_executable_knowledge_release"] = "pending"
        # Both publication samples use the capacity needed by the revised plan.
        enrollment["max_candidates_per_key"] = max(2, enrollment["max_candidates_per_key"])
        profile = output / "semantic-shadow.json"
        save(profile, enrollment)
        save(receipt, checks)
    launch = output / "launch"
    launch.mkdir()
    database = launch / "contexts.sqlite"
    fixture_sources_only = (
        args.jvm_inventory or args.clr_producer_release
        or args.knowledge_release or args.measure_publication or args.clr_verb_parity
    )
    launch_config = {
        "additional_roots": (
            [str(endpoint.parent), str(caller.parent)]
            if fixture_sources_only
            else [str(root)]
        ),
        "cbm": {"enabled": False, "auto_launch": False},
        "proxy": {"auto_start": False},
        "cache": {"enabled": False},
        "persistence": {"enabled": True, "auto_save": True, "db_path": str(database)},
    }
    save(launch / ".clean-ctx.json", launch_config)
    env = dict(os.environ, CLEAN_CTX_PROJECT_ROOT=str(launch),
               CLEAN_CTX_PCG_DOCUMENT_PROFILE=str(owner_profile),
               CLEAN_CTX_SEMANTIC_SHADOW_PROFILE=str(profile),
               CLEAN_CTX_LOG_FILTER="warn,clean_ctx::semantic_http=trace", CLEAN_CTX_LOG_FORMAT="json")
    env.pop("CLEAN_CTX_SEMANTIC_SHADOW_RELOAD_TICKET", None)
    if args.verify_clr_bases:
        env["CLEAN_CTX_LOG_FILTER"] += ",clean_ctx::semantic_clr_bases=trace"
    binary_hash = file_sha256(binary)
    if args.binary_sha256 and binary_hash != args.binary_sha256.lower():
        raise RuntimeError("Clean-CTX executable differs from the focused build receipt")
    save(output / "binary.json", {"path": str(binary), "sha256": binary_hash})
    cli = [str(binary), "semantic-shadow-catalog", "--initialize", "--profile", str(profile)]
    for revision in enrollment["expected_packages"]:
        cli.extend(["--package", str(fixture / (revision["namespace"] + ".json"))])
    timings = [] if (
        args.knowledge_release or args.measure_publication or args.jvm_inventory or new_attribute
    ) else None
    with (output / "catalog.txt").open("wb") as log:
        started_at = time.perf_counter_ns()
        subprocess.run(cli, cwd=launch, env=env, stdout=log, stderr=subprocess.STDOUT,
                       timeout=40, check=True)
    if timings is not None:
        timings.append({
            "session": "catalog-v1", "operation": "initialize_install_and_activate",
            "duration_ns": time.perf_counter_ns() - started_at,
        })

    def source(path):
        request_root = (
            path.parent
            if args.knowledge_release or args.measure_publication or args.clr_verb_parity
            else root
        )
        return {"workspaceRoot": str(request_root), "filePath": str(path)}

    baseline_mvc = None
    if args.clr_verb_parity:
        baseline_launch = output / "unenrolled-launch"
        baseline_launch.mkdir()
        baseline_database = baseline_launch / "contexts.sqlite"
        save(baseline_launch / ".clean-ctx.json", dict(
            launch_config, persistence=dict(launch_config["persistence"], db_path=str(baseline_database)),
        ))
        baseline_env = dict(env, CLEAN_CTX_PROJECT_ROOT=str(baseline_launch))
        baseline_env.pop("CLEAN_CTX_SEMANTIC_SHADOW_PROFILE")
        with session(binary, baseline_launch, baseline_env, output, "unenrolled-mvc") as call:
            call("provide_code_context", dict(source(endpoint), fidelity="high"))
        record = checkpoint(baseline_database, endpoint, before_relationship_publication=True)
        if record is None or record["snapshot"].get("mvc_actions") is not None:
            raise RuntimeError("Expected an ordinary MVC checkpoint outside catalog enrollment")
        baseline_mvc = record["snapshot"]

    if new_attribute:
        with session(binary, launch, env, output, "before-attribute-activation", timings) as call:
            call("provide_code_context", dict(source(endpoint), fidelity="high"))
            call("provide_code_context", dict(
                source(caller), workspaceRoot=str(caller.parent), fidelity="high",
            ))
        before = checkpoint(database, caller, before_relationship_publication=True)
        if (before is None or before["snapshot"].get("http_observations")
                or before["subscriptions"] or committed(output, "before-attribute-activation", caller)):
            raise RuntimeError("Expected the caller checkpoint without an attribute relationship")
        checks["catalog_attribute_absent_before_activation"] = "pass"
        previous_endpoint = checkpoint(database, endpoint, before_relationship_publication=True)
        if previous_endpoint is None or previous_endpoint["snapshot"].get("mvc_actions", {}).get("claims") != []:
            raise RuntimeError("The initial MVC checkpoint must retain authoritative absence")
        if any(edge["relation"] == "ControllerAction" for edge in previous_endpoint["snapshot"]["edges"]):
            raise RuntimeError("The initial MVC checkpoint must withhold the catalog-only action")
        save(receipt, checks)
        enrollment["expected_epoch"] += 1
        enrollment["expected_packages"].append({
            "namespace": endpoint_revision["namespace"], "revision": endpoint_revision["revision"],
        })
        save(profile, enrollment)
        with (output / "activate-attribute.log").open("wb") as log:
            subprocess.run(
                [str(binary), "semantic-shadow-catalog", "--profile", str(profile),
                 "--package", str(endpoint_package)],
                cwd=launch, env=env, stdout=log, stderr=subprocess.STDOUT, timeout=40, check=True,
            )
        with session(binary, launch, env, output, "mvc-stale-restore", timings) as call:
            call("restore_context", source(endpoint), expected_reason="semantic_dependency_stale")
        checks["mvc_stale_plan_restore_refused"] = "pass"
    if args.jvm_inventory:
        # Provide creates the durable owner checkpoints. A fresh workspace
        # query then hydrates the complete target for relationship publication.
        with session(binary, launch, env, output, "prepare-owners", timings) as call:
            call("provide_code_context", {
                "workspaceRoot": str(root),
                "files": [
                    {"id": str(index), "filePath": str(path), "fidelity": "high"}
                    for index, path in enumerate([*peers, endpoint, caller])
                ],
            })
        with session(binary, launch, env, output, "publish", timings) as call:
            call("workspace_query", {
                "workspaceRoot": str(caller.parent),
                "type": "find_entities",
                "name": endpoint.stem,
            })
    else:
        with session(binary, launch, env, output, "publish", timings) as call:
            call("provide_code_context", dict(source(endpoint), fidelity="high"))
            caller_request = source(caller)
            if args.clr_producer_release:
                caller_request["workspaceRoot"] = str(caller.parent)
            call("provide_code_context", dict(caller_request, fidelity="high"))
    if not committed(output, "publish", caller):
        events = [
            event for event in trace_events(output, "publish") if event.get("message") in {
                "Java HTTP candidate work", "JVM target capture coverage",
                "JVM service registration coverage", "HTTP publication authority unavailable",
                "HTTP shadow candidate coverage", "HTTP shadow candidate partition",
                "HTTP hydration batch shadow comparison",
            }
        ]
        save(output / "publication-diagnostics.json", events)
        raise RuntimeError(f"Protected HTTP publication did not commit. See {output / 'publication-diagnostics.json'}")
    published = checkpoint(database, caller)
    if args.verify_clr_bases:
        symbols = Path(enrollment["evaluated_references"]["symbols"]["path"])
        rows = [json.loads(row["message"]["text"])
                for run in read_json(symbols)["runs"] for row in run["results"]
                if row.get("ruleId") == "CCTX0194"]
        identities = {"Microsoft.AspNetCore.Mvc.ControllerBase", "System.IEquatable`1"}
        if len(rows) != len(identities) or {row["type"] for row in rows} != identities:
            raise RuntimeError("The pinned CLR capture must contain both expected base receipts")
        expected = {(row["start"], row["end"], row["type"], row["arity"], row["assembly_identity"])
                    for row in rows if Path(row["source"]).resolve() == endpoint}
        qualified = [event for event in trace_events(output, "publish")
                     if event.get("message") == "Qualified compiler base receipt"
                     and Path(event["owner"]).resolve() == endpoint]
        actual = {(event["start"], event["end"], event["identity"], event["arity"], event["assembly"])
                  for event in qualified}
        save(output / "qualified-clr-base-receipts.json", qualified)
        if len(expected) != len(identities) or expected != actual:
            raise RuntimeError("Production qualification did not preserve both pinned CLR base occurrences")
        checks["qualified_clr_base_receipts"] = True
        save(receipt, checks)
    unrelated = checkpoint(database, endpoint)
    peer_checkpoints = {peer: checkpoint(database, peer) for peer in peers}
    save(output / "published.json", published)
    if (published is None or unrelated is None or any(
        value is None for value in peer_checkpoints.values()
    ) or not committed(output, "publish", caller)):
        raise RuntimeError("Expected a committed protected relationship and both canonical checkpoints")
    observations = published["snapshot"]["http_observations"]
    if (not observations or any(row["observation"]["binding"] != binding for row in observations)
            or len(published["subscriptions"]) != 2):
        raise RuntimeError("Published proof or reverse dependencies differ from the fixture binding")
    if not args.jvm_inventory and len(observations) != 1:
        raise RuntimeError("Expected one CLR relationship observation")
    observation = observations[0]
    if args.clr_verb_parity:
        sarif = read_json(Path(enrollment["evaluated_references"]["symbols"]["path"]))
        compiler_rows = [
            json.loads(row["message"]["text"])
            for run in sarif["runs"] for row in run["results"]
            if row["ruleId"] == "CCTX0192"
        ]
        methods = {
            f"Microsoft.AspNetCore.Mvc.Http{verb}Attribute": verb.upper()
            for verb in ("Get", "Post", "Put", "Delete", "Patch", "Head", "Options")
        }
        if (len(compiler_rows) != len(methods)
                or {row["type"] for row in compiler_rows} != methods.keys()):
            raise RuntimeError("Expected one compiler receipt for each built-in CLR verb")
        expected = {
            (row["action_start"], row["action_end"], row["type"], methods[row["type"]])
            for row in compiler_rows
        }
        selections = [
            event for event in trace_events(output, "publish")
            if event.get("message") == "Installed CLR endpoint method selected"
            and Path(event["owner"]).resolve() == endpoint
        ]
        save(output / "clr-endpoint-selector-parity.json", selections)
        observed = {
            (event["action_start"], event["action_end"],
             event["attribute_identity"], event["catalog_method"])
            for event in selections
            if event["attribute_identity"] == event["embedded_identity"]
            and event["catalog_method"] == event["embedded_method"]
            and event["action_start"] <= event["attribute_start"]
            < event["attribute_end"] <= event["action_end"]
        }
        if not selections or observed != expected or any(
            event["attribute_identity"] != event["embedded_identity"]
            or event["catalog_method"] != event["embedded_method"] for event in selections
        ):
            raise RuntimeError("Production selector parity must account for all seven compiler actions")
        checks["clr_all_builtin_selectors"] = "pass"
        enrolled_mvc = unrelated["snapshot"]
        action_edges = [
            edge for edge in enrolled_mvc["edges"] if edge["relation"] == "ControllerAction"
        ]
        claims = enrolled_mvc.get("mvc_actions", {}).get("claims", [])
        claimed_spans = {
            (claim["declaration"]["start"], claim["declaration"]["end"])
            for claim in claims if claim.get("evidence")
            and claim["declaration"]["source_hash"] == enrolled_mvc["source_hash"]
        }
        if (baseline_mvc["source_hash"] != enrolled_mvc["source_hash"]
                or baseline_mvc["edges"] != enrolled_mvc["edges"]
                or len(action_edges) != len(methods) or len(claims) != len(methods)
                or claimed_spans != {(start, end) for start, end, _, _ in expected}):
            raise RuntimeError("Enrolled MVC actions differ from the ordinary edge checkpoint")
        save(output / "mvc-built-in-parity.json", {"unenrolled": baseline_mvc, "enrolled": enrolled_mvc})
        with session(binary, launch, env, output, "builtin-mvc-restore") as call:
            restored = call("restore_context", source(endpoint))["_meta"]
        if (not restored.get("restored")
                or restored["semantic_edge_count"] != len(enrolled_mvc["edges"])):
            raise RuntimeError("Cold restore must reuse the enrolled built-in MVC checkpoint")
        checks["clr_builtin_mvc_edge_parity_and_restore"] = "pass"
    if args.clr_producer_release and not new_attribute:
        selections = [
            event for event in trace_events(output, "publish")
            if event.get("message") == "Installed CLR endpoint method selected"
            and Path(event["owner"]).resolve() == endpoint
        ]
        save(output / "clr-endpoint-selector-parity.json", selections)
        destination = binding["destination"]
        if not any(
            event["attribute_identity"] == event["embedded_identity"]
            == "Microsoft.AspNetCore.Mvc.HttpGetAttribute"
            and event["catalog_method"] == event["embedded_method"] == "GET"
            and (event["action_start"], event["action_end"])
            == (destination["start"], destination["end"])
            and event["action_start"] <= event["attribute_start"]
            < event["attribute_end"] <= event["action_end"]
            for event in selections
        ):
            raise RuntimeError("The installed CLR selector must independently prove the embedded GET")
        checks["clr_builtin_selector_parity"] = "pass"
    if new_attribute:
        if not any(
            event.get("message") == "Installed CLR endpoint method selected"
            and event.get("attribute_identity") == "CleanCtx.Fixture.CatalogGetAttribute"
            and event.get("embedded_method") == ""
            and event.get("catalog_method") == "GET"
            for event in trace_events(output, "publish")
        ):
            raise RuntimeError("The activated attribute must supply GET with no embedded method")
        checks["catalog_attribute_published_after_activation"] = "pass"
        mvc_projections = [
            {"session": label, **event}
            for label in ("before-attribute-activation", "publish")
            for event in trace_events(output, label)
            if event.get("message") == "Enrolled MVC action projection"
        ]
        save(output / "mvc-action-projection.json", mvc_projections)
        if not any(
            event["session"] == "before-attribute-activation"
            and Path(event["owner"]).resolve() == endpoint
            and event["catalog_epoch"] == enrollment["expected_epoch"] - 1
            and event["selected_actions"] == 0
            and event["dispatch_absences"] >= 1
            for event in mvc_projections
        ):
            raise RuntimeError("The enrolled MVC projection must examine the attribute before activation")
        if not any(
            event["session"] == "publish"
            and Path(event["owner"]).resolve() == endpoint
            and event["catalog_epoch"] == enrollment["expected_epoch"]
            and event["selected_actions"] == 1
            and event["catalog_claims"] >= 1
            for event in mvc_projections
        ):
            raise RuntimeError("The ordinary MVC projection must prove the enrolled catalog-only action")
        checks["enrolled_mvc_action_projection"] = "pass"
        endpoint_snapshot = unrelated["snapshot"]
        mvc = endpoint_snapshot.get("mvc_actions", {})
        actions = [edge for edge in endpoint_snapshot["edges"] if edge["relation"] == "ControllerAction"]
        if (len(actions) != 1 or len(mvc.get("claims", [])) != 1
                or mvc.get("plan_digest") == previous_endpoint["snapshot"]["mvc_actions"]["plan_digest"]
                or not mvc["claims"][0].get("evidence")
                or mvc["claims"][0]["declaration"]["source_hash"] != endpoint_snapshot["source_hash"]):
            raise RuntimeError("Expected one ordinary MVC edge with exact claims under the successor plan")
        with session(binary, launch, env, output, "mvc-current-restore", timings) as call:
            restored = call("restore_context", source(endpoint))["_meta"]
        if not restored.get("restored") or restored["semantic_edge_count"] != len(endpoint_snapshot["edges"]):
            raise RuntimeError("Cold restore must replay the committed MVC projection")
        checks["mvc_catalog_edge_and_cold_restore"] = "pass"
    if args.jvm_inventory:
        provenance = observation["observation"]
        proof = provenance["deployment"]
        if "jvm_registration" not in proof or not any(
            Path(pin["file_path"]).resolve() == deployment
            and pin["source_hash"] == file_sha256(deployment)
            for pin in proof.get("authority_inputs", [])
        ):
            raise RuntimeError("Published JVM deployment proof did not pin the enrolled service inventory")
        subscribed = [(json.loads(key), revision) for key, revision in published["subscriptions"]]
        empty, = [stamp for stamp in provenance["partitions"] if stamp["key"]["arity"] is None]
        empty_source_revision = hashlib.sha256(b"[]").hexdigest()
        expected_empty_revision = hashlib.sha256(f"{empty_source_revision}:empty".encode()).hexdigest()
        if (empty["key"]["jvm_target"] != build["target"]
                or empty["revision"] != expected_empty_revision
                or (["http", empty["key"]], empty["revision"]) not in subscribed):
            raise RuntimeError("Published JVM proof did not subscribe to the empty unqualified partition")
        checks["empty_partition_subscription"] = "pass"
        work = [
            {key: event[key] for key in (
                "indexes_built", "target_coverage_checks", "service_inventory_checks", "capture_validations",
            )}
            for event in trace_events(output, "publish")
            if event.get("message") == "Java HTTP candidate work" and event.get("service_inventory_checks")
        ]
        save(output / "jvm-publication-work.json", work)
        if not work or any(row != dict(indexes_built=1, target_coverage_checks=1,
                                       service_inventory_checks=1, capture_validations=len(peers) + 1)
                           for row in work):
            raise RuntimeError("Each JVM publication operation must share one target index and service inventory")
        jvm_inputs = {
            pin["file_path"]: pin["source_hash"]
            for pin in proof["authority_inputs"]
        }
        client_inputs = [
            caller, profile, owner_profile, launch / ".clean-ctx.json",
            *(fixture / (revision["namespace"] + ".json")
              for revision in enrollment["expected_packages"]),
            *(caller.parent / relative for relative in (
                "tsconfig.json", "node_modules/@angular/common/package.json",
                "node_modules/@angular/common/http.d.ts", "node_modules/@angular/core/package.json",
                "node_modules/@angular/core/index.d.ts",
            )),
        ]
        jvm_inputs.update({str(path): file_sha256(path) for path in client_inputs})
        save(output / "publication-inputs.json", jvm_inputs)
    if args.measure_publication:
        if any(file_sha256(path) != matched_hashes[str(path)] for path in matched_inputs):
            raise RuntimeError("Matched publication inputs changed during measurement")
        if file_sha256(binary) != binary_hash:
            raise RuntimeError("Clean-CTX executable changed during measurement")
        save(output / "publication-timings.json", timings)
        save(output / "publication-work.json", [
            {key: value for key, value in event.items() if key not in ("message", "catalog_epoch")}
            for event in trace_events(output, "publish")
            if event.get("message") == "HTTP composition work"
        ])
    checks["publication"] = "pass"
    save(receipt, checks)
    if args.measure_publication:
        return

    with session(binary, launch, env, output, "restore", timings if args.jvm_inventory else None) as call:
        call("restore_context", source(caller))
    if not committed(output, "restore", caller) or checkpoint(database, caller) != published:
        raise RuntimeError("Cold restore did not independently reprove the protected relationship")
    checks["cold_restore"] = "pass"
    save(receipt, checks)

    runtime_bytes = deployment.read_bytes()
    try:
        deployment.write_bytes(runtime_bytes + b"\n")
        with session(binary, launch, env, output, "stale") as call:
            call("restore_context", source(caller))
        if committed(output, "stale", caller):
            raise RuntimeError("Cold restore accepted a stale runtime witness")
        if (checkpoint(database, caller) != published or checkpoint(database, endpoint) != unrelated
                or any(checkpoint(database, peer) != prior for peer, prior in peer_checkpoints.items())):
            raise RuntimeError("Refusing stale live authority changed historical or unrelated state")
        checks["stale_runtime_refusal"] = "pass"
        save(receipt, checks)
    finally:
        deployment.write_bytes(runtime_bytes)

    if args.jvm_inventory:
        omitted = next((capture for capture in enrollment["java_capture"]
                        if not read_json(Path(capture["deployment"]["path"]))["registrations"]), None)
        if omitted is None:
            raise RuntimeError("Expected an enrolled JVM peer without HTTP registrations")
        retained_captures = [capture for capture in enrollment["java_capture"] if capture is not omitted]
        incomplete_profile = output / "incomplete-java-captures.json"
        save(incomplete_profile, dict(enrollment, java_capture=retained_captures))
        incomplete_env = dict(env, CLEAN_CTX_SEMANTIC_SHADOW_PROFILE=str(incomplete_profile))
        with session(binary, launch, incomplete_env, output, "missing-peer-capture") as call:
            call("restore_context", source(caller))
        if committed(output, "missing-peer-capture", caller):
            raise RuntimeError("Cold restore accepted a JVM inventory missing an enrolled source capture")
        if (checkpoint(database, caller) != published or checkpoint(database, endpoint) != unrelated
                or any(checkpoint(database, peer) != prior for peer, prior in peer_checkpoints.items())):
            raise RuntimeError("Refusing incomplete JVM capture coverage modified a durable checkpoint")
        checks["missing_peer_capture_refusal"] = "pass"
        save(receipt, checks)

        added = endpoint.with_name("Issue192AddedPeer.java")
        with added.open("xb") as source_file:
            source_file.write(b"final class Issue192AddedPeer {}\n")
        try:
            with session(binary, launch, env, output, "changed-membership") as call:
                call("restore_context", source(caller))
            if committed(output, "changed-membership", caller):
                raise RuntimeError("Cold restore accepted a newly added, unobserved compile source")
            if (checkpoint(database, caller) != published or checkpoint(database, endpoint) != unrelated
                    or any(checkpoint(database, peer) != prior for peer, prior in peer_checkpoints.items())):
                raise RuntimeError("Refusing changed JVM membership modified a durable checkpoint")
            checks["changed_source_membership_refusal"] = "pass"
            save(receipt, checks)
        finally:
            added.unlink()

    if args.knowledge_release:
        try:
            verify_knowledge_release(binary, launch, env, output, profile, enrollment,
                                     database, caller, endpoint, source, published, unrelated, timings)
            for path, revision in fixed_inputs.items():
                if file_sha256(Path(path)) != revision:
                    raise RuntimeError(f"Fixed input changed during the knowledge release: {path}")
        except Exception:
            checks["same_executable_knowledge_release"] = "fail"
            save(receipt, checks)
            raise
        finally:
            save(output / "knowledge-release-timings.json", timings)
        checks["same_executable_knowledge_release"] = "pass"
        save(receipt, checks)

    if args.jvm_inventory:
        with session(binary, launch, env, output, "recover-jvm", timings) as call:
            call("restore_context", source(caller))
        if not committed(output, "recover-jvm", caller):
            raise RuntimeError("Restore did not recover after reinstating the original JVM evidence")
        checks["restored_evidence_recovery"] = "pass"
        if file_sha256(binary) != binary_hash or any(
            file_sha256(Path(path)) != revision for path, revision in jvm_inputs.items()
        ):
            raise RuntimeError("JVM performance inputs changed across the lifecycle run")
    if args.jvm_inventory or args.clr_producer_release:
        framework = "spring" if args.jvm_inventory else "aspnet"
        revise_producer_route(
            binary, launch, env, fixture, output, profile, enrollment, framework,
            remove=new_attribute,
        )
        with session(binary, launch, env, output, "retire-producer-route", timings) as call:
            if args.clr_producer_release:
                call("provide_code_context", dict(source(endpoint), fidelity="high"))
                call("provide_code_context", dict(
                    source(caller), workspaceRoot=str(caller.parent), fidelity="high",
                ))
            else:
                call("workspace_query", {
                    "workspaceRoot": str(caller.parent), "type": "find_entities", "name": endpoint.stem,
                })
        if args.clr_producer_release and not new_attribute and not any(
            event.get("message") == "Installed CLR endpoint method selected"
            and event.get("owner") == str(endpoint)
            and event.get("embedded_method") == "GET"
            and event.get("catalog_method") == "POST"
            for event in trace_events(output, "retire-producer-route")
        ):
            raise RuntimeError("The installed CLR successor did not select POST at the endpoint index")
        retired = checkpoint(database, caller)
        save(output / "producer-knowledge-retirement.json", retired)
        retired_endpoint = checkpoint(database, endpoint)
        if new_attribute:
            if retired_endpoint is None:
                raise RuntimeError("The MVC owner checkpoint disappeared during action retirement")
            before = unrelated["snapshot"]
            after = retired_endpoint["snapshot"]
            old_mvc = before["mvc_actions"]
            new_mvc = after.get("mvc_actions", {})
            expected_edges = [edge for edge in before["edges"] if edge["relation"] != "ControllerAction"]
            if (after["source_hash"] != before["source_hash"]
                    or after["edges"] != expected_edges
                    or new_mvc.get("claims") != []
                    or not new_mvc.get("plan_digest")
                    or new_mvc["plan_digest"] == old_mvc["plan_digest"]
                    or retired_endpoint["subscriptions"] != unrelated["subscriptions"]):
                raise RuntimeError("The successor must retire only the catalog-owned MVC action")
            save(output / "mvc-action-retirement.json", retired_endpoint)
            unrelated = retired_endpoint
        if (retired is None or retired["snapshot"].get("http_observations")
                or retired["subscriptions"] or retired_endpoint != unrelated
                or any(checkpoint(database, peer) != prior for peer, prior in peer_checkpoints.items())
                or file_sha256(binary) != binary_hash):
            raise RuntimeError(f"The revised {framework} recipe must retire only its old HTTP relationship")
        checks["producer_knowledge_retirement"] = "pass"
        save(receipt, checks)
        with session(binary, launch, env, output, "restore-retired-producer-route", timings) as call:
            call("restore_context", source(caller))
            if new_attribute:
                restored = call("restore_context", source(endpoint))["_meta"]
                if not restored.get("restored") or restored["semantic_edge_count"] != len(expected_edges):
                    raise RuntimeError("Cold restore must preserve the successor MVC action absence")
        if (committed(output, "restore-retired-producer-route", caller)
                or checkpoint(database, caller) != retired
                or checkpoint(database, endpoint) != unrelated
                or any(checkpoint(database, peer) != prior for peer, prior in peer_checkpoints.items())):
            raise RuntimeError(f"Cold restore changed checkpoints after {framework} route retirement")
        checks["producer_knowledge_restore"] = "pass"

    with session(binary, launch, env, output, "retire") as call:
        call("restore_context", source(caller))
        call("delete_context", source(caller))
    if (checkpoint(database, caller) is not None or checkpoint(database, endpoint) != unrelated
            or any(checkpoint(database, peer) != prior for peer, prior in peer_checkpoints.items())):
        raise RuntimeError("Owner retirement changed unrelated durable state")
    with sqlite3.connect(database.as_uri() + "?mode=ro", uri=True) as connection:
        if connection.execute("SELECT COUNT(*) FROM semantic_partition_subscriptions").fetchone()[0]:
            raise RuntimeError("Retired relationship left stale reverse subscriptions")
    checks["owner_retirement"] = "pass"
    checks["unrelated_checkpoint_preservation"] = "pass"
    if new_attribute:
        for path, revision in fixed_inputs.items():
            if file_sha256(Path(path)) != revision:
                raise RuntimeError(f"Fixed input changed during the CLR catalog release: {path}")
        stages = ("before-attribute-activation", "publish", "retire-producer-route")
        save(output / "clr-catalog-release-work.json", {
            stage: [
                event for event in trace_events(output, stage)
                if event.get("message") == "HTTP composition work"
            ]
            for stage in stages
        })
        save(output / "clr-catalog-release-timings.json", timings)
    if args.jvm_inventory:
        save(output / "jvm-publication-timings.json", timings)
    save(receipt, checks)


def revise_producer_route(binary, launch, env, fixture, output, profile, enrollment, framework,
                          remove=False):
    revised = read_json(fixture / f"fixture-{framework}.json")
    revised["revision"] += 1
    updated = 0
    if remove:
        updated = len(revised["rules"])
        revised["rules"].clear()
    for rule in revised["rules"]:
        if framework == "aspnet":
            if rule["claim"] == "GET":
                rule["claim"] = "POST"
                updated += 1
        else:
            recipe = json.loads(rule["claim"])
            if recipe.pop("empty_default_path", False):
                rule["claim"] = json.dumps(recipe)
                updated += 1
    if not updated:
        raise RuntimeError(f"Expected an admitted {framework} endpoint rule to change")
    package = output / f"fixture-{framework}-successor.json"
    save(package, revised)
    revision = {"namespace": revised["namespace"], "revision": revised["revision"]}
    enrollment["expected_epoch"] += 1
    enrollment["expected_packages"] = [
        revision if item["namespace"] == revision["namespace"] else item
        for item in enrollment["expected_packages"]
    ]
    enrollment["approved"].append({
        "revision": revision, "sha256": list(hashlib.sha256(package.read_bytes()).digest()),
    })
    save(profile, enrollment)
    with (output / f"{framework}-catalog-successor.log").open("wb") as log:
        subprocess.run(
            [str(binary), "semantic-shadow-catalog", "--profile", str(profile), "--package", str(package)],
            cwd=launch, env=env, stdout=log, stderr=subprocess.STDOUT, timeout=40, check=True,
        )


if __name__ == "__main__":
    main()
