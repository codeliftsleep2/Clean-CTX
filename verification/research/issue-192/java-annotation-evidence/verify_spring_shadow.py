"""Operator-only Spring compiler-to-catalog trace check through production stdio."""

import argparse
from base64 import b64decode
from functools import partial
import json
from hashlib import file_digest, sha256
import os
from pathlib import Path
import subprocess
import sys
from time import perf_counter_ns

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from verify_http_lifecycle import read_json, save, session, trace_events
from capture_maven import resolve_jars
from verify_spring_registration import compiler_operations


def pin(path):
    with path.open("rb") as file:
        digest = file_digest(file, "sha256").digest()
    return {"path": str(path), "sha256": list(digest)}


def prepare_consumer(output, fixture, enrollment, export, version, *, directory=None, legacy_root=False):
    rows = [
        line.split("\t")
        for line in Path(enrollment["path"]).read_text(encoding="utf-8").splitlines()
    ]
    source, = (row for row in rows if row[0] == "source")
    if Path(b64decode(source[1]).decode("utf-8")).resolve(strict=True) != fixture:
        raise RuntimeError("Capture does not describe the Spring fixture")
    if source[2] != bytes(pin(fixture)["sha256"]).hex():
        raise RuntimeError("Capture source revision differs from the Spring fixture")
    annotation_starts = {
        row[1] for row in rows
        if row[0] == "annotation" and b64decode(row[3]).decode("utf-8") == export
    }
    methods = {}
    for row in rows:
        if row[0] != "method" or row[1] not in annotation_starts:
            continue
        owner, name = (b64decode(field).decode("utf-8") for field in row[4:6])
        parameters = tuple(b64decode(field).decode("utf-8") for field in row[7:])
        key = (owner, name, parameters)
        if key in methods:
            raise RuntimeError(f"Competing compiler witnesses for {key!r}")
        methods[key] = row
    overloads = {
        parameters for owner, name, parameters in methods
        if owner == "OrdersController" and name == "read"
    }
    if overloads != {("int",), ("java.lang.String",)}:
        raise RuntimeError("The Spring fixture must establish distinct compiler witnesses for both read overloads")
    client = output / (directory or f"client-{version}")
    common = client / "node_modules" / "@angular" / "common"
    common.mkdir(parents=True)
    save(common / "package.json", {
        "name": "@angular/common", "version": version,
        "exports": {"./http": {"types": "./http.d.ts"}},
    })
    (common / "http.d.ts").write_text(
        "export declare class HttpClient { get(path: string): unknown; "
        "readNext(options: string, path: string, encoded: string): unknown; }", encoding="utf-8",
    )
    core = common.parent / "core"
    core.mkdir()
    save(core / "package.json", {"name": "@angular/core", "version": version, "types": "index.d.ts"})
    (core / "index.d.ts").write_text(
        "export declare function Injectable(metadata?: unknown): any;", encoding="utf-8",
    )
    save(client / "tsconfig.json", {"compilerOptions": {
        "module": "esnext", "moduleResolution": "bundler", "moduleDetection": "legacy",
        "noLib": True, "types": [],
    }})
    invocation = b"this.http.get('/api/orders/42')"
    next_invocation = b"this.http.readNext('/api/orders/special', '/api/orders/42', '/api/orders/%34%32')"
    root_invocation = b"this.http.get('/legacy')" if legacy_root else b"this.http.get('/api')"
    contents = (
        b"import { HttpClient } from '@angular/common/http';\nexport class OrdersController {\n"
        b"  constructor(private readonly http: HttpClient) {}\n"
        b"  read() { return " + invocation + b"; }\n"
        b"  next() { return " + next_invocation + b"; }\n"
        b"  root() { return " + root_invocation + b"; }\n}\n"
    )
    caller = client / "orders-client.ts"
    caller.write_bytes(contents)
    bindings = []
    for written, action, parameters, service in (
        (invocation, "read", ("int",), "spring-orders"),
        (next_invocation, "read", ("int",), "spring-orders"),
        (root_invocation, "root", (), "spring-root"),
    ):
        method = methods[("OrdersController", action, parameters)]
        start = contents.index(written)
        bindings.append({
            "consumer": {"source": str(caller), "source_hash": sha256(contents).hexdigest(),
                         "start": start, "end": start + len(written)},
            "destination": {"source": str(fixture), "source_hash": source[2],
                            "start": int(method[2]), "end": int(method[3]),
                            "name": b64decode(method[5]).decode("utf-8"), "kind": "method_declaration"},
            "project": str(fixture.parent), "domain_revision": 1, "service": service,
        })
    return client, bindings


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for argument in ("binary", "capture", "output"):
        parser.add_argument("--" + argument, type=Path, required=True)
    parser.add_argument("--binary-sha256")
    parser.add_argument("--registration-receipt", type=Path)
    args = parser.parse_args()
    here = Path(__file__).resolve().parent
    root = here.parents[3]
    output = args.output.resolve()
    if not output.is_relative_to(root / "target"):
        raise ValueError("Use a fresh output directory under repository target")
    output.mkdir(parents=True)
    receipt = output / "receipt.json"
    print(f"Spring shadow receipt: {receipt}", flush=True)
    save(receipt, {"status": "pending"})
    request_timings = []
    try:
        verify(args, here, root, output, receipt, request_timings)
    except Exception as error:
        partial_receipt = read_json(receipt)
        partial_receipt.update(
            status="failed", failure_type=type(error).__name__, failure=str(error),
            request_timings=request_timings,
        )
        save(receipt, partial_receipt)
        raise


def enroll_fixture_registration(receipt_path, fixture, capture, output, dependencies, native_inputs):
    proof = read_json(receipt_path)
    if proof["status"] != "pass" or proof["scope"] != "controlled-spring-mvc-registration":
        raise ValueError("Expected a passing controlled Spring registration receipt")
    registry = receipt_path.parent / "registrations.tsv"
    runtime_classpath = receipt_path.parent / "runtime-classpath.txt"
    classpath_bytes = runtime_classpath.read_bytes()
    classpath_revision = sha256(classpath_bytes).hexdigest()
    if (classpath_revision != proof["classpath_report_sha256"]
            or native_inputs.setdefault(runtime_classpath, classpath_revision) != classpath_revision):
        raise ValueError("Spring registration receipt disagrees with the runtime classpath report")
    runtime_archives = resolve_jars(classpath_bytes)
    registration_inputs = {}
    for spelling, revision in proof["inputs"].items():
        path = Path(spelling).resolve(strict=True)
        archive = runtime_archives.get(path)
        current = archive["sha256"] if archive is not None else bytes(pin(path)["sha256"]).hex()
        if path in registration_inputs or current != revision or native_inputs.setdefault(path, revision) != revision:
            raise ValueError(f"Duplicate or stale Spring registration input: {path}")
        registration_inputs[path] = revision
    if any(path not in registration_inputs for path in runtime_archives):
        raise ValueError("A runtime classpath entry is absent from the Spring registration receipt")
    registry_bytes = registry.read_bytes()
    registry_revision = sha256(registry_bytes).hexdigest()
    rows = [line.split("\t") for line in registry_bytes.decode("utf-8").splitlines()]
    observed_rows = [row[1:] for row in rows if row[0] == "mapping"]
    runtimes = [b64decode(row[1], validate=True).decode("utf-8") for row in rows if row[0] == "runtime"]
    observed_origins = [(row[1], str(Path(b64decode(row[2], validate=True).decode("utf-8")).resolve(strict=True)))
                        for row in rows if row[0] == "origin"]
    expected_origins = {
        name: origin["archive"] for name, origin in proof["runtime_class_origins"].items()
    }
    for origin in proof["runtime_class_origins"].values():
        archive = runtime_archives.get(Path(origin["archive"]))
        if archive is None or any(archive[key] != origin[key] for key in ("artifact", "version", "sha256")):
            raise ValueError("A loaded Spring class origin disagrees with the resolved runtime classpath")
    if (registry_revision != proof["registrations_sha256"]
            or observed_rows != proof["registrations"]
            or runtimes != [proof["jvm_runtime_version"]]
            or len(observed_origins) != len(expected_origins)
            or dict(observed_origins) != expected_origins
            or native_inputs.setdefault(registry, registry_revision) != registry_revision):
        raise ValueError("Spring registration receipt disagrees with the captured JVM registry")
    original = capture / "annotation-capture.tsv"
    image = receipt_path.parent / "image" / "OrdersController.class"
    config = fixture.with_name("pom.xml")
    compiler_hash = native_inputs[original]
    target = "issue-192-controlled-spring-main"
    inventory = read_json(capture / "maven-main-source-inventory.json")
    if inventory["compiler_capture_sha256"] != compiler_hash or inventory["sources"] != [
        {"file_path": str(fixture), "source_hash": native_inputs[fixture]},
    ]:
        raise ValueError("Registry evidence is outside the captured fixture target")
    dependencies["evaluated_target"] = dict(identity=target, sources=inventory["sources"])
    operations, _ = compiler_operations(original, fixture)
    declarations = {
        (row["binary_owner"], row["method"], row["jvm_descriptor"]): row
        for row in proof["declarations"]
    }
    if (len(declarations) != len(proof["declarations"]) or declarations.keys() != operations.keys()
            or any((row["start_byte"], row["end_byte"]) != operations[key]
                   or Path(row["source"]) != fixture or row["source_sha256"] != native_inputs[fixture]
                   for key, row in declarations.items())):
        raise ValueError("Spring registration declarations disagree with the javac capture")
    registrations = []
    for owner, name, descriptor, method, route in proof["registrations"]:
        row = declarations[owner, name, descriptor]
        registrations.append(dict(
            binary_owner=owner, method_name=name, descriptor=descriptor, method=method, route_template=route,
            declaration=dict(source=row["source"], source_hash=row["source_sha256"],
                             start=row["start_byte"], end=row["end_byte"], name=name, kind="method_declaration"),
            image=dict(file_path=str(image), source_hash=native_inputs[image]),
            runtime_configuration=dict(file_path=str(config), source_hash=native_inputs[config]),
        ))
    path = output / "jvm-fixture-deployment.json"
    registry_copy = output / "jvm-runtime-registry.tsv"
    registry_copy.write_bytes(registry_bytes)
    native_inputs[registry_copy] = registry_revision
    runtime_paths = {registry_copy, runtime_classpath, *runtime_archives}
    save(path, dict(schema=1, service="spring-orders", target=target,
                    compiler_capture_sha256=compiler_hash, registrations=registrations,
                    runtime_witnesses=[dict(file_path=str(item), source_hash=native_inputs[item])
                                       for item in sorted(runtime_paths)]))
    return pin(path)


def reference_packages():
    domain = dict(schema=1, operator_abi=1, namespace="http-domain", revision=1,
                  http_domain="fixed_segments", descriptors=[], rules=[])
    descriptor = dict(name="fixture-spring:read", revision=1, subject="declaration",
                      cardinality="unique_per_slot", output={"http_endpoint": {"domain_revision": 1}})
    rule = {
        "id": "read", "native_package": "org.springframework:spring-web",
        "export": "org.springframework.web.bind.annotation.GetMapping",
        "descriptor": descriptor["name"], "descriptor_revision": 1,
        "claim": json.dumps({"method": "GET", "path_members": ["path", "value"], "empty_default_path": True}),
        "recognition": [[
            {"atom": {"kind": "package_export"}, "negated": False},
            {"atom": {"kind": "exact_version", "value": "6.1.4"}, "negated": False},
        ]],
    }
    equivalent_descriptor = dict(descriptor, name="fixture-spring:read-equivalent")
    equivalent_rule = dict(rule, id="read-equivalent", descriptor=equivalent_descriptor["name"])
    future_rule = dict(
        rule, id="create", export="org.springframework.web.bind.annotation.PostMapping",
        claim=json.dumps({"method": "POST", "path_members": ["path", "value"]}),
        recognition=[[
            {"atom": {"kind": "package_export"}, "negated": False},
            {"atom": {"kind": "exact_version", "value": "7.0.0"}, "negated": False},
        ]],
    )
    type_descriptor = dict(descriptor, name="fixture-spring:type-prefix")
    type_rule = dict(
        rule, id="type-mapping", export="org.springframework.web.bind.annotation.RequestMapping",
        descriptor=type_descriptor["name"],
        claim=json.dumps({
            "method": "GET", "path_members": ["path", "value"],
            "target": "type_prefix", "allow_equal_path_aliases": True,
        }),
    )
    package = dict(schema=1, operator_abi=1, namespace="fixture-spring", revision=1,
                   descriptors=[descriptor, equivalent_descriptor, type_descriptor],
                   rules=[rule, equivalent_rule, future_rule, type_rule])
    consumer = dict(
        schema=1, operator_abi=1, namespace="fixture-angular", revision=1,
        descriptors=[{
            "name": "fixture-angular:read", "revision": 1, "subject": "invocation",
            "cardinality": "unique_per_slot",
            "output": {"http_consumer_to_endpoint": {"domain_revision": 1, "destination": "declaration"}},
        }],
        rules=[{
            "id": "read", "native_package": "@angular/common", "export": "HttpClient.get",
            "descriptor": "fixture-angular:read", "descriptor_revision": 1,
            "claim": json.dumps({"method": "GET", "path_argument": 0}),
            "recognition": [[
                {"atom": {"kind": "package_export"}, "negated": False},
                {"atom": {"kind": "exact_version", "value": "20.1.2"}, "negated": False},
            ]],
        }],
    )
    consumer["descriptors"].append(dict(
        consumer["descriptors"][0], name="fixture-angular:read-equivalent",
    ))
    consumer["rules"].append(dict(
        consumer["rules"][0], id="read-equivalent", descriptor="fixture-angular:read-equivalent",
    ))
    return domain, package, consumer


def verify(args, here, root, output, receipt, request_timings):
    fixture = here / "spring-fixture" / "OrdersController.java"
    binary = args.binary.resolve(strict=True)
    capture = args.capture.resolve(strict=True)
    launch = output / "launch"
    launch.mkdir()
    save(launch / ".clean-ctx.json", {
        "additional_roots": [str(fixture.parent)],
        "cbm": {"enabled": False, "auto_launch": False},
        "proxy": {"auto_start": False},
        "cache": {"enabled": False},
        "persistence": {"enabled": False},
    })
    enrollment = read_json(capture / "java-capture-enrollment.json")
    compiler_pin = {"path": enrollment["path"], "sha256": enrollment["sha256"]}
    dependency_pin = enrollment["resolved_dependencies"]
    compiler_bytes = Path(compiler_pin["path"]).read_bytes()
    dependency_bytes = Path(dependency_pin["path"]).read_bytes()
    if (list(sha256(compiler_bytes).digest()) != compiler_pin["sha256"]
            or list(sha256(dependency_bytes).digest()) != dependency_pin["sha256"]):
        raise RuntimeError("Capture pin changed before verification")
    if not compiler_bytes.startswith((b"schema\t6\t", b"schema\t7\t", b"schema\t8\t")):
        raise RuntimeError("This Spring scenario requires a schema 6, 7 or 8 javac capture")
    compiler_receipt = output / "annotation-capture.tsv"
    compiler_receipt.write_bytes(compiler_bytes)
    resolved = output / "resolved-dependencies.json"
    resolved.write_bytes(dependency_bytes)
    dependencies = json.loads(dependency_bytes)
    native_inputs = {}
    for name, revision in [
        *((item["file_path"], item["source_hash"]) for item in dependencies["inputs"]),
        *((item["archive"], item["sha256"]) for item in dependencies["dependencies"]),
        *(
            (b64decode(fields[1], validate=True).decode("utf-8"), fields[2])
            for fields in (line.split("\t") for line in compiler_bytes.decode("utf-8").splitlines())
            if fields[0] in {"source", "peer", "classpath"}
        ),
    ]:
        path = Path(name).resolve(strict=True)
        if native_inputs.setdefault(path, revision) != revision:
            raise RuntimeError(f"Conflicting Spring capture revisions for {path}")
    enrollment = dict(
        compiler_pin, path=str(compiler_receipt),
        resolved_dependencies=dict(dependency_pin, path=str(resolved)),
    )
    if args.registration_receipt:
        enrollment["deployment"] = enroll_fixture_registration(
            args.registration_receipt.resolve(strict=True), fixture, capture, output, dependencies, native_inputs,
        )
        save(resolved, dependencies)
        enrollment["resolved_dependencies"] = pin(resolved)

    domain, package, consumer = reference_packages()
    rule, _, future_rule, type_rule = package["rules"]
    descriptor, equivalent_descriptor, _ = package["descriptors"]
    client, bindings = prepare_consumer(output, fixture, enrollment, rule["export"], "20.1.2")
    client_21, bindings_21 = prepare_consumer(output, fixture, enrollment, rule["export"], "21.0.0")
    binding, next_binding, root_binding = bindings
    binding_21 = dict(bindings_21[0], service="spring-orders-angular21")
    consumer_21_rule = dict(
        consumer["rules"][0], id="read-angular21", descriptor="enterprise-angular21:read",
        recognition=[[
            {"atom": {"kind": "package_export"}, "negated": False},
            {"atom": {"kind": "exact_version", "value": "21.0.0"}, "negated": False},
        ]],
    )
    enterprise = dict(
        consumer, namespace="enterprise-angular21",
        descriptors=[dict(consumer["descriptors"][0], name="enterprise-angular21:read")],
        rules=[consumer_21_rule],
    )
    files = []
    approved = []
    for definition in (domain, package, consumer):
        path = output / (definition["namespace"] + ".json")
        save(path, definition)
        files.extend(["--package", str(path)])
        approved.append({
            "revision": {"namespace": definition["namespace"], "revision": definition["revision"]},
            "sha256": pin(path)["sha256"],
        })
    enterprise_file = output / "enterprise-angular21.json"
    save(enterprise_file, enterprise)
    enterprise_revision = {"namespace": enterprise["namespace"], "revision": enterprise["revision"]}
    delegated = output / "enterprise-approvals.json"
    save(delegated, {"schema": 1, "approved": [{
        "revision": enterprise_revision, "sha256": pin(enterprise_file)["sha256"],
    }]})
    files.extend(["--package", str(enterprise_file)])
    profile = output / "semantic-shadow.json"
    save(profile, dict(
        schema=1, workspace=str(root), database=str(output / "catalog.sqlite"), expected_epoch=1,
        expected_packages=[*(entry["revision"] for entry in approved), enterprise_revision],
        approved=approved, revoked=[],
        delegates=[{"approval_file": str(delegated), "namespaces": [enterprise["namespace"]],
                    "native_packages": ["@angular/common"]}],
        max_packages=6, max_package_bytes=16384, max_candidates_per_key=8, max_expression_nodes=8,
        java_capture=enrollment, http_bindings=[*bindings, binding_21],
    ))
    env = dict(os.environ, CLEAN_CTX_PROJECT_ROOT=str(launch),
               CLEAN_CTX_SEMANTIC_SHADOW_PROFILE=str(profile), CLEAN_CTX_LOG_FORMAT="json",
               CLEAN_CTX_LOG_FILTER="warn,clean_ctx::semantic_java=trace,clean_ctx::semantic_http=trace")
    for key in ("CLEAN_CTX_SEMANTIC_SHADOW_RELOAD_TICKET", "CLEAN_CTX_PCG_DOCUMENT_PROFILE"):
        env.pop(key, None)
    fixed_paths = [
        binary, fixture, Path(enrollment["path"]), resolved, enterprise_file, delegated,
        *(project / name for project in (client, client_21) for name in (
            "orders-client.ts", "tsconfig.json", "node_modules/@angular/common/package.json",
            "node_modules/@angular/common/http.d.ts", "node_modules/@angular/core/package.json",
            "node_modules/@angular/core/index.d.ts",
        )),
    ]
    fixed_paths = list(dict.fromkeys([*fixed_paths, *native_inputs]))
    fixed_inputs = {str(path): bytes(pin(path)["sha256"]).hex() for path in fixed_paths}
    for path, revision in native_inputs.items():
        if fixed_inputs[str(path)] != revision:
            raise RuntimeError(f"Spring compiler input changed before verification: {path}")
    binary_hash = fixed_inputs[str(binary)]
    if args.binary_sha256 and binary_hash != args.binary_sha256.lower():
        raise RuntimeError("Clean-CTX executable differs from the focused build receipt")
    save(receipt, {"status": "pending", "binary_sha256": binary_hash, "fixed_inputs": fixed_inputs})
    activations = []
    measured_session = partial(session, timings=request_timings)

    def activate(configuration, package_args, initialize=False):
        epoch = configuration["expected_epoch"]
        enrollment_copy = output / f"catalog-epoch-{epoch}.profile.json"
        save(enrollment_copy, configuration)
        save(profile, configuration)
        log_path = output / f"catalog-epoch-{epoch}.log"
        command = [str(binary), "semantic-shadow-catalog", "--profile", str(profile)]
        if initialize:
            command.append("--initialize")
        with log_path.open("wb") as log:
            started = perf_counter_ns()
            subprocess.run(
                [*command, *package_args], cwd=launch, env=env, stdout=log,
                stderr=subprocess.STDOUT, timeout=120, check=True,
            )
            duration_ns = perf_counter_ns() - started
        if f"Activated shadow catalog epoch {epoch}." not in log_path.read_text(encoding="utf-8"):
            raise RuntimeError(f"Catalog CLI did not confirm epoch {epoch}")
        activations.append({
            "epoch": epoch, "profile": pin(enrollment_copy), "log": pin(log_path),
            "installed": [pin(Path(path)) for path in package_args[1::2]],
            "active_revisions": configuration["expected_packages"],
            "cli_duration_ns": duration_ns,
            "initializes_catalog": initialize,
        })
        save(receipt, {"status": "pending", "binary_sha256": binary_hash,
                       "fixed_inputs": fixed_inputs, "activations": activations})

    activate(read_json(profile), files, initialize=True)
    arguments = dict(workspaceRoot=str(fixture.parent), filePath=str(fixture), fidelity="high")
    with measured_session(binary, launch, env, output, "current") as call:
        call("provide_code_context", arguments)
    events = list(trace_events(output, "current"))
    joined = [
        event for event in events if event.get("message") == "Javac annotation joined to enrolled resolved dependency"
        and event.get("annotation") == rule["export"]
    ]
    starts = {event.get("start") for event in joined}
    methods = [
        event for event in events if event.get("message") == "Java HTTP method catalog comparison"
        and event.get("annotation_start") in starts
    ]
    if len(joined) != 3 or any(
        event.get("artifact") != rule["native_package"] or event.get("version") != "6.1.4"
        for event in joined
    ):
        raise RuntimeError("Production did not join the exact Spring annotation to its resolved version")
    type_annotations = [
        event for event in events if event.get("message") == "Admitted javac annotation occurrence"
        and event.get("annotation") == type_rule["export"]
    ]
    if len(type_annotations) != 1 or "OrdersController" not in type_annotations[0].get("type_owner", ""):
        raise RuntimeError("Production did not retain the compiler-owned Spring type annotation")
    if {event.get("descriptor") for event in methods} != {descriptor["name"], equivalent_descriptor["name"]} or any(
        event.get("method") != "Some(Get)" or not event.get("route_qualified")
        for event in methods
    ):
        raise RuntimeError("Production did not resolve both equivalent endpoint catalog claims")
    if {(event.get("annotation_start"), event.get("descriptor")) for event in methods} != {
        (start, name) for start in starts for name in (descriptor["name"], equivalent_descriptor["name"])
    }:
        raise RuntimeError("Catalog claim lost its exact occurrence")
    projection_work = [
        event for event in events if event.get("message") == "Java HTTP endpoint projection work"
        and event.get("annotation_start") in starts
    ]
    if {(event.get("annotation_start"), event.get("route_selections")) for event in projection_work} != {
        (start, 1) for start in starts
    }:
        raise RuntimeError("Equivalent Spring descriptors must share the written route selection")
    composition_env = dict(env, CLEAN_CTX_LOG_FILTER="warn,clean_ctx::semantic_http=trace")
    with measured_session(binary, launch, composition_env, output, "cross-project") as call:
        query = {"workspaceRoot": str(client), "type": "find_entities", "name": "OrdersController"}
        query_21 = dict(query, workspaceRoot=str(client_21))
        call("workspace_query", query)
    with measured_session(binary, launch, composition_env, output, "cross-project-angular21") as call:
        call("workspace_query", query_21)
    comparisons = [
        event for event in trace_events(output, "cross-project")
        if event.get("message") == "HTTP artifact candidate comparison"
        and event.get("service") == "spring-orders"
    ]
    potential = [
        event for event in comparisons
        if event.get("outcome") == "Potential" and event.get("service") == "spring-orders"
    ]
    if (len({event.get("profile_origins") for event in potential}) != 2
            or {event.get("invocation_start") for event in comparisons} != {binding["consumer"]["start"]}):
        raise RuntimeError("Production hydration did not compare the authorized Angular and Spring projects")
    corroboration = [
        event for event in trace_events(output, "cross-project")
        if event.get("message") == "JVM registration corroborates artifact candidate"
    ]
    if args.registration_receipt and {
        (event["service"], event["method"], event["action_start"]) for event in corroboration
    } != {("spring-orders", "GET", binding["destination"]["start"])}:
        raise RuntimeError("Expected JVM corroboration for the exact Spring operation")
    if args.registration_receipt:
        coverage = [
            event.get("complete") for event in trace_events(output, "cross-project")
            if event.get("message") == "JVM target capture coverage"
        ]
        if not coverage or any(value is not True for value in coverage):
            raise RuntimeError("Expected complete compiler capture coverage for the fixture target")
        service_coverage = [
            event.get("complete") for event in trace_events(output, "cross-project")
            if event.get("message") == "JVM service registration coverage"
        ]
        if not service_coverage or any(value is not False for value in service_coverage):
            raise RuntimeError("The controlled registry cannot prove deployed service coverage")
        if any(event.get("deployment_proof_ready") is not False for event in comparisons):
            raise RuntimeError("The controlled registry produced durable destination proof")
        deployment_path = Path(enrollment["deployment"]["path"])
        deployment_bytes = deployment_path.read_bytes()
        registry_copy = output / "jvm-runtime-registry.tsv"
        registry_bytes = registry_copy.read_bytes()
        try:
            registry_copy.write_bytes(registry_bytes + b"\n")
            with measured_session(binary, launch, composition_env, output, "stale-jvm-registration") as call:
                call("workspace_query", query)
        finally:
            registry_copy.write_bytes(registry_bytes)
        stale_events = list(trace_events(output, "stale-jvm-registration"))
        if any(event.get("message") == "JVM registration corroborates artifact candidate" for event in stale_events):
            raise RuntimeError("A stale JVM registry witness corroborated an endpoint")
        stale_comparisons = [event for event in stale_events
                             if event.get("message") == "HTTP artifact candidate comparison"
                             and event.get("service") == "spring-orders"]
        if not any(event.get("outcome") == "Potential" for event in stale_comparisons):
            raise RuntimeError("Stale deployment evidence suppressed the independent Java candidate")
        if any(event.get("deployment_proof_ready") is not False for event in stale_comparisons):
            raise RuntimeError("A stale JVM registry witness produced durable destination proof")
        original = read_json(profile)
        for scenario in ("overlapping-jvm-template", "duplicate-normalized-jvm-template"):
            alternate = output / f"{scenario}.json"
            runtime = json.loads(deployment_bytes)
            destination_rows = [
                row for row in runtime["registrations"]
                if row["declaration"]["start"] == binding["destination"]["start"]
            ]
            if not destination_rows:
                raise RuntimeError("Runtime refusal controls require the exact bound operation")
            if scenario == "overlapping-jvm-template":
                for row in destination_rows:
                    row["route_template"] = row["route_template"].replace("/api/orders/", "/api/{collection}/")
            else:
                runtime["registrations"].extend(
                    dict(row, route_template=row["route_template"].removeprefix("/"))
                    for row in destination_rows
                )
            save(alternate, runtime)
            try:
                save(profile, dict(original, java_capture=dict(enrollment, deployment=pin(alternate))))
                with measured_session(binary, launch, composition_env, output, scenario) as call:
                    call("workspace_query", query)
            finally:
                save(profile, original)
            events = list(trace_events(output, scenario))
            if any(event.get("message") == "JVM registration corroborates artifact candidate"
                   for event in events) or not any(
                event.get("message") == "HTTP artifact candidate comparison"
                and event.get("service") == "spring-orders" and event.get("outcome") == "Potential"
                for event in events
            ):
                raise RuntimeError(f"{scenario} must preserve only the potential match")
    destination_provenance = [
        event for event in trace_events(output, "cross-project")
        if event.get("message") == "HTTP artifact destination catalog provenance"
        and event.get("service") == "spring-orders"
    ]
    method_annotations = [
        event for event in events
        if event.get("message") == "Admitted javac annotation occurrence"
        and event.get("annotation") == rule["export"]
    ]
    reference_hashes = {
        dependency["sha256"] for dependency in read_json(resolved)["dependencies"]
        if dependency["artifact"] == rule["native_package"] and dependency["version"] == "6.1.4"
    }
    expected_proofs = {
        "method": (rule["export"], ("read", "read-equivalent"), method_annotations),
        "type_prefix": (type_rule["export"], ("type-mapping",), type_annotations),
    }
    destination = binding["destination"]
    if {event["recipe_target"] for event in destination_provenance} != expected_proofs.keys():
        raise RuntimeError("The selected endpoint lost equivalent method or type-prefix provenance")
    for event in destination_provenance:
        export, rule_ids, native_events = expected_proofs[event["recipe_target"]]
        if (Path(event["source"]).resolve() != fixture
                or event["source_revision"] != destination["source_hash"]
                or event["action_start"] != destination["start"]
                or event["binary_type"] != "OrdersController"
                or json.loads(event["erased_parameters"]) != ["int"]
                or event["jvm_descriptor"] != "(I)Ljava/lang/String;"
                or event["annotation"] != export
                or event["artifact"] != rule["native_package"] or event["version"] != "6.1.4"
                or event["reference_sha256"] not in reference_hashes
                or not any(
                    (event["annotation_start"], event["annotation_end"], event["annotation_class_hash"])
                    == (native["start"], native["end"], native["annotation_class_hash"])
                    for native in native_events
                )
                or not all(f'rule: "{rule_id}"' in event["profile_origins"] for rule_id in rule_ids)):
            raise RuntimeError("The selected endpoint provenance did not match the admitted native witness")
    partitions = [
        event for event in trace_events(output, "cross-project")
        if event.get("message") == "HTTP shadow artifact candidate partition"
        and event.get("service") == "spring-orders"
    ]
    if len(partitions) != 2 or {(event.get("arity"), event.get("candidates")) for event in partitions} != {
        ("Some(3)", "Some(4)"), ("None", "Some(0)"),
    }:
        raise RuntimeError("Expected four fixed Spring routes and an observed empty unqualified partition")
    java_work = [
        event for event in trace_events(output, "cross-project")
        if event.get("message") == "Java HTTP candidate work" and event.get("indexes_built", 0)
    ]
    if not java_work or any(event["capture_validations"] != 1 for event in java_work):
        raise RuntimeError("Each Spring candidate operation must validate its pinned capture once")
    default_routes = [
        event for event in trace_events(output, "cross-project")
        if event.get("message") == "HTTP artifact candidate comparison"
        and event.get("service") == "spring-root"
    ]
    if {(event.get("outcome"), event.get("invocation_start"), event.get("action_start"))
            for event in default_routes} != {
        ("Potential", root_binding["consumer"]["start"], root_binding["destination"]["start"]),
    }:
        raise RuntimeError("The empty method default must compose with the witnessed type prefix")

    # The ancestor directory is authorized and contains the source, but has no
    # acquired project receipt for this binding.
    original_profile = read_json(profile)
    wrong_project = dict(original_profile, http_bindings=[
        dict(binding, project=str(fixture.parent.parent)),
    ])
    try:
        save(profile, wrong_project)
        with measured_session(binary, launch, composition_env, output, "wrong-project") as call:
            call("workspace_query", query)
    finally:
        save(profile, original_profile)
    wrong_project_events = list(trace_events(output, "wrong-project"))
    wrong_project_comparisons = [
        event for event in wrong_project_events
        if event.get("message") == "HTTP artifact candidate comparison"
        and event.get("service") == "spring-orders"
    ]
    if {event.get("outcome") for event in wrong_project_comparisons} != {"Incomplete"} or any(
        event.get("message") == "HTTP shadow artifact candidate partition"
        for event in wrong_project_events
    ):
        raise RuntimeError("The Spring candidate index must refuse the wrong project binding")

    original = resolved.read_bytes()
    try:
        resolved.write_bytes(original + b"\n")
        with measured_session(binary, launch, env, output, "stale-version") as call:
            call("provide_code_context", arguments)
        with measured_session(binary, launch, composition_env, output, "stale-cross-project") as call:
            call("workspace_query", query)
    finally:
        resolved.write_bytes(original)
    stale_messages = {event.get("message") for event in trace_events(output, "stale-version")}
    if ("Admitted javac annotation occurrence" not in stale_messages
            or "Java HTTP method catalog comparison" in stale_messages):
        raise RuntimeError("Stale version evidence either suppressed native identity or supplied a catalog claim")
    stale_comparisons = [
        event for event in trace_events(output, "stale-cross-project")
        if event.get("message") == "HTTP artifact candidate comparison"
        and event.get("service") == "spring-orders"
    ]
    if {event.get("outcome") for event in stale_comparisons} != {"Incomplete"}:
        raise RuntimeError("Stale Spring coverage must report incomplete evidence")

    # Keep dependency evidence internally consistent while changing only
    # the compiler witness for the selected source revision.
    stale_capture = output / "stale-source-capture.tsv"
    captured_source_hash = binding["destination"]["source_hash"]
    different_source_hash = sha256(fixture.read_bytes() + b"\n").hexdigest()
    capture_rows = Path(enrollment["path"]).read_bytes().splitlines(keepends=True)
    if not capture_rows[1].startswith(b"source\t") or captured_source_hash.encode() not in capture_rows[1]:
        raise RuntimeError("The Java capture does not describe the bound source revision")
    capture_rows[1] = capture_rows[1].replace(captured_source_hash.encode(), different_source_hash.encode())
    stale_capture.write_bytes(b"".join(capture_rows))
    stale_dependencies = output / "stale-source-dependencies.json"
    stale_pin = pin(stale_capture)
    save(stale_dependencies, dict(
        read_json(resolved), compiler_capture_sha256=bytes(stale_pin["sha256"]).hex(),
    ))
    try:
        save(profile, dict(original_profile, java_capture=dict(
            stale_pin, resolved_dependencies=pin(stale_dependencies),
        )))
        with measured_session(binary, launch, env, output, "stale-source") as call:
            call("provide_code_context", arguments)
        with measured_session(binary, launch, composition_env, output, "stale-source-composition") as call:
            call("workspace_query", query)
    finally:
        save(profile, original_profile)
    stale_source_events = list(trace_events(output, "stale-source"))
    if any(event.get("message") in {
        "Admitted javac annotation occurrence",
        "Java HTTP method catalog comparison",
    } for event in stale_source_events):
        raise RuntimeError("A stale source capture must supply neither native identity nor a catalog claim")
    stale_source_composition = list(trace_events(output, "stale-source-composition"))
    stale_source_outcomes = [
        event for event in stale_source_composition
        if event.get("message") == "HTTP artifact candidate comparison"
        and event.get("service") == "spring-orders"
    ]
    if {event["outcome"] for event in stale_source_outcomes} != {"Incomplete"} or any(
        event.get("message") == "HTTP shadow artifact candidate partition"
        for event in stale_source_composition
    ):
        raise RuntimeError("A stale source capture must be refused before Spring partition lookup")

    configuration = read_json(profile)

    def activate_revisions(*definitions):
        configuration["expected_epoch"] += 1
        package_args = []
        for definition in definitions:
            definition["revision"] += 1
            revision = definition["revision"]
            namespace = definition["namespace"]
            revised_file = output / f"{namespace}-v{revision}.json"
            save(revised_file, definition)
            revised_revision = {"namespace": namespace, "revision": revision}
            configuration["expected_packages"] = [
                revised_revision if item["namespace"] == namespace else item
                for item in configuration["expected_packages"]
            ]
            if revised_revision not in configuration["expected_packages"]:
                configuration["expected_packages"].append(revised_revision)
            configuration["approved"].append({
                "revision": revised_revision, "sha256": pin(revised_file)["sha256"],
            })
            package_args.extend(["--package", str(revised_file)])
        activate(configuration, package_args)

    type_claim = type_rule["claim"]
    type_rule["claim"] = json.dumps(dict(json.loads(type_claim), method="POST"))
    activate_revisions(package)
    with measured_session(binary, launch, composition_env, output, "type-mapping") as call:
        call("workspace_query", query)
    type_mapping = [
        event for event in trace_events(output, "type-mapping")
        if event.get("message") == "HTTP artifact candidate comparison"
        and event.get("service") == "spring-orders"
    ]
    if {(event.get("catalog_epoch"), event.get("outcome")) for event in type_mapping} != {(2, "UnqualifiedRoute")}:
        raise RuntimeError("The incompatible type mapping must leave the method route unqualified")

    # Revision 3 makes the previously inapplicable rule relevant to this capture.
    future_recognition = future_rule["recognition"]
    future_rule["recognition"] = rule["recognition"]
    activate_revisions(package)
    with measured_session(binary, launch, composition_env, output, "uncovered-demand") as call:
        call("workspace_query", query)
    uncovered_events = list(trace_events(output, "uncovered-demand"))
    uncovered = [
        event for event in uncovered_events
        if event.get("message") == "HTTP artifact candidate comparison"
        and event.get("service") == "spring-orders"
    ]
    if {(event.get("catalog_epoch"), event.get("outcome")) for event in uncovered} != {(3, "Incomplete")}:
        raise RuntimeError("The revised catalog must qualify its uncovered native annotation demand")
    uncovered_work = [
        event for event in uncovered_events if event.get("message") == "Java HTTP candidate work"
    ]
    if not uncovered_work or any(event["capture_validations"] != 0 for event in uncovered_work):
        raise RuntimeError("Uncovered Java demands must refuse before revalidating compiler inputs")

    # Reuse the same native consumer source. The catalog alone transfers
    # recognition from get(path) to readNext(options, path).
    future_rule["recognition"] = future_recognition
    type_rule["claim"] = type_claim
    consumer["rules"] = [dict(
        consumer["rules"][0], id="read-next", export="HttpClient.readNext",
        claim=json.dumps({"method": "GET", "path_argument": 1}),
    )]
    activate_revisions(package, consumer)
    with measured_session(binary, launch, composition_env, output, "new-api") as call:
        call("workspace_query", query)
    with measured_session(binary, launch, composition_env, output, "new-api-angular21") as call:
        call("workspace_query", query_21)
    new_api = [
        event for event in trace_events(output, "new-api")
        if event.get("message") == "HTTP artifact candidate comparison"
        and event.get("service") == "spring-orders"
    ]
    if {(event.get("catalog_epoch"), event.get("outcome"), event.get("invocation_start")) for event in new_api} != {
        (4, "Potential", next_binding["consumer"]["start"]),
    } or any("read-next" not in event.get("profile_origins", "") for event in new_api):
        raise RuntimeError("The same executable must switch to the new API and argument recipe")
    preserved = {}
    preserved_partition_work = {}
    for label, epoch in (("cross-project-angular21", 1), ("new-api-angular21", 4)):
        events = list(trace_events(output, label))
        outcomes = [
            event for event in events
            if event.get("message") == "HTTP artifact candidate comparison"
            and event.get("service") == "spring-orders-angular21"
        ]
        if {(event.get("catalog_epoch"), event.get("outcome"), event.get("framework_version"),
             event.get("invocation_start")) for event in outcomes} != {
            (epoch, "Potential", "21.0.0", binding_21["consumer"]["start"]),
        } or any(
            "read-angular21" not in event.get("profile_origins", "")
            or enterprise["namespace"] not in event.get("profile_origins", "")
            for event in outcomes
        ):
            raise RuntimeError(f"{label}: Angular 21 must preserve its potential match and origin: {outcomes!r}")
        preserved[label] = outcomes
        preserved_partition_work[label] = sorted(
            (event["method"], event["arity"], event["candidates"])
            for event in events
            if event.get("message") == "HTTP shadow artifact candidate partition"
            and event.get("service") == "spring-orders-angular21"
        )
    if (not preserved_partition_work["cross-project-angular21"]
            or preserved_partition_work["cross-project-angular21"] != preserved_partition_work["new-api-angular21"]):
        raise RuntimeError("The Angular 20 recipe change altered candidate work for the unchanged Angular 21 request")
    consumer["rules"][0]["claim"] = json.dumps({"method": "GET", "path_argument": 0})
    activate_revisions(consumer)
    with measured_session(binary, launch, composition_env, output, "overlapping-routes") as call:
        call("workspace_query", query)
    overlapping = [
        event for event in trace_events(output, "overlapping-routes")
        if event.get("message") == "HTTP artifact candidate comparison"
        and event.get("service") == "spring-orders"
    ]
    if {(event.get("catalog_epoch"), event.get("outcome"), event.get("invocation_start")) for event in overlapping} != {
        (5, "Ambiguous", next_binding["consumer"]["start"]),
    }:
        raise RuntimeError("Overlapping bounded Spring routes must preserve candidate ambiguity")
    consumer["rules"][0]["claim"] = json.dumps({"method": "GET", "path_argument": 2})
    activate_revisions(consumer)
    with measured_session(binary, launch, composition_env, output, "unqualified-path") as call:
        call("workspace_query", query)
    unqualified_events = list(trace_events(output, "unqualified-path"))
    unqualified = [
        event for event in unqualified_events
        if event.get("message") == "HTTP artifact candidate comparison"
        and event.get("service") == "spring-orders"
    ]
    if {(event.get("catalog_epoch"), event.get("outcome"), event.get("invocation_start")) for event in unqualified} != {
        (6, "UnqualifiedPath", next_binding["consumer"]["start"]),
    } or any(
        event.get("message") == "HTTP shadow artifact candidate partition"
        and event.get("service") == "spring-orders"
        for event in unqualified_events
    ):
        raise RuntimeError("The encoded path must remain unqualified without consulting Spring partitions")

    secondary_domain = dict(domain, namespace="http-domain-secondary", revision=1)
    secondary_revision = 2
    for definition in (consumer, package):
        slots = {
            item["name"]: dict(
                item,
                name=item["name"] + "-secondary",
                output={
                    kind: dict(output, domain_revision=secondary_revision)
                    for kind, output in item["output"].items()
                },
            )
            for item in definition["descriptors"]
        }
        if definition is consumer:
            consumer["rules"][0]["claim"] = json.dumps({"method": "GET", "path_argument": 1})
        definition["rules"].extend([
            dict(item, id=item["id"] + "-secondary", descriptor=slots[item["descriptor"]]["name"])
            for item in definition["rules"]
        ])
        definition["descriptors"].extend(slots.values())
    secondary_service = "spring-orders-secondary"
    configuration["http_bindings"].append(
        dict(next_binding, domain_revision=secondary_revision, service=secondary_service)
    )
    activate_revisions(secondary_domain, package, consumer)
    with measured_session(binary, launch, composition_env, output, "dual-domain") as call:
        call("workspace_query", query)
    with measured_session(binary, launch, composition_env, output, "dual-domain-angular21") as call:
        call("workspace_query", query_21)
    dual_events = list(trace_events(output, "dual-domain"))
    dual_comparisons = [
        event for event in dual_events
        if event.get("message") == "HTTP artifact candidate comparison"
        and event.get("service") in {"spring-orders", secondary_service}
    ]
    if {(event["domain_revision"], event["service"], event["outcome"]) for event in dual_comparisons} != {
        (1, "spring-orders", "Potential"), (secondary_revision, secondary_service, "Potential"),
    }:
        raise RuntimeError("Both domain revisions must evaluate the same native Spring destination")
    dual_work = [
        event for event in dual_events
        if event.get("message") == "Java HTTP candidate work" and event.get("indexes_built") == 2
    ]
    if [(event["indexes_built"], event["capture_validations"], event["target_coverage_checks"],
         event["service_inventory_checks"]) for event in dual_work] != [(2, 1, int(bool(args.registration_receipt)), 0)]:
        raise RuntimeError("Two domain indexes must share one operation-local native capture validation")

    unrelated = dict(schema=1, operator_abi=1, namespace="fixture-unrelated", revision=0,
                     descriptors=[], rules=[])
    for definition, native_package, export in (
        (consumer, "@example/unrelated-client", "Client.get"),
        (package, "example:unrelated-server", "example.unrelated.GetMapping"),
    ):
        name = f'fixture-unrelated:{definition["namespace"]}'
        unrelated["descriptors"].append(dict(definition["descriptors"][0], name=name))
        unrelated["rules"].append(dict(
            definition["rules"][0], id=definition["namespace"], descriptor=name,
            native_package=native_package, export=export,
        ))
    unbound_slot = "fixture-unrelated:unbound-domain"
    unrelated["descriptors"].append(dict(
        consumer["descriptors"][0], name=unbound_slot,
        output={"http_consumer_to_endpoint": {
            "domain_revision": secondary_revision, "destination": "declaration",
        }},
    ))
    unrelated["rules"].append(dict(
        consumer_21_rule, id="unbound-domain", descriptor=unbound_slot,
        claim=json.dumps({"method": "GET", "path_argument": 2}),
    ))
    activate_revisions(unrelated)
    with measured_session(binary, launch, composition_env, output, "irrelevant-definitions") as call:
        call("workspace_query", query)
    with measured_session(binary, launch, composition_env, output, "irrelevant-definitions-angular21") as call:
        call("workspace_query", query_21)
    unrelated_events = list(trace_events(output, "irrelevant-definitions"))

    def work_signature(events):
        fields = {
            "HTTP composition work": (
                "literal_selections", "literal_decodes", "invocation_slots", "comparisons",
                "manifest_checks", "reference_checks",
                "indexes_built",
            ),
            "Java HTTP candidate work": (
                "indexes_built", "capture_validations", "target_coverage_checks", "service_inventory_checks",
            ),
            "HTTP shadow artifact candidate partition": (
                "domain_revision", "service", "invocation_start", "method", "arity", "candidates",
                "partition_revision", "runtime_partition_revision",
            ),
            "HTTP artifact candidate comparison": (
                "domain_revision", "service", "invocation_start", "outcome", "profile_origins",
            ),
        }
        return sorted(
            (event["message"], *(event[key] for key in fields[event["message"]]))
            for event in events if event.get("message") in fields
        )

    unrelated_work = work_signature(unrelated_events)
    unrelated_work_21 = work_signature(trace_events(output, "irrelevant-definitions-angular21"))
    baseline_work_21 = work_signature(trace_events(output, "dual-domain-angular21"))
    if work_signature(dual_events) != unrelated_work or not baseline_work_21 or baseline_work_21 != unrelated_work_21:
        raise RuntimeError("Unrelated catalog definitions changed native work or applicable comparison evidence")

    package["rules"].append(dict(
        rule, id="conflicting-read-method",
        claim=json.dumps(dict(json.loads(rule["claim"]), method="POST")),
    ))
    activate_revisions(package)
    with measured_session(binary, launch, composition_env, output, "conflicting-claims") as call:
        call("workspace_query", query)
    conflicting = [
        event for event in trace_events(output, "conflicting-claims")
        if event.get("message") == "HTTP artifact candidate comparison"
        and event.get("service") in {"spring-orders", secondary_service}
    ]
    if {(event["domain_revision"], event["service"], event["outcome"]) for event in conflicting} != {
        (1, "spring-orders", "Ambiguous"),
        (secondary_revision, secondary_service, "Potential"),
    }:
        raise RuntimeError("Conflicting Spring claims must qualify only their applicable domain")

    remaining_slots = {
        item["name"] for item in package["descriptors"]
        if item["output"]["http_endpoint"]["domain_revision"] == secondary_revision
    }
    package["descriptors"] = [
        item for item in package["descriptors"] if item["name"] in remaining_slots
    ]
    package["rules"] = [
        item for item in package["rules"] if item["descriptor"] in remaining_slots
    ]
    activate_revisions(package)
    with measured_session(binary, launch, composition_env, output, "removed-endpoint-dispatch") as call:
        call("workspace_query", query)
    removed_events = list(trace_events(output, "removed-endpoint-dispatch"))
    removed_outcomes = [
        event for event in removed_events
        if event.get("message") == "HTTP artifact candidate comparison"
        and event.get("service") in {"spring-orders", secondary_service}
    ]
    if {(event["domain_revision"], event["service"], event["outcome"]) for event in removed_outcomes} != {
        (1, "spring-orders", "Incomplete"),
        (secondary_revision, secondary_service, "Potential"),
    }:
        raise RuntimeError("Removing one domain's endpoint dispatch must preserve the other domain")

    def partitions_for(events, service):
        return [
            event for event in events
            if event.get("message") == "HTTP shadow artifact candidate partition"
            and event.get("service") == service
        ]

    preserved_partitions = work_signature(partitions_for(dual_events, secondary_service))
    if (partitions_for(removed_events, "spring-orders") or not preserved_partitions
            or work_signature(partitions_for(removed_events, secondary_service)) != preserved_partitions):
        raise RuntimeError("Removing a Spring endpoint dispatch changed unrelated partition work")

    for path in fixed_paths:
        if bytes(pin(path)["sha256"]).hex() != fixed_inputs[str(path)]:
            raise RuntimeError(f"Fixed Spring verification input changed during catalog activation: {path}")
    save(receipt, {
        "status": "pass", "binary_sha256": binary_hash, "catalog_claims": methods,
        "original_capture_pins": {"compiler": compiler_pin, "dependencies": dependency_pin},
        "fixed_inputs": fixed_inputs,
        "activations": activations,
        "request_timings": request_timings,
        "annotations": joined, "stale_version_refused": True,
        "stale_source_refused": True,
        "stale_source_comparisons": stale_source_outcomes,
        "type_annotation": type_annotations[0],
        "spring_projection_work": projection_work,
        "cross_project_comparisons": comparisons,
        "jvm_corroboration": corroboration,
        "cross_project_destination_provenance": destination_provenance,
        "cross_project_partitions": partitions,
        "cross_project_java_candidate_work": java_work,
        "default_route_comparisons": default_routes,
        "wrong_project_comparisons": wrong_project_comparisons,
        "stale_cross_project_comparisons": stale_comparisons,
        "type_mapping_comparisons": type_mapping,
        "uncovered_catalog_demand_comparisons": uncovered,
        "new_api_comparisons": new_api,
        "preserved_angular21_comparisons": preserved,
        "preserved_angular21_partition_work": preserved_partition_work,
        "overlapping_route_comparisons": overlapping,
        "unqualified_path_comparisons": unqualified,
        "dual_domain_comparisons": dual_comparisons,
        "dual_domain_java_candidate_work": dual_work,
        "irrelevant_definition_work": unrelated_work,
        "irrelevant_definition_work_angular21": unrelated_work_21,
        "conflicting_catalog_claim_comparisons": conflicting,
        "removed_catalog_dispatch_comparisons": removed_outcomes,
        "preserved_catalog_partition_work": preserved_partitions,
        "source_sha256": sha256(fixture.read_bytes()).hexdigest(),
    })


if __name__ == "__main__":
    main()
