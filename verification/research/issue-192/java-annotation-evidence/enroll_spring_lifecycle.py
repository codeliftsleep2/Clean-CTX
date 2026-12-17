"""Assemble disposable Spring lifecycle enrollment from current operator receipts."""

import argparse
from base64 import b64decode
from hashlib import sha256
import json
from pathlib import Path
import sys

sys.dont_write_bytecode = True
from verify_spring_shadow import compiler_operations, pin, prepare_consumer, read_json, reference_packages, save


def witness(path):
    return {"file_path": str(path), "source_hash": bytes(pin(path)["sha256"]).hex()}


def read_pin(evidence):
    path = Path(evidence["path"]).resolve(strict=True)
    if pin(path)["sha256"] != evidence["sha256"]:
        raise ValueError(f"Stale enrollment input: {path}")
    return path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("fixture", "registration", "build-observation", "compile-classpath"):
        parser.add_argument("--" + name, type=Path, required=True)
    profile_source = parser.add_mutually_exclusive_group(required=True)
    profile_source.add_argument("--profile", type=Path)
    profile_source.add_argument("--workspace", type=Path)
    parser.add_argument("--capture", type=Path, action="append", required=True)
    args = parser.parse_args()
    fixture = args.fixture.resolve(strict=True)
    profile = read_json(args.profile) if args.profile else None
    workspace = (Path(profile["workspace"]) if profile else args.workspace).resolve(strict=True)
    if not fixture.is_relative_to(workspace / "target"):
        raise ValueError("Expected a disposable fixture under workspace/target")
    output_profile = fixture / "semantic-shadow.json"
    if output_profile.exists():
        raise FileExistsError(f"Choose a fresh lifecycle profile destination: {output_profile}")
    build_path = args.build_observation.resolve(strict=True)
    build_pin = witness(build_path)
    build = read_json(build_path)
    classpath = witness(args.compile_classpath.resolve(strict=True))
    if classpath["source_hash"] != build["compile_classpath_sha256"]:
        raise ValueError("Compile classpath differs from the observed build")
    configuration = witness(Path(build["project_file"]).resolve(strict=True))
    if configuration["source_hash"] != build["project_sha256"]:
        raise ValueError("Project configuration differs from the observed build")
    sources = sorted(
        (witness(Path(row["file_path"]).resolve(strict=True)) for row in build["sources"]),
        key=lambda row: row["file_path"],
    )
    source_paths = {row["file_path"] for row in sources}
    if (build["schema"] != 1 or build["release"] != 21
            or len(source_paths) != len(sources) or len(sources) < 2
            or any(not Path(path).is_relative_to(fixture) for path in source_paths)
            or {(row["file_path"], row["source_hash"]) for row in sources}
            != {(str(Path(row["file_path"]).resolve(strict=True)), row["source_hash"])
                for row in build["sources"]}):
        raise ValueError("Build observation must identify the complete current disposable target")
    membership = sha256(json.dumps(sources, ensure_ascii=False, separators=(",", ":")).encode()).hexdigest()
    runtime_path = args.registration.resolve(strict=True)
    runtime = read_json(runtime_path)
    registry = runtime_path.parent / "registrations.tsv"
    runtime_classpath = runtime_path.parent / "runtime-classpath.txt"
    if (runtime["status"] != "pass" or runtime["scope"] != "controlled-spring-mvc-registration"
            or runtime["build_observation_sha256"] != build_pin["source_hash"]
            or witness(registry)["source_hash"] != runtime["registrations_sha256"]
            or witness(runtime_classpath)["source_hash"] != runtime["classpath_report_sha256"]
            or [row.split("\t")[1:] for row in registry.read_text(encoding="utf-8").splitlines()
                if row.startswith("mapping\t")] != runtime["registrations"]):
        raise ValueError("Runtime receipt does not match the observed registry")
    runtime_inputs = {str(Path(path).resolve(strict=True)): revision
                      for path, revision in runtime["inputs"].items()}
    if any(runtime_inputs.get(row["file_path"]) != row["source_hash"] for row in sources):
        raise ValueError("Runtime compile did not use the same observed sources")
    if runtime_inputs.get(classpath["file_path"]) != classpath["source_hash"]:
        raise ValueError("Runtime compile did not use the observed compile classpath")
    for path, revision in runtime_inputs.items():
        if witness(Path(path))["source_hash"] != revision:
            raise ValueError(f"Stale runtime input: {path}")
    declarations = {(row["binary_owner"], row["method"], row["jvm_descriptor"]): row
                    for row in runtime["declarations"]}
    registrations = []
    for owner, name, descriptor, method, route in runtime["registrations"]:
        row = declarations[owner, name, descriptor]
        source = witness(Path(row["source"]).resolve(strict=True))
        image = witness(runtime_path.parent / "image" / (owner.replace(".", "/") + ".class"))
        if (source["file_path"] not in source_paths or source["source_hash"] != row["source_sha256"]
                or runtime_inputs.get(image["file_path"]) != image["source_hash"]):
            raise ValueError("Registration source or class image differs from the observed runtime")
        registrations.append(dict(
            binary_owner=owner, method_name=name, descriptor=descriptor, method=method, route_template=route,
            declaration=dict(source=source["file_path"], source_hash=source["source_hash"],
                             start=row["start_byte"], end=row["end_byte"], name=name, kind="method_declaration"),
            image=image, runtime_configuration=configuration,
        ))
    captures = {}
    compiler_inputs = {}
    for path in args.capture:
        enrolled = read_json(path)
        compiler = read_pin(enrolled)
        dependencies = read_json(read_pin(enrolled["resolved_dependencies"]))
        compiler_rows = [line.split("\t") for line in compiler.read_text(encoding="utf-8").splitlines()]
        source_line, = (row for row in compiler_rows if row[0] == "source")
        source = Path(b64decode(source_line[1], validate=True).decode()).resolve(strict=True)
        members = [
            (str(Path(b64decode(row[1], validate=True).decode()).resolve(strict=True)), row[2])
            for row in compiler_rows if row[0] in {"source", "peer"}
        ]
        if len(members) != len(sources) or set(members) != {
            (row["file_path"], row["source_hash"]) for row in sources
        }:
            raise ValueError(f"Compiler receipt does not cover every exact source revision: {source}")
        target = dependencies["evaluated_target"]
        if (str(source) in captures or str(source) not in source_paths
                or dependencies["schema"] != 2
                or dependencies["compiler_capture_sha256"] != bytes(enrolled["sha256"]).hex()
                or Path(dependencies["project_file"]).resolve(strict=True) != Path(configuration["file_path"])
                or target["identity"] != build["target"] or target["sources"] != sources
                or build_pin not in dependencies["inputs"] or classpath not in dependencies["inputs"]):
            raise ValueError(f"Capture does not cover the observed build: {source}")
        for dependency in dependencies["inputs"]:
            dependency_path = Path(dependency["file_path"]).resolve(strict=True)
            revision = dependency["source_hash"]
            if dependency_path not in compiler_inputs:
                compiler_inputs[dependency_path] = witness(dependency_path)["source_hash"]
            if compiler_inputs[dependency_path] != revision:
                raise ValueError(f"Stale compiler input: {dependency_path}")
        rows = [row for row in registrations if row["declaration"]["source"] == str(source)]
        operations, _ = compiler_operations(compiler, source)
        if any(operations.get((row["binary_owner"], row["method_name"], row["descriptor"]))
               != (row["declaration"]["start"], row["declaration"]["end"]) for row in rows):
            raise ValueError(f"Runtime declarations differ from the compiler receipt: {source}")
        captures[str(source)] = (enrolled, rows)
    if captures.keys() != source_paths:
        raise ValueError("Supply one compiler enrollment for every observed source")
    if profile is None:
        domain, spring, consumer = reference_packages()
        controller, = {row["declaration"]["source"] for row in registrations}
        legacy_root = any(row["method_name"] == "root" and row["route_template"] == "/legacy"
                          for row in registrations)
        _, bindings = prepare_consumer(fixture, Path(controller), captures[controller][0],
                                       spring["rules"][0]["export"], "20.1.2", directory="client",
                                       legacy_root=legacy_root)
        # The root route has one observed registration. The /orders/42 route
        # also matches the parameterized registration in this fixture.
        approved = []
        for definition in (domain, spring, consumer):
            namespace = definition["namespace"]
            package = fixture / f"{namespace}.json"
            save(package, definition)
            approved.append(dict(revision=dict(namespace=namespace, revision=definition["revision"]),
                                 sha256=pin(package)["sha256"]))
        profile = dict(schema=1, workspace=str(workspace), database=str(fixture / "catalog.sqlite"),
                       expected_epoch=1, expected_packages=[row["revision"] for row in approved],
                       approved=approved, revoked=[], max_packages=6, max_package_bytes=16384,
                       max_candidates_per_key=8, max_expression_nodes=8,
                       http_bindings=[dict(bindings[2], project=configuration["file_path"])])
    binding, = profile["http_bindings"]
    if (Path(binding["project"]).resolve(strict=True) != Path(configuration["file_path"])
            or not any(row["declaration"] == binding["destination"] for row in registrations)):
        raise ValueError("The service binding must identify the observed project and exact registered declaration")
    output = fixture / "jvm-enrollment"
    output.mkdir()
    inventory = output / "service-inventory.json"
    save(inventory, dict(schema=1, service=binding["service"], project=configuration["file_path"],
                         target=build["target"], membership_revision=membership,
                         compile_roots=build["compile_roots"], build_observation=build_pin,
                         compile_classpath=classpath, runtime_configuration=configuration,
                         registrations=registrations))
    inventory_pin = dict(observation=witness(inventory), registrations=len(registrations))
    runtime_inputs.update({str(path): witness(path)["source_hash"]
                           for path in (registry, runtime_classpath, runtime_path)})
    runtime_witnesses = [dict(file_path=path, source_hash=revision)
                         for path, revision in sorted(runtime_inputs.items())]
    profile["java_capture"] = []
    for index, (enrolled, rows) in enumerate(captures.values()):
        deployment = output / f"deployment-{index}.json"
        save(deployment, dict(schema=1, service=binding["service"], target=build["target"],
                              compiler_capture_sha256=bytes(enrolled["sha256"]).hex(),
                              registrations=rows, inventory=inventory_pin, runtime_witnesses=runtime_witnesses))
        profile["java_capture"].append(dict(enrolled, deployment=pin(deployment)))
    save(output_profile, profile)
    print(f"JVM service inventory: {inventory}")


if __name__ == "__main__":
    main()
