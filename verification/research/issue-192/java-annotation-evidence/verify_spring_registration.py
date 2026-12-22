"""Operator-only Spring MVC registration and compiler-operation differential."""

import argparse
from base64 import b64decode
from hashlib import sha256
import json
import os
from pathlib import Path
from shutil import which

from capture_maven import digest, resolve_jars, run, source_inventory


def decode(value):
    return b64decode(value, validate=True).decode("utf-8")


def compiler_operations(capture, source):
    rows = [line.split("\t") for line in capture.read_text(encoding="utf-8").splitlines()]
    if rows[0][:2] not in (["schema", "6"], ["schema", "7"], ["schema", "8"]):
        raise ValueError("Expected a schema 6, 7 or 8 annotation capture")
    witness, = [row for row in rows if row[0] == "source"]
    source_bytes = source.read_bytes()
    if (Path(decode(witness[1])).resolve(strict=True) != source
            or witness[2] != sha256(source_bytes).hexdigest()):
        raise ValueError("Compiler capture and runtime fixture source differ")
    method_rows = [row for row in rows if row[0] == "method"]
    owners = {row[1]: row for row in method_rows}
    operation_rows = [row for row in rows if row[0] == "operation"]
    if len(owners) != len(method_rows) or sorted(owners) != sorted(row[1] for row in operation_rows):
        raise ValueError("Expected one JVM operation for each compiler method occurrence")
    annotation_rows = [row for row in rows if row[0] == "annotation"]
    annotations = {row[1]: int(row[2]) for row in annotation_rows}
    if len(annotations) != len(annotation_rows):
        raise ValueError("Competing compiler annotations at one written occurrence")
    operations = {}
    for _, occurrence, descriptor in operation_rows:
        owner = owners[occurrence]
        key = (decode(owner[4]), decode(owner[5]), decode(descriptor))
        start, end = int(owner[2]), int(owner[3])
        annotation_end = annotations.get(occurrence)
        if annotation_end is None or not 0 <= start <= int(occurrence) < annotation_end <= end <= len(source_bytes):
            raise ValueError(f"Compiler operation does not own the written occurrence: {key}")
        source_bytes[start:end].decode("utf-8")
        declaration = (start, end)
        if operations.setdefault(key, declaration) != declaration:
            raise ValueError(f"Competing compiler declarations for runtime operation: {key}")
    archives = {(Path(decode(row[1])).resolve(strict=True), row[2])
                for row in rows if row[0] == "classpath"}
    return operations, archives


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--capture", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--fixture", type=Path,
                        help="Disposable copy of the Spring control project with additional Java peers")
    parser.add_argument("--offline", action="store_true")
    parser.add_argument("--multiple-prefixes", action="store_true")
    args = parser.parse_args()
    maven, javac, java = (which(tool) for tool in ("mvn", "javac", "java"))
    if not all((maven, javac, java)):
        raise RuntimeError("Maven, javac and java must be available on PATH")
    here = Path(__file__).resolve().parent
    fixture = args.fixture.resolve(strict=True) if args.fixture else here / "spring-fixture"
    pom = fixture / "pom.xml"
    source = fixture / "OrdersController.java"
    observer = here / "ObserveSpringRegistration.java"
    capture_directory = args.capture.resolve(strict=True)
    capture = capture_directory / "annotation-capture.tsv"
    compile_report = capture_directory / "maven-resolved.txt"
    inventory_path = capture_directory / "maven-main-source-inventory.json"
    dependency_path = capture_directory / "resolved-dependencies.json"
    inputs = {path: digest(path) for path in (pom, source, observer, capture, inventory_path, dependency_path)}
    inventory = json.loads(inventory_path.read_text(encoding="utf-8"))
    dependencies = json.loads(dependency_path.read_text(encoding="utf-8"))
    model_pins = {Path(row["file_path"]): row["source_hash"] for row in dependencies["inputs"]}
    if len(model_pins) != len(dependencies["inputs"]):
        raise ValueError("Competing Maven model witnesses")
    for path, revision in model_pins.items():
        if not path.is_absolute() or digest(path) != revision:
            raise ValueError(f"Stale Maven model witness: {path}")
        inputs[path] = revision
    if (inventory["schema"] != 1 or inventory["scope"] != "evaluated-main-source-directory"
            or Path(inventory["project_file"]) != pom or Path(inventory["source_directory"]) != fixture
            or inventory["compiler_capture_sha256"] != inputs[capture]
            or dependencies["compiler_capture_sha256"] != inputs[capture]
            or model_pins.get(pom) != inputs[pom] or model_pins.get(inventory_path) != inputs[inventory_path]):
        raise ValueError("Registration control requires a current fixture Maven inventory and compiler capture")
    fixture_sources = {Path(row["file_path"]): row["source_hash"] for row in inventory["sources"]}
    if (len(fixture_sources) != len(inventory["sources"])
            or fixture_sources.get(source) != inputs[source]
            or source_inventory(fixture) != fixture_sources):
        raise ValueError("Registration control requires the complete captured fixture source set")
    if not args.fixture and len(fixture_sources) != 1:
        raise ValueError("The original registration control requires exactly one captured source")
    inputs.update(fixture_sources)
    operations, compiler_archives = compiler_operations(capture, source)
    compile_bytes = compile_report.read_bytes()
    compile_revision = sha256(compile_bytes).hexdigest()
    compile_archives = resolve_jars(compile_bytes)
    if model_pins.get(compile_report) != compile_revision or compiler_archives != {
        (path, record["sha256"]) for path, record in compile_archives.items()
    }:
        raise ValueError("Compile classpath differs from the compiler receipt")
    inputs[compile_report] = compile_revision
    output = args.output.resolve()
    output.mkdir(parents=True)
    report = output / "runtime-classpath.txt"
    command = [maven, "-B", "-N", "-f", str(pom), "-Pregistration-control"]
    if args.offline:
        command.append("-o")
    run(command + [
        "org.apache.maven.plugins:maven-dependency-plugin:3.11.0:list",
        "-DincludeScope=compile", "-DoutputAbsoluteArtifactFilename=true",
        "-DoutputEncoding=UTF-8", f"-DoutputFile={report}",
    ], fixture, output / "maven.log", env=dict(os.environ, MAVEN_BATCH_PAUSE="off"))
    report_bytes = report.read_bytes()
    archives = resolve_jars(report_bytes)
    if not compiler_archives or not compiler_archives <= {
        (path, record["sha256"]) for path, record in archives.items()
    }:
        raise RuntimeError("Registry classpath does not retain the attributed compiler archives")
    classpath = os.pathsep.join(map(str, archives))
    image = output / "image"
    probe = output / "probe"
    image.mkdir()
    probe.mkdir()
    compile_classpath = os.pathsep.join(map(str, compile_archives))
    for sources, folder, dependencies_path in (
        (sorted(fixture_sources), image, compile_classpath), ([observer], probe, classpath)
    ):
        run([javac, "-proc:none", "--release", "21", "-encoding", "UTF-8",
             "-cp", dependencies_path, "-d", str(folder), *map(str, sources)], fixture, output / f"{folder.name}.log")
    for class_file in image.rglob("*.class"):
        inputs[class_file] = digest(class_file)
    observer_class = probe / "ObserveSpringRegistration.class"
    inputs[observer_class] = digest(observer_class)
    inputs.update((path, record["sha256"]) for path, record in archives.items())
    registrations = output / "registrations.tsv"
    with registrations.open("xb") as stream:
        run([java, "-cp", os.pathsep.join((str(probe), str(image), classpath)),
             "ObserveSpringRegistration", str(image)], fixture, output / "registration.log", stdout=stream)
    if (any(digest(path) != revision for path, revision in inputs.items())
            or report.read_bytes() != report_bytes or source_inventory(fixture) != fixture_sources):
        raise RuntimeError("A registration input changed during observation")
    records = [line.split("\t") for line in registrations.read_text(encoding="utf-8").splitlines()]
    runtime, = [decode(row[1]) for row in records if row[0] == "runtime" and len(row) == 2]
    expected_origins = {
        "org.springframework.web.bind.annotation.GetMapping": "org.springframework:spring-web",
        "org.springframework.web.servlet.mvc.method.annotation.RequestMappingHandlerMapping":
            "org.springframework:spring-webmvc",
    }
    runtime_origins = {}
    rows = []
    for record in records:
        match record:
            case ["runtime", _]:
                continue
            case ["origin", name, path]:
                archive = Path(decode(path)).resolve(strict=True)
                resolved = archives.get(archive)
                if (name in runtime_origins or name not in expected_origins or resolved is None
                        or resolved["artifact"] != expected_origins[name] or resolved["version"] != "6.1.4"):
                    raise RuntimeError(f"Unexpected Spring runtime class origin: {name}: {archive}")
                runtime_origins[name] = dict(resolved, archive=str(archive))
            case ["mapping", *row] if len(row) == 5:
                rows.append(tuple(row))
            case _:
                raise RuntimeError(f"Unexpected registration observer row: {record!r}")
    if not runtime or runtime_origins.keys() != expected_origins.keys():
        raise RuntimeError("Incomplete JVM or Spring runtime class origin evidence")
    expected = {
        ("OrdersController", "read", "(I)Ljava/lang/String;", "GET", "/api/orders/{id}"),
        ("OrdersController", "read", "(I)Ljava/lang/String;", "GET", "/api/orders/42"),
        ("OrdersController", "read", "(Ljava/lang/String;)Ljava/lang/String;", "GET", "/api/orders/special"),
        ("OrdersController", "read", "(Ljava/lang/String;)Ljava/lang/String;", "GET", "/api/catalog/special"),
        ("OrdersController", "root", "()Ljava/lang/String;", "GET", "/api"),
    }
    if args.multiple_prefixes:
        expected |= {(*row[:4], "/legacy" + row[4].removeprefix("/api")) for row in expected}
    if len(rows) != len(expected) or set(rows) != expected or any(row[:3] not in operations for row in rows):
        raise RuntimeError(f"Unexpected registry or compiler operation mismatch: {rows!r}")
    build_observation_revision = None
    if args.fixture:
        build_observation = output / "compile-root-observation.json"
        build_observation.write_text(json.dumps({
            "schema": 1,
            "release": 21,
            "project_file": str(pom),
            "project_sha256": inputs[pom],
            "target": "issue-192-controlled-spring-main",
            "compile_roots": [str(fixture)],
            "sources": inventory["sources"],
            "compile_classpath_sha256": compile_revision,
            "archives": [
                {"file_path": str(path), "source_hash": record["sha256"]}
                for path, record in compile_archives.items()
            ],
        }, indent=2) + "\n", encoding="utf-8")
        build_observation_revision = digest(build_observation)
        print(f"Controlled compile-root observation: {build_observation}")
    receipt = output / "receipt.json"
    receipt.write_text(json.dumps({
        "status": "pass", "scope": "controlled-spring-mvc-registration",
        "inputs": {str(path): revision for path, revision in inputs.items()},
        "classpath_report_sha256": digest(report),
        "registrations_sha256": digest(registrations),
        **({"build_observation_sha256": build_observation_revision} if args.fixture else {}),
        "jvm_runtime_version": runtime,
        "runtime_class_origins": runtime_origins,
        "registrations": rows,
        "declarations": [
            {
                "binary_owner": owner, "method": method, "jvm_descriptor": descriptor,
                "source": str(source), "source_sha256": inputs[source],
                "start_byte": start, "end_byte": end,
            }
            for (owner, method, descriptor), (start, end) in sorted(operations.items())
            if any(row[:3] == (owner, method, descriptor) for row in rows)
        ],
    }, indent=2) + "\n", encoding="utf-8")
    print(f"Spring MVC registration receipt: {receipt}")


if __name__ == "__main__":
    main()
