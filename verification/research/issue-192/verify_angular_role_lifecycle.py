"""Verify an installed Angular role revision through the production MCP lifecycle."""
import argparse
import copy
import json
import os
import sqlite3
import subprocess
import time
from pathlib import Path

from verify_http_lifecycle import file_sha256, read_json, save, session, trace_events


def stored_projection(database, source):
    with sqlite3.connect(database.as_uri() + "?mode=ro", uri=True) as connection:
        row = connection.execute(
            """
            SELECT s.edges_json, s.semantic_config_identity
            FROM contexts c JOIN semantic_edge_snapshots s ON c.id = s.context_id
            WHERE lower(c.file_path) = lower(?) AND c.source_hash = s.source_hash
            ORDER BY c.updated_at DESC, s.semantic_version DESC LIMIT 1
            """,
            (str(source),),
        ).fetchone()
    if row is None:
        raise RuntimeError(f"Missing durable semantic projection for {source}")
    return {"snapshot": json.loads(row[0]), "compatibility": json.loads(row[1])}


def roles(projection):
    return {
        (entity["entity_type"], entity["name"])
        for edge in projection["snapshot"]["edges"]
        for entity in (edge["subject"], edge["object"])
        if entity["domain"] == "angular"
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--binary-sha256", required=True)
    parser.add_argument("--owner-profile", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[3]
    output = args.output.resolve()
    if not output.is_relative_to(root / "target") or output.exists():
        raise RuntimeError("Use a new output directory under the repository target")
    binary = args.binary.resolve(strict=True)
    binary_hash = file_sha256(binary)
    if binary_hash != args.binary_sha256.lower():
        raise RuntimeError("Executable differs from the Phase D build receipt")
    output.mkdir()
    receipt = output / "receipt.json"
    checks = dict.fromkeys(("initial_roles", "matched_embedded_projection", "enrolled_refusal", "same_executable_activation", "stale_restore",
                            "producer_retirement", "unrelated_state", "native_inputs_current",
                            "protected_capture_reuse"), "pending")
    save(receipt, checks)
    print(f"Angular role lifecycle receipt: {receipt}", flush=True)
    project = output / "project"
    core = project / "node_modules" / "@angular" / "core"
    core.mkdir(parents=True)
    source = project / "roles.ts"
    peer = project / "peer.ts"
    utility = project / "utility.ts"
    source.write_text(
        "import { Component, Directive, Injectable, NgModule, Pipe } from '@angular/core';\n"
        "import { PeerDirective } from './peer';\n"
        "@Component({selector: 'sample-panel'}) export class Panel {}\n"
        "@Directive({selector: '[behavior]'}) export class Behavior {}\n"
        "@Injectable() export class Service {}\n"
        "@NgModule({declarations: [Panel, Behavior, PeerDirective]}) export class RolesModule {}\n"
        "@Pipe({name: 'label'}) export class LabelPipe {}\n",
        encoding="utf-8",
    )
    peer.write_text(
        "import { Directive } from '@angular/core';\n"
        "@Directive({selector: '[peer]'}) export class PeerDirective {}\n",
        encoding="utf-8",
    )
    utility.write_text("export class Utility {}\n", encoding="utf-8")
    declarations = core / "index.d.ts"
    declarations.write_text(
        "".join(f"export declare function {api}(metadata?: unknown): any;\n"
                for api in ("Component", "Directive", "Injectable", "NgModule", "Pipe")),
        encoding="utf-8",
    )
    manifest = core / "package.json"
    save(manifest, {"name": "@angular/core", "version": "20.0.0", "types": "index.d.ts"})
    config = project / "tsconfig.json"
    save(config, {"compilerOptions": {
        "module": "esnext", "moduleResolution": "bundler", "moduleDetection": "legacy",
        "noLib": True, "types": [],
    }})
    inputs = {item: file_sha256(item) for item in (source, peer, utility, declarations, manifest, config)}

    launch = output / "launch"
    launch.mkdir()
    database = launch / "contexts.sqlite"
    save(launch / ".clean-ctx.json", {
        "additional_roots": [str(project)],
        "cbm": {"enabled": False, "auto_launch": False},
        "proxy": {"auto_start": False},
        "cache": {"enabled": False},
        "persistence": {"enabled": True, "auto_save": True, "db_path": str(database)},
    })
    profile = output / "semantic-shadow.json"
    ticket = output / "activation-ticket"
    enrollment = {
        "schema": 1, "workspace": str(root), "database": str(output / "catalog.sqlite"),
        "approved": [], "revoked": [], "max_packages": 1, "max_package_bytes": 16384,
        "max_candidates_per_key": 8, "max_expression_nodes": 8,
    }
    env = dict(os.environ, CLEAN_CTX_PROJECT_ROOT=str(launch),
               CLEAN_CTX_PCG_DOCUMENT_PROFILE=str(args.owner_profile.resolve(strict=True)),
               CLEAN_CTX_SEMANTIC_SHADOW_PROFILE=str(profile),
               CLEAN_CTX_SEMANTIC_SHADOW_RELOAD_TICKET=str(ticket),
               CLEAN_CTX_LOG_FILTER=(
                   "warn,clean_ctx::semantic_angular=trace,clean_ctx::pcg::protected_lookup=trace"
               ), CLEAN_CTX_LOG_FORMAT="json")

    def activate(definition):
        epoch = definition["revision"]
        package = output / f"role-package-{epoch}.json"
        save(package, definition)
        revision = {"namespace": definition["namespace"], "revision": epoch}
        enrollment["approved"].append({
            "revision": revision, "sha256": list(bytes.fromhex(file_sha256(package))),
        })
        enrollment.update(expected_epoch=epoch, expected_packages=[revision])
        save(profile, enrollment)
        command = [str(binary), "semantic-shadow-catalog", "--profile", str(profile), "--package", str(package)]
        if epoch == 1:
            command.append("--initialize")
        with (output / f"activate-{epoch}.log").open("wb") as log:
            subprocess.run(command, cwd=launch, env=env, stdout=log, stderr=subprocess.STDOUT,
                           timeout=40, check=True)
        update = ticket.with_suffix(".next")
        update.write_text(f"{epoch}\n", encoding="utf-8")
        for attempt in range(5):
            try:
                update.replace(ticket)
                break
            except PermissionError as error:
                if getattr(error, "winerror", None) not in (5, 32) or attempt == 4:
                    raise
                time.sleep(0.1 * (attempt + 1))

    def request(path):
        return {"workspaceRoot": str(project), "filePath": str(path)}

    expected = {("Component", "Panel"), ("Directive", "Behavior"), ("Service", "Service"),
                ("Module", "RolesModule"), ("Pipe", "LabelPipe"), ("Directive", "PeerDirective")}
    definition = read_json(root / "src/angular_meta/class-role-reference.json")
    activate(definition)
    baseline_launch = output / "embedded-launch"
    baseline_launch.mkdir()
    baseline_database = baseline_launch / "contexts.sqlite"
    baseline_config = read_json(launch / ".clean-ctx.json")
    baseline_config["persistence"]["db_path"] = str(baseline_database)
    save(baseline_launch / ".clean-ctx.json", baseline_config)
    baseline_env = dict(env, CLEAN_CTX_PROJECT_ROOT=str(baseline_launch))
    for variable in ("CLEAN_CTX_SEMANTIC_SHADOW_PROFILE", "CLEAN_CTX_SEMANTIC_SHADOW_RELOAD_TICKET"):
        baseline_env.pop(variable, None)
    timings = []
    with session(binary, baseline_launch, baseline_env, output, "embedded", timings) as call:
        for owner in (source, utility, peer):
            call("provide_code_context", dict(request(owner), fidelity="high"))
    baseline = stored_projection(baseline_database, source)
    with session(binary, launch, env, output, "initial", timings) as call:
        for owner in (source, utility, peer):
            call("provide_code_context", dict(request(owner), fidelity="high"))
    initial = stored_projection(database, source)
    unrelated = stored_projection(database, utility)
    save(output / "initial-role-projection.json", initial)
    if not expected.issubset(roles(initial)):
        raise RuntimeError(f"The enrolled initial source did not publish all five roles: {sorted(roles(initial))}")
    dependency_paths = {Path(row["file_path"]) for row in initial["snapshot"]["dependencies"]}
    if not {profile, ticket, root / "docs/architecture/contracts/angular-class-role-catalog.md"}.issubset(
        dependency_paths
    ):
        raise RuntimeError("Initial publication lacks admitted role authority and activation witnesses")
    checks["initial_roles"] = "pass"
    def semantic_edges(projection):
        return sorted(json.dumps(edge, sort_keys=True) for edge in projection["snapshot"]["edges"])

    evaluations = {
        label: sum(event.get("message") == "Evaluate Angular class role"
                   for event in trace_events(output, label))
        for label in ("embedded", "initial")
    }
    authority_lookups = [
        event for event in trace_events(output, "initial")
        if event.get("message") == "Angular role authority lookup"
    ]
    authority_lookup_phases = {
        label: [
            event for event in trace_events(output, label)
            if event.get("message") == "Governed authority lookup phase"
            and event.get("authority") == "AUTH.ANGULAR_CLASS_ROLE_CATALOG"
        ]
        for label in ("embedded", "initial")
    }
    capture_reuse = {
        label: [
            event.get("reused") for event in trace_events(output, label)
            if event.get("message") == "Angular protected document capture"
        ]
        for label in ("embedded", "initial")
    }
    save(output / "matched-role-work.json", {
        "binary_sha256": binary_hash, "role_evaluations": evaluations, "timings": timings,
        "authority_lookups": authority_lookups,
        "authority_lookup_phases": authority_lookup_phases,
        "protected_capture_reuse": capture_reuse,
    })
    if ([Path(event["owner"]) for event in authority_lookups] != [source, peer]
            or any(event.get("admitted") is not True for event in authority_lookups)):
        raise RuntimeError("Expected protected-authority lookups only for the two decorated sources")
    expected_phases = [
        "open_transaction", "scan_and_validate", "governance_and_publication",
        "context_materialization", "completion_and_commit",
    ]
    enrolled_phases = authority_lookup_phases["initial"]
    if (authority_lookup_phases["embedded"]
            or [event.get("phase") for event in enrolled_phases] != expected_phases * 2
            or any(type(event.get("duration_ns")) is not int or event["duration_ns"] < 0
                   for event in enrolled_phases)):
        raise RuntimeError("Expected complete governance checks for both enrolled sources")
    if capture_reuse != {"embedded": [], "initial": [False, True]}:
        raise RuntimeError(f"Expected the second enrolled source to reuse the parsed capture: {capture_reuse}")
    checks["protected_capture_reuse"] = "pass"
    save(output / "embedded-role-projection.json", baseline)
    if semantic_edges(baseline) != semantic_edges(initial):
        raise RuntimeError("Installed roles and embedded roles produced different semantic edges")
    embedded_peer = stored_projection(baseline_database, peer)
    enrolled_peer = stored_projection(database, peer)
    if (("Directive", "PeerDirective") not in roles(enrolled_peer)
            or semantic_edges(embedded_peer) != semantic_edges(enrolled_peer)):
        raise RuntimeError("The reused capture changed the peer's Angular role projection")
    if not evaluations["embedded"] or evaluations["embedded"] != evaluations["initial"]:
        raise RuntimeError(f"Angular role evaluation counts differ: {evaluations}")
    checks["matched_embedded_projection"] = "pass"

    # Replay the same peer first in a fresh enrolled session so its first
    # authority lookup cannot reuse a parsed capture.
    cold_launch = output / "enrolled-peer-first-launch"
    cold_launch.mkdir()
    cold_database = cold_launch / "contexts.sqlite"
    cold_config = read_json(launch / ".clean-ctx.json")
    cold_config["persistence"]["db_path"] = str(cold_database)
    save(cold_launch / ".clean-ctx.json", cold_config)
    label = "enrolled-peer-first"
    with session(binary, cold_launch, dict(env, CLEAN_CTX_PROJECT_ROOT=str(cold_launch)),
                 output, label, timings) as call:
        call("provide_code_context", dict(request(peer), fidelity="high"))
    cold_events = list(trace_events(output, label))
    cold_lookup = [event for event in cold_events
                   if event.get("message") == "Angular role authority lookup"]
    cold_phases = [event for event in cold_events
                   if event.get("message") == "Governed authority lookup phase"
                   and event.get("authority") == "AUTH.ANGULAR_CLASS_ROLE_CATALOG"]
    cold_reuse = [event.get("reused") for event in cold_events
                  if event.get("message") == "Angular protected document capture"]
    cold_peer = stored_projection(cold_database, peer)
    if (cold_reuse != [False] or len(cold_lookup) != 1
            or Path(cold_lookup[0]["owner"]) != peer
            or cold_lookup[0].get("admitted") is not True
            or cold_lookup[0].get("catalog_epoch") != authority_lookups[-1].get("catalog_epoch")
            or [event.get("phase") for event in cold_phases] != expected_phases
            or cold_peer["snapshot"]["source_hash"] != enrolled_peer["snapshot"]["source_hash"]
            or semantic_edges(cold_peer) != semantic_edges(enrolled_peer)):
        raise RuntimeError("Peer-first replay did not reproduce the enrolled peer projection")
    save(output / "matched-protected-lookup.json", {
        "binary_sha256": binary_hash,
        "source_hash": cold_peer["snapshot"]["source_hash"],
        "without_reuse": {"lookup": cold_lookup[0], "phases": cold_phases},
        "with_reuse": {"lookup": authority_lookups[-1], "phases": enrolled_phases[-len(expected_phases):]},
    })
    save(receipt, checks)

    refused_launch = output / "refused-launch"
    refused_launch.mkdir()
    refused_database = refused_launch / "contexts.sqlite"
    refused_config = read_json(launch / ".clean-ctx.json")
    refused_config["persistence"]["db_path"] = str(refused_database)
    save(refused_launch / ".clean-ctx.json", refused_config)
    refused_env = dict(env, CLEAN_CTX_PROJECT_ROOT=str(refused_launch))
    ticket_bytes = ticket.read_bytes()
    try:
        with session(binary, refused_launch, refused_env, output, "enrolled-refusal") as call:
            call("provide_code_context", dict(request(peer), fidelity="high"))
            if ("Directive", "PeerDirective") not in roles(stored_projection(refused_database, peer)):
                raise RuntimeError("The refusal control did not first establish enrolled projection")
            ticket.write_bytes(b"unavailable")
            call("provide_code_context", dict(request(source), fidelity="high"))
        refused = stored_projection(refused_database, source)
        save(output / "refused-role-projection.json", refused)
        if expected & roles(refused):
            raise RuntimeError("Unavailable activation proof fell back to embedded Angular roles")
        if not any(edge["subject"]["domain"] == "builtin" for edge in refused["snapshot"]["edges"]):
            raise RuntimeError("Unavailable Angular activation suppressed independent builtin facts")
    finally:
        ticket.write_bytes(ticket_bytes)
    checks["enrolled_refusal"] = "pass"
    save(receipt, checks)

    successor = copy.deepcopy(definition)
    successor["revision"] += 1
    successor["rules"] = [rule for rule in successor["rules"] if rule["export"] != "Component"]
    activate(successor)
    if file_sha256(binary) != binary_hash:
        raise RuntimeError("Executable changed during activation")
    checks["same_executable_activation"] = "pass"
    save(receipt, checks)

    with session(binary, launch, env, output, "restore-old") as call:
        result = call("restore_context", request(source), expected_reason="semantic_configuration_incompatible")
        save(output / "restore-old-result.json", result)
        current = call("workspace_query", {
            "workspaceRoot": str(project), "type": "find_entities", "name": "Panel",
        })
        save(output / "post-restore-query.json", current)
        if any(
            entity.get("domain") == "angular" and entity.get("entity_type") == "Component"
            for entity in current["structuredContent"]["entities"]
        ):
            raise RuntimeError("The post-restore query returned the retired Angular role")
    checks["stale_restore"] = "pass"
    with session(binary, launch, env, output, "successor") as call:
        call("provide_code_context", dict(request(source), fidelity="high"))
    updated = stored_projection(database, source)
    save(output / "successor-role-projection.json", updated)
    if ("Component", "Panel") in roles(updated) or not (
        expected - {("Component", "Panel")}
    ).issubset(roles(updated)):
        raise RuntimeError("The installed successor did not precisely remove the component role")
    if initial["compatibility"]["angular"]["class_role_digest"] == updated["compatibility"]["angular"]["class_role_digest"]:
        raise RuntimeError("Changed role definitions persisted the same semantic compatibility digest")
    checks["producer_retirement"] = "pass"
    with session(binary, launch, env, output, "restore-successor") as call:
        result = call("restore_context", request(source))
        save(output / "restore-successor-result.json", result)
    if stored_projection(database, source) != updated:
        raise RuntimeError("Cold restore rewrote the compatible successor checkpoint")
    if stored_projection(database, utility) != unrelated:
        raise RuntimeError("Angular activation changed the unrelated checkpoint")
    checks["unrelated_state"] = "pass"
    if file_sha256(binary) != binary_hash or any(file_sha256(path) != digest for path, digest in inputs.items()):
        raise RuntimeError("A native fixture input or the executable changed")
    checks["native_inputs_current"] = "pass"
    save(receipt, checks)


if __name__ == "__main__":
    main()
