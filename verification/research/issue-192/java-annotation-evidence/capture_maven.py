"""Operator-only Maven dependency resolution and javac annotation capture."""

import argparse
from base64 import b64decode
from hashlib import file_digest, sha256
import json
import os
from pathlib import Path
import re
from shutil import which
import subprocess


def digest(path):
    with path.open("rb") as source:
        return file_digest(source, "sha256").hexdigest()


def resolve_jars(report_bytes):
    row = re.compile(
        r"\s*([^:\s]+):([^:\s]+):jar:(?:([^:\s]+):)?([^:\s]+):"
        r"(compile|provided|system):(.+?\.jar)(?:\s+--\s+.*)?\s*"
    )
    dependencies = {}
    for line in report_bytes.decode("utf-8-sig").splitlines():
        if not line.strip() or line.strip() == "The following files have been resolved:":
            continue
        match = row.fullmatch(line)
        if not match:
            raise ValueError(f"Unsupported resolved Maven artifact row: {line!r}")
        group, artifact, classifier, version, _, file = match.groups()
        path = Path(file)
        if not path.is_absolute() or classifier is not None:
            raise ValueError("Expected an unclassified JAR with an absolute resolved path")
        canonical = path.resolve(strict=True)
        if canonical in dependencies:
            raise ValueError(f"Competing resolution rows for {canonical}")
        dependencies[canonical] = {
            "artifact": f"{group}:{artifact}", "version": version, "sha256": digest(canonical),
        }
    if not dependencies:
        raise ValueError("Maven supplied no compile-scope JAR resolution")
    return dependencies


def run(command, cwd, log, stdout=None, env=None):
    with log.open("xb") as diagnostic_log:
        try:
            result = subprocess.run(
                command, cwd=cwd, stdin=subprocess.DEVNULL,
                stdout=stdout if stdout is not None else diagnostic_log,
                stderr=diagnostic_log, env=env, timeout=180, check=False,
            )
        except subprocess.TimeoutExpired:
            raise RuntimeError(f"{Path(command[0]).name} did not exit within 180 seconds. See {log}") from None
    if result.returncode:
        raise RuntimeError(f"Command failed with status {result.returncode}. See {log}")


def fail_walk(error):
    raise error


def source_inventory(root, *, allow_empty=False):
    sources = {}
    for directory, subdirs, files in root.walk(on_error=fail_walk):
        for name in sorted(subdirs + files):
            path = directory / name
            if path.is_symlink() or path.is_junction():
                raise ValueError(f"Linked entry in Maven source root: {path}")
        for name in sorted(files):
            path = directory / name
            if path.suffix == ".java":
                if not path.is_file():
                    raise ValueError(f"Non-regular Maven source: {path}")
                sources[path] = digest(path)
    if not sources and not allow_empty:
        raise ValueError(f"No Java sources in evaluated Maven source root: {root}")
    return sources


def unique_json_fields(fields):
    result = dict(fields)
    if len(result) != len(fields):
        raise ValueError("Duplicate JSON field in the Maven build observation")
    return result


def observed_compile_inputs(report_bytes, pom, model_revisions, classpath_revision):
    report = json.loads(report_bytes, object_pairs_hook=unique_json_fields)
    if report.get("schema") != 1 or Path(report["project_file"]) != pom:
        raise ValueError("Compile-root observation belongs to a different Maven project")
    if report.get("project_sha256") != model_revisions[pom]:
        raise ValueError("The Maven project file differs from the observed build")
    observed_model = report.get("model_inputs", [])
    model = {Path(entry["file_path"]): entry["source_hash"] for entry in observed_model}
    if len(model) != len(observed_model) or model != {
        path: revision for path, revision in model_revisions.items() if path != pom
    }:
        raise ValueError("Additional Maven model inputs differ from the observed build")
    if report.get("compile_classpath_sha256") != classpath_revision:
        raise ValueError("Compile-root observation does not identify the supplied classpath report")
    if report.get("release") != 21:
        raise ValueError("Observed-build attribution currently requires Java release 21")
    target = report.get("target")
    if not isinstance(target, str) or not target.strip():
        raise ValueError("Expected the evaluated build target identity")
    roots = []
    for spelling in report["compile_roots"]:
        root = Path(spelling)
        if (not root.is_absolute() or root.resolve(strict=True) != root
                or not root.is_relative_to(pom.parent) or not root.is_dir()):
            raise ValueError(f"Expected a canonical compile root inside the Maven project: {root}")
        if root in roots:
            raise ValueError(f"Duplicate observed compile root: {root}")
        roots.append(root)
    if not roots:
        raise ValueError("The Maven build observation contains no compile roots")
    sources = {}
    for entry in report["sources"]:
        path = Path(entry["file_path"])
        revision = entry["source_hash"]
        if (path in sources or not any(path.is_relative_to(root) for root in roots)
                or not re.fullmatch(r"[0-9a-f]{64}", revision)):
            raise ValueError(f"Invalid or duplicate source in the build observation: {path}")
        sources[path] = revision
    if not sources:
        raise ValueError("The Maven build observation contains no Java sources")
    archives = {}
    for entry in report["archives"]:
        path = Path(entry["file_path"])
        revision = entry["source_hash"]
        if not path.is_absolute() or path in archives or not re.fullmatch(r"[0-9a-f]{64}", revision):
            raise ValueError(f"Invalid or duplicate archive in the build observation: {path}")
        archives[path] = revision
    return target, roots, sources, archives


def compile_source_inventory(roots):
    sources = {}
    for root in roots:
        for path, revision in source_inventory(root, allow_empty=True).items():
            if sources.setdefault(path, revision) != revision:
                raise ValueError(f"Source changed while scanning overlapping compile roots: {path}")
    return sources


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for argument in ("pom", "source", "demands", "output"):
        parser.add_argument("--" + argument, type=Path, required=True)
    parser.add_argument("--peer", type=Path, action="append", default=[])
    parser.add_argument(
        "--model-input", type=Path, action="append", default=[],
        help="Additional Maven model inputs to pin, such as a parent POM or project configuration",
    )
    parser.add_argument("--maven", default="mvn")
    parser.add_argument("--java", default="java")
    parser.add_argument("--collector-sha256")
    parser.add_argument("--offline", action="store_true")
    membership = parser.add_mutually_exclusive_group()
    membership.add_argument("--evaluated-main-sources", action="store_true",
                        help="Capture every Java file under the evaluated Maven main source directory")
    membership.add_argument("--compile-root-observation", type=Path,
                            help="Schema 1 observation of project file and hash, target, release, roots, sources and classpath from the selected Maven build")
    parser.add_argument("--observed-classpath", type=Path,
                        help="Compile dependency report retained from the same build as the root observation")
    args = parser.parse_args()
    if bool(args.compile_root_observation) != bool(args.observed_classpath):
        parser.error("--compile-root-observation and --observed-classpath must be supplied together")
    maven = None if args.observed_classpath else which(args.maven)
    java = which(args.java)
    if java is None or (maven is None and not args.observed_classpath):
        raise RuntimeError("Java and any requested Maven executable must resolve to local paths")
    pom = args.pom.resolve(strict=True)
    source = args.source.resolve(strict=True)
    demands = args.demands.resolve(strict=True)
    peers = [path.resolve(strict=True) for path in args.peer]
    if any(not path.is_relative_to(pom.parent) for path in [source, *peers]):
        raise ValueError("The selected source and peers must belong to the Maven project directory")
    model_paths = dict.fromkeys([pom, *(path.resolve(strict=True) for path in args.model_input)])
    model_revisions = {path: digest(path) for path in model_paths}
    collector = Path(__file__).with_name("CollectAnnotations.java").resolve(strict=True)
    collector_revision = digest(collector)
    if args.collector_sha256 and collector_revision != args.collector_sha256.lower():
        raise RuntimeError("The javac collector differs from the focused control receipt")
    demand_bytes = demands.read_bytes()
    expected_demands = sorted(demand_bytes.decode("utf-8").splitlines())
    compiler_inputs = {path: digest(path) for path in [source, *peers]}
    compiler_inputs[demands] = sha256(demand_bytes).hexdigest()
    output = args.output.resolve()
    output.mkdir(parents=True)
    report = output / "maven-resolved.txt"
    if report.exists():
        raise FileExistsError(f"Choose a fresh capture output directory: {report}")
    command = [str(Path(maven).resolve(strict=True)), "-B", "-N", "-f", str(pom)] if maven else []
    if args.offline:
        command.append("-o")
    maven_env = dict(os.environ, MAVEN_BATCH_PAUSE="off")
    source_root = None
    source_roots = []
    build_sources = None
    build_archives = None
    build_target = None
    if args.evaluated_main_sources:
        if peers:
            raise ValueError("Evaluated main source collection supplies the peers")
        root_report = output / "maven-main-source-directory.txt"
        if root_report.exists():
            raise FileExistsError(f"Choose a fresh capture output directory: {root_report}")
        run(command + [
            "org.apache.maven.plugins:maven-help-plugin:3.5.2:evaluate",
            "-Dexpression=project.build.sourceDirectory", f"-Doutput={root_report}",
        ], pom.parent, output / "maven-main-sources.log", env=maven_env)
        root_bytes = root_report.read_bytes()
        root_path = Path(root_bytes.decode("utf-8-sig").strip())
        if not root_path.is_absolute():
            raise ValueError("Expected an absolute evaluated Maven source directory")
        source_root = root_path.resolve(strict=True)
        if not source_root.is_dir() or not source_root.is_relative_to(pom.parent):
            raise ValueError("Expected an evaluated source directory within the selected project")
        source_roots = [source_root]
        model_revisions[root_report] = sha256(root_bytes).hexdigest()
    elif args.compile_root_observation:
        root_report = args.compile_root_observation.resolve(strict=True)
        root_bytes = root_report.read_bytes()
        observed = args.observed_classpath.resolve(strict=True)
        observed_bytes = observed.read_bytes()
        classpath_revision = sha256(observed_bytes).hexdigest()
        build_target, source_roots, build_sources, build_archives = observed_compile_inputs(
            root_bytes, pom, model_revisions, classpath_revision,
        )
        model_revisions[root_report] = sha256(root_bytes).hexdigest()
        model_revisions[observed] = classpath_revision
    if source_roots:
        if peers:
            raise ValueError("Compile-root collection supplies the peers")
        inventory = compile_source_inventory(source_roots)
        if build_sources is not None and inventory != build_sources:
            raise ValueError("Current compile-root sources differ from the selected Maven build")
        if inventory.get(source) != compiler_inputs[source]:
            raise ValueError("Selected source is absent or changed during Maven model evaluation")
        peers = sorted(inventory.keys() - {source})
        compiler_inputs.update(inventory)
    if args.observed_classpath:
        with report.open("xb") as saved:
            saved.write(observed_bytes)
    else:
        run(command + [
            "org.apache.maven.plugins:maven-dependency-plugin:3.11.0:list",
            "-DincludeScope=compile", "-DoutputAbsoluteArtifactFilename=true",
            "-DoutputEncoding=UTF-8", f"-DoutputFile={report}",
        ], pom.parent, output / "maven.log", env=maven_env)
    report_bytes = report.read_bytes()
    report_revision = sha256(report_bytes).hexdigest()
    dependencies = resolve_jars(report_bytes)
    classpath_order = tuple(dependencies)
    if build_archives is not None and build_archives != {
        path: record["sha256"] for path, record in dependencies.items()
    }:
        raise ValueError("Current compile archives differ from the selected Maven build")
    if digest(collector) != collector_revision:
        raise RuntimeError("The javac collector changed during Maven dependency resolution")
    command = [str(Path(java).resolve(strict=True)), str(collector), str(source), str(demands), "21",
               *map(str, dependencies)]
    for peer in peers:
        command.extend(["--source", str(peer)])
    capture = output / "annotation-capture.tsv"
    with capture.open("xb") as receipt:
        run(command, pom.parent, output / "javac.log", stdout=receipt)
    if digest(collector) != collector_revision:
        raise RuntimeError("The javac collector changed during compiler attribution")
    for path, revision in model_revisions.items():
        if digest(path) != revision:
            raise RuntimeError(f"Maven model input changed during collection: {path}")
    for path, revision in compiler_inputs.items():
        if digest(path) != revision:
            raise RuntimeError(f"Compiler input changed during Maven and javac collection: {path}")
    if digest(report) != report_revision:
        raise RuntimeError("The Maven resolution report changed during compiler attribution")
    resolved_rows = []
    witnessed_classpath = []
    capture_bytes = capture.read_bytes()
    capture_revision = sha256(capture_bytes).hexdigest()
    capture_lines = capture_bytes.decode("utf-8").splitlines()
    header = capture_lines[0].split("\t") if capture_lines else []
    if (len(header) != 5 or header[:2] not in (["schema", "7"], ["schema", "8"]) or header[3] != "21"
            or header[4] != compiler_inputs[demands]):
        raise RuntimeError("The compiler receipt does not pin Java release 21 and the selected demand input")
    witnessed_sources = {}
    witnessed_demands = []
    for line in capture_lines[1:]:
        if line.startswith(("source\t", "peer\t")):
            role, encoded, revision = line.split("\t")
            path = Path(b64decode(encoded, validate=True).decode("utf-8")).resolve(strict=True)
            if path in witnessed_sources or (role == "source") != (path == source):
                raise RuntimeError(f"Unexpected compiler source witness: {path}")
            witnessed_sources[path] = revision
        elif line.startswith("classpath\t"):
            _, encoded, revision = line.split("\t")
            spelling = b64decode(encoded, validate=True).decode("utf-8")
            archive = Path(spelling).resolve(strict=True)
            record = dependencies.pop(archive)
            witnessed_classpath.append(archive)
            if record["sha256"] != revision or digest(archive) != revision:
                raise RuntimeError(f"A resolved archive changed during javac attribution: {archive}")
            resolved_rows.append(dict(record, archive=spelling))
        elif line.startswith("demand\t"):
            _, encoded = line.split("\t")
            witnessed_demands.append(b64decode(encoded, validate=True).decode("utf-8"))
    if witnessed_sources != {path: compiler_inputs[path] for path in [source, *peers]}:
        raise RuntimeError("The compiler receipt does not pin the selected source and peer inputs")
    if source_roots and compile_source_inventory(source_roots) != witnessed_sources:
        raise RuntimeError("The evaluated Maven source inventory changed during collection")
    if sorted(witnessed_demands) != expected_demands:
        raise RuntimeError("The compiler receipt does not cover the selected annotation demands")
    if tuple(witnessed_classpath) != classpath_order:
        raise RuntimeError("Javac and Maven reported different ordered classpaths")
    source_rows = [
        {"file_path": str(path), "source_hash": revision}
        for path, revision in sorted(witnessed_sources.items())
    ]
    if source_roots:
        inventory_receipt = output / ("maven-main-source-inventory.json" if source_root is not None
                                      else "maven-observed-compile-source-inventory.json")
        with inventory_receipt.open("x", encoding="utf-8") as receipt:
            json.dump({
                "schema": 1,
                "scope": "evaluated-main-source-directory" if source_root is not None else "observed-compile-roots",
                "project_file": str(pom),
                **({"source_directory": str(source_root)} if source_root is not None
                   else {"compile_roots": [str(root) for root in source_roots], "target": build_target}),
                "compiler_capture_sha256": capture_revision,
                "sources": source_rows,
            }, receipt, indent=2)
            receipt.write("\n")
        model_revisions[inventory_receipt] = digest(inventory_receipt)
    resolved = output / "resolved-dependencies.json"
    resolved_bytes = (json.dumps({
        "schema": 2, "compiler_capture_sha256": capture_revision, "dependencies": resolved_rows,
        "project_file": str(pom),
        **({"evaluated_target": {"identity": build_target, "sources": source_rows}} if build_target else {}),
        "inputs": [
            *({"file_path": str(path), "source_hash": revision} for path, revision in model_revisions.items()),
            {"file_path": str(report), "source_hash": report_revision},
            {"file_path": str(demands), "source_hash": compiler_inputs[demands]},
            {"file_path": str(collector), "source_hash": collector_revision},
        ],
    }, indent=2) + "\n").encode("utf-8")
    resolved.write_bytes(resolved_bytes)
    enrollment = output / "java-capture-enrollment.json"
    enrollment.write_text(json.dumps({
        "path": str(capture), "sha256": list(bytes.fromhex(capture_revision)),
        "resolved_dependencies": {
            "path": str(resolved), "sha256": list(sha256(resolved_bytes).digest()),
        },
    }, indent=2) + "\n", encoding="utf-8")
    print(f"Java capture enrollment: {enrollment}")


if __name__ == "__main__":
    main()
