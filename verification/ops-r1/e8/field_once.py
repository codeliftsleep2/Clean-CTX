"""One owner-authorized live v2 request; no fixtures, builds or legacy fallback.

Run on the originating machine. Reuses its completed-run launch configuration,
operator profile and exact tools/call request. Outer Job Object: 60 s / 512 MiB.
"""
import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import queue
import subprocess
import sys
import threading
import time

ROOT = Path(__file__).resolve().parents[3]
EXPECTED = "63fef274bbb102cc410cf34bf9632ee3b0c41759ab26f450b93cb61818e7c425"


def save(path, value):
    path.write_text(json.dumps(value, indent=2, ensure_ascii=False), encoding="utf-8")


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def load(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def private_reader(pid):
    import ctypes as c
    from ctypes import wintypes as w
    class Counters(c.Structure):
        _fields_ = [("cb", w.DWORD), ("faults", w.DWORD)] + [
            (n, c.c_size_t) for n in ["peak_ws", "ws", "peak_paged", "paged",
            "peak_nonpaged", "nonpaged", "commit", "peak_commit", "private"]]
    kernel = c.WinDLL("kernel32", use_last_error=True)
    api = c.WinDLL("psapi", use_last_error=True)
    kernel.OpenProcess.argtypes = [w.DWORD, w.BOOL, w.DWORD]
    kernel.OpenProcess.restype = w.HANDLE
    kernel.CloseHandle.argtypes = [w.HANDLE]
    api.GetProcessMemoryInfo.argtypes = [w.HANDLE, c.POINTER(Counters), w.DWORD]
    handle = kernel.OpenProcess(0x1000 | 0x10, False, pid)
    if not handle:
        raise c.WinError(c.get_last_error())
    def read():
        value = Counters()
        value.cb = c.sizeof(value)
        if not api.GetProcessMemoryInfo(handle, c.byref(value), value.cb):
            raise c.WinError(c.get_last_error())
        return value.private
    return read, lambda: kernel.CloseHandle(handle)


def worker(args):
    out = args.output / "actual-mcp"
    out.mkdir(exist_ok=False)
    request = load(args.request_json)
    assert request.get("method") == "tools/call", "Preserve an actual tools/call request"
    assert request["params"]["name"] == "workspace_query"
    arguments = request["params"]["arguments"]
    assert arguments["type"] == "resolver_registrations" and arguments["contract_version"] == 2
    assert arguments["direction"] == "forward" and arguments["selector_basis"] == "route_literal"
    assert "source_files" not in arguments, "This rerun is the original discovery case"
    assert Path(arguments["workspaceRoot"]).is_dir()
    assert not args.output.is_relative_to(Path(arguments["workspaceRoot"]).resolve())
    config = load(args.launch_directory / ".clean-ctx.json")
    assert config.get("cbm", {}).get("enabled") is False, "Reuse the disabled field launch config"
    assert config.get("persistence", {}).get("enabled") is False
    assert config.get("proxy", {}).get("auto_start") is False
    paths = [args.binary, args.profile, args.request_json, args.launch_directory / ".clean-ctx.json"]
    before = {str(p): sha(p) for p in paths}
    save(out / "input-identities.json", before)
    env = dict(os.environ, CLEAN_CTX_PROJECT_ROOT=str(args.launch_directory),
               CLEAN_CTX_RESOLVER_EVIDENCE_PROFILE=str(args.profile))
    for key in ("CLEAN_CTX_PCG_PROFILE", "CLEAN_CTX_PCG_DOCUMENT_PROFILE"):
        env.pop(key, None)
    stderr = (out / "stderr.txt").open("wb")
    process = subprocess.Popen([str(args.binary)], cwd=args.launch_directory, env=env,
                               stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=stderr)
    save(out / "process.json", {"pid": process.pid, "executable_sha256": sha(args.binary)})
    spec = importlib.util.spec_from_file_location("memory", ROOT / "verification/ops-r1/p0/run_bounded.py")
    memory = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(memory)
    read, release = memory.memory_reader(process.pid)
    try:
        private, release_private = private_reader(process.pid)
        private_error = None
    except OSError as error:
        private, release_private = lambda: None, lambda: None
        private_error = str(error)
    stopped = threading.Event()
    samples = []
    sampling_errors = []
    replies = queue.Queue()

    def receive():
        for line in process.stdout:
            replies.put((time.perf_counter(), line))
        replies.put((time.perf_counter(), None))

    def sample():
        while not stopped.wait(0.01):
            try:
                samples.append({"time": time.perf_counter(), "working_set_bytes": read(),
                                "private_committed_bytes": private()})
            except OSError as error:
                sampling_errors.append(str(error))
                break

    threading.Thread(target=receive, daemon=True).start()
    sampler = threading.Thread(target=sample, daemon=True)
    sampler.start()
    calls = []

    def rpc(message, label):
        raw = json.dumps(message, ensure_ascii=False, separators=(",", ":")).encode("utf-8") + b"\n"
        (out / (label + ".request.json")).write_bytes(raw)
        started = time.perf_counter()
        process.stdin.write(raw)
        process.stdin.flush()
        ended, line = replies.get(timeout=45)
        assert line is not None, "MCP stdout closed"
        (out / (label + ".response.json")).write_bytes(line)
        value = json.loads(line)
        assert value.get("id") == message["id"]
        text = [c["text"] for c in value.get("result", {}).get("content", []) if c.get("type") == "text"]
        structured = value.get("result", {}).get("structuredContent")
        if label == "absent-discovery" and structured is not None:
            assert len(text) == 1 and json.loads(text[0]) == structured, "Qualification channel mismatch"
        calls.append({"case": label, "started": started, "ended": ended,
                      "roundtrip_ms": (ended - started) * 1000, "wire_bytes": len(line),
                      "model_text_utf8_bytes": sum(len(t.encode("utf-8")) for t in text),
                      "actual_client_tokens": None, "token_estimate": None})
        return value

    try:
        rpc({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-11-25", "capabilities": {},
            "clientInfo": {"name": "MaxHeadRoom-E8-field", "version": "1"}}}, "initialize")
        process.stdin.write(b'{"jsonrpc":"2.0","method":"notifications/initialized"}\n')
        process.stdin.flush()
        catalog = rpc({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}}, "tools-list")
        tool = next(t for t in catalog["result"]["tools"] if t["name"] == "workspace_query")
        assert "resolverEvidenceCapabilities" in tool, "v2 not advertised; no fallback"
        request = dict(request, id=3, jsonrpc="2.0")
        response = rpc(request, "absent-discovery")
        save(out / "query-disposition.json", {"has_error": "error" in response,
             "result": response.get("result", {}).get("structuredContent")})
    finally:
        process.stdin.close()
        termination = "normal"
        try:
            process.wait(timeout=3)
        except subprocess.TimeoutExpired:
            termination = "forced"
            process.kill()
            process.wait(timeout=2)
        stopped.set()
        sampler.join(timeout=1)
        release()
        release_private()
        stderr.close()
        save(out / "calls.json", calls)
        save(out / "working-set.json", samples)
        save(out / "lifecycle.json", {"exit_code": process.returncode, "termination": termination,
             "private_commit_unavailable": private_error, "sampling_errors": sampling_errors})
        save(out / "after-identities.json", {str(p): sha(p) for p in paths})
        assert before == {str(p): sha(p) for p in paths}, "Configuration/request/executable drift"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("binary", "profile", "launch-directory", "request-json", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--worker", action="store_true", help=argparse.SUPPRESS)
    args = parser.parse_args()
    for name in ("binary", "profile", "launch_directory", "request_json"):
        setattr(args, name, getattr(args, name).resolve(strict=True))
    args.output = args.output.resolve()
    assert sha(args.binary) == EXPECTED, "Use the locally verified E8 candidate; do not substitute/rebuild"
    if args.worker:
        worker(args)
        return
    assert not args.output.exists(), "Fresh receipt path required"
    request = load(args.request_json)
    workspace = Path(request["params"]["arguments"]["workspaceRoot"]).resolve(strict=True)
    assert not args.output.is_relative_to(workspace), "Keep receipts outside application sources"
    spec = importlib.util.spec_from_file_location("bounded", ROOT / "verification/ops-r1/e1/measure.py")
    bounded = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(bounded)
    command = [sys.executable, "-X", "utf8", str(Path(__file__).resolve()), *sys.argv[1:], "--worker"]
    receipt = bounded.bounded(command, args.output, 60, 512)
    receipt["category"] = "E8 one separately authorized live MCP request; not CI, Claude or incident closure"
    receipt["memory_scope"] = "Job committed peak includes launcher and MCP; working-set samples identify MCP PID"
    save(args.output / "receipt.json", receipt)
    if receipt["exit_code"] != 0:
        raise SystemExit(receipt["exit_code"])


if __name__ == "__main__":
    main()
