"""Operator-only production stdio check using a prepared Issue #192 fixture."""

import argparse
import hashlib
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


@contextmanager
def session(binary, launch, env, output, label):
    files = output / label
    files.mkdir()
    with (files / "stderr.txt").open("wb") as stderr:
        session_env = dict(env, CLEAN_CTX_STARTUP_TRACE_FILE=str(files / "startup.jsonl"))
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

        def send(method, params, notification=False):
            nonlocal sequence
            sequence += 1
            request = {"jsonrpc": "2.0", "method": method, "params": params}
            if not notification:
                request["id"] = sequence
            save(files / f"{sequence}.request.json", request)
            process.stdin.write(json.dumps(request).encode("utf-8") + b"\n")
            process.stdin.flush()
            if notification:
                return None
            timeout = 120 if method == "initialize" else 40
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
                    save(files / f"{sequence}.response.json", response)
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
            yield lambda name, arguments: send("tools/call", {
                "name": name, "arguments": arguments,
            })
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


def checkpoint(database, owner):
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
        subscriptions = connection.execute(
            """
            SELECT partition_key, revision FROM semantic_partition_subscriptions
            WHERE context_id = ? AND semantic_version = ? ORDER BY partition_key
            """,
            (context, version),
        ).fetchall()
    return {"snapshot": json.loads(encoded), "subscriptions": subscriptions}


def committed(output, label, owner):
    for line in (output / label / "stderr.txt").read_text(encoding="utf-8").splitlines():
        if not line.startswith("{"):
            continue
        event = json.loads(line).get("fields", {})
        if (event.get("message") == "Protected HTTP observations committed"
                and event.get("committed") == 1
                and Path(event["owner"]) == owner):
            return True
    return False


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--fixture", type=Path, required=True)
    parser.add_argument("--owner-profile", type=Path, required=True)
    args = parser.parse_args()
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
    deployment = Path(enrollment["evaluated_references"]["deployment"]["path"])
    if deployment.resolve(strict=True) != fixture / "deployment.json" or caller.parent != fixture / "client":
        raise RuntimeError("Expected disposable fixture client and runtime evidence")
    output = fixture / "lifecycle"
    output.mkdir()
    receipt = output / "receipt.json"
    checks = dict.fromkeys((
        "publication", "cold_restore", "stale_runtime_refusal",
        "owner_retirement", "unrelated_checkpoint_preservation",
    ), "pending")
    save(receipt, checks)
    print(f"Lifecycle receipt: {receipt}", flush=True)
    launch = output / "launch"
    launch.mkdir()
    database = launch / "contexts.sqlite"
    save(launch / ".clean-ctx.json", {
        "additional_roots": [str(root)],
        "cbm": {"enabled": False, "auto_launch": False},
        "proxy": {"auto_start": False},
        "cache": {"enabled": False},
        "persistence": {"enabled": True, "auto_save": True, "db_path": str(database)},
    })
    env = dict(os.environ, CLEAN_CTX_PROJECT_ROOT=str(launch),
               CLEAN_CTX_PCG_DOCUMENT_PROFILE=str(owner_profile),
               CLEAN_CTX_SEMANTIC_SHADOW_PROFILE=str(profile),
               CLEAN_CTX_LOG_FILTER="warn,clean_ctx::semantic_http=trace", CLEAN_CTX_LOG_FORMAT="json")
    env.pop("CLEAN_CTX_SEMANTIC_SHADOW_RELOAD_TICKET", None)
    save(output / "binary.json", {"path": str(binary), "sha256": hashlib.sha256(binary.read_bytes()).hexdigest()})
    cli = [str(binary), "semantic-shadow-catalog", "--initialize", "--profile", str(profile)]
    for revision in enrollment["expected_packages"]:
        cli.extend(["--package", str(fixture / (revision["namespace"] + ".json"))])
    with (output / "catalog.txt").open("wb") as log:
        subprocess.run(cli, cwd=launch, env=env, stdout=log, stderr=subprocess.STDOUT,
                       timeout=40, check=True)

    def source(path):
        return {"workspaceRoot": str(root), "filePath": str(path)}

    with session(binary, launch, env, output, "publish") as call:
        call("provide_code_context", dict(source(endpoint), fidelity="high"))
        call("provide_code_context", dict(source(caller), fidelity="high"))
    published = checkpoint(database, caller)
    unrelated = checkpoint(database, endpoint)
    save(output / "published.json", published)
    if published is None or unrelated is None or not committed(output, "publish", caller):
        raise RuntimeError("Expected a committed protected relationship and both canonical checkpoints")
    observation, = published["snapshot"]["http_observations"]
    if observation["observation"]["binding"] != binding or len(published["subscriptions"]) != 2:
        raise RuntimeError("Published proof or reverse dependencies differ from the fixture binding")
    checks["publication"] = "pass"
    save(receipt, checks)

    with session(binary, launch, env, output, "restore") as call:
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
        if checkpoint(database, caller) != published or checkpoint(database, endpoint) != unrelated:
            raise RuntimeError("Refusing stale live authority changed historical or unrelated state")
        checks["stale_runtime_refusal"] = "pass"
        save(receipt, checks)
    finally:
        deployment.write_bytes(runtime_bytes)

    with session(binary, launch, env, output, "retire") as call:
        call("restore_context", source(caller))
        call("delete_context", source(caller))
    if checkpoint(database, caller) is not None or checkpoint(database, endpoint) != unrelated:
        raise RuntimeError("Owner retirement changed unrelated durable state")
    with sqlite3.connect(database.as_uri() + "?mode=ro", uri=True) as connection:
        if connection.execute("SELECT COUNT(*) FROM semantic_partition_subscriptions").fetchone()[0]:
            raise RuntimeError("Retired relationship left stale reverse subscriptions")
    checks["owner_retirement"] = "pass"
    checks["unrelated_checkpoint_preservation"] = "pass"
    save(receipt, checks)


if __name__ == "__main__":
    main()
