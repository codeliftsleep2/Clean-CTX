"""Operator-run checks for compiler-backed annotation occurrence collection."""

import argparse
from base64 import b64decode
from hashlib import sha256
import json
from pathlib import Path
import subprocess
from zipfile import ZipFile


def run(output, name, command, expected_error=None):
    stdout_path = output / f"{name}.stdout"
    stderr_path = output / f"{name}.stderr"
    with stdout_path.open("wb") as stdout, stderr_path.open("wb") as stderr:
        try:
            result = subprocess.run(
                command, stdin=subprocess.DEVNULL, stdout=stdout, stderr=stderr, timeout=180,
            )
        except subprocess.TimeoutExpired as error:
            raise RuntimeError(f"{name} timed out after {error.timeout}s. See {stderr_path}") from error
    stdout = stdout_path.read_bytes()
    stderr = stderr_path.read_bytes()
    if expected_error is None:
        if result.returncode:
            raise RuntimeError(f"{name} failed with status {result.returncode}")
    elif not result.returncode or stdout or expected_error not in stderr:
        raise RuntimeError(f"{name} did not refuse collection as expected")
    return stdout.decode("utf-8")


def sha(path):
    return sha256(path.read_bytes()).hexdigest()


def decode(value):
    return b64decode(value, validate=True).decode("utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--java", default="java")
    parser.add_argument("--javac", default="javac")
    args = parser.parse_args()
    output = args.output.resolve()
    output.mkdir(parents=True)
    classes = output / "classes"
    classes.mkdir()
    annotation = output / "Mapping.java"
    annotation.write_text(
        'package api; public @interface Mapping { String value() default "/"; String[] aliases() default {}; boolean gated() default false; }\n',
        encoding="utf-8",
    )
    run(output, "compile-annotation", [
        args.javac, "-proc:none", "--release", "21", "-encoding", "UTF-8",
        "-d", str(classes), str(annotation),
    ])
    archive = output / "api.jar"
    with ZipFile(archive, "x") as jar:
        jar.write(classes / "api" / "Mapping.class", "api/Mapping.class")
    demands = output / "demands.txt"
    demands.write_text("api.Mapping\n", encoding="utf-8")
    peer = output / "Peer.java"
    peer.write_text("import api.Mapping; @Mapping final class Peer {}\n", encoding="utf-8")
    source = output / "Fixture.java"
    source.write_bytes(
        '// caf\u00e9 \U0001f642\n'
        'import api.Mapping;\n'
        '@Mapping class Fixture {\n'
        '  \\u0040Mapping("/orders") void route() {}\n'
        '  @api.Mapping(value = "/other", aliases = {"/alt", "/extra"}, gated = true) void route(Peer[][] id) {}\n'
        '  @Mapping("/field") Peer service;\n'
        '  void shadow() { @Mapping("/local") Peer service = null; }\n'
        '  @interface Other { }\n'
        '  @Other void decoy() {}\n'
        '}\n'.replace("\n", "\r\n").encode("utf-8")
    )
    collector = Path(__file__).with_name("CollectAnnotations.java").resolve(strict=True)
    collector_revision = sha(collector)
    command = [args.java, str(collector), str(source), str(demands), "21", str(archive),
               "--source", str(peer)]
    rows = [line.split("\t") for line in run(output, "capture", command).splitlines()]
    header, source_row, peer_row, classpath, *evidence = rows
    if header[:2] != ["schema", "7"] or header[3:] != ["21", sha(demands)] or not decode(header[2]):
        raise RuntimeError("Unexpected compiler identity or release")
    if source_row[0] != "source" or Path(decode(source_row[1])) != source or source_row[2] != sha(source):
        raise RuntimeError("Source witness differs from fixture bytes")
    if peer_row[0] != "peer" or Path(decode(peer_row[1])) != peer or peer_row[2] != sha(peer):
        raise RuntimeError("Peer source witness differs from fixture bytes")
    if classpath[0] != "classpath" or Path(decode(classpath[1])) != archive or classpath[2] != sha(archive):
        raise RuntimeError("Classpath witness differs from fixture archive")
    source_bytes = source.read_bytes()
    spans = []
    starts = []
    if [decode(row[1]) for row in evidence if row[0] == "demand"] != ["api.Mapping"]:
        raise RuntimeError("Compiler receipt omitted the exact annotation demand")
    for kind, start, end, annotation_type, origin, digest, class_digest in (
        row for row in evidence if row[0] == "annotation"
    ):
        if (kind, decode(annotation_type), Path(decode(origin)), digest, class_digest) != (
            "annotation", "api.Mapping", archive, sha(archive), sha(classes / "api" / "Mapping.class"),
        ):
            raise RuntimeError("Unexpected annotation or archive identity")
        spans.append(source_bytes[int(start):int(end)].decode("utf-8"))
        starts.append(start)
    if spans != [
        "@Mapping", r'\u0040Mapping("/orders")',
        '@api.Mapping(value = "/other", aliases = {"/alt", "/extra"}, gated = true)',
        '@Mapping("/field")', '@Mapping("/local")',
    ]:
        raise RuntimeError(f"Unexpected attributed occurrences: {spans!r}")
    members = [
        (start, decode(name), origin, cardinality, [decode(value) for value in values])
        for _, start, name, origin, cardinality, *values in (
            row for row in evidence if row[0] == "member"
        )
    ]
    expected_members = [
        (starts[0], "aliases", "default", "array", []),
        (starts[0], "gated", "default", "boolean", ["false"]),
        (starts[0], "value", "default", "scalar", ["/"]),
        (starts[1], "aliases", "default", "array", []),
        (starts[1], "gated", "default", "boolean", ["false"]),
        (starts[1], "value", "explicit", "scalar", ["/orders"]),
        (starts[2], "aliases", "explicit", "array", ["/alt", "/extra"]),
        (starts[2], "gated", "explicit", "boolean", ["true"]),
        (starts[2], "value", "explicit", "scalar", ["/other"]),
        (starts[3], "aliases", "default", "array", []),
        (starts[3], "gated", "default", "boolean", ["false"]),
        (starts[3], "value", "explicit", "scalar", ["/field"]),
        (starts[4], "aliases", "default", "array", []),
        (starts[4], "gated", "default", "boolean", ["false"]),
        (starts[4], "value", "explicit", "scalar", ["/local"]),
    ]
    if members != expected_members:
        raise RuntimeError(f"Unexpected compiler annotation values: {members!r}")
    methods = []
    for _, annotation_start, start, end, owner, name, hierarchy, *parameters in (
        row for row in evidence if row[0] == "method"
    ):
        if (not int(start) <= int(annotation_start) < int(end)
                or decode(owner) != "Fixture" or hierarchy != "direct"):
            raise RuntimeError("Method ownership did not cover the exact written annotation")
        if not source_bytes[int(start):int(end)].startswith((b"@", br"\u0040")):
            raise RuntimeError("Method span did not begin at its annotation")
        methods.append((decode(name), [decode(parameter) for parameter in parameters]))
    if methods != [("route", []), ("route", ["Peer[][]"])]:
        raise RuntimeError(f"Unexpected compiler method identities: {methods!r}")
    operations = [
        (start, decode(descriptor))
        for _, start, descriptor in (row for row in evidence if row[0] == "operation")
    ]
    if operations != [(starts[1], "()V"), (starts[2], "([[LPeer;)V")]:
        raise RuntimeError(f"Unexpected JVM method descriptors: {operations!r}")
    _, type_annotation, type_start, type_end, binary_type = next(
        row for row in evidence if row[0] == "type"
    )
    if (type_annotation != starts[0] or decode(binary_type) != "Fixture"
            or not source_bytes[int(type_start):int(type_end)].startswith(b"@Mapping class Fixture")):
        raise RuntimeError("Type ownership did not cover the exact written annotation")
    fields = [
        (annotation_start, decode(owner), decode(name), decode(descriptor), source_bytes[int(start):int(end)])
        for _, annotation_start, start, end, owner, name, descriptor in (
            row for row in evidence if row[0] == "field"
        )
    ]
    if fields != [(starts[3], "Fixture", "service", "LPeer;", b'@Mapping("/field") Peer service;')]:
        raise RuntimeError(f"Unexpected compiler field ownership: {fields!r}")
    shared_source = output / "SharedFields.java"
    shared_source.write_text(
        'import api.Mapping; class SharedFields { @Mapping("/shared") Peer first, second; }\n',
        encoding="utf-8",
    )
    shared_command = [args.java, str(collector), str(shared_source), str(demands),
                      "21", str(archive), "--source", str(peer)]
    shared_rows = [line.split("\t") for line in run(output, "shared-fields", shared_command).splitlines()]
    if shared_rows[0][:2] != ["schema", "8"]:
        raise RuntimeError("Shared field annotations require grouped schema 8 compiler evidence")
    shared_annotations = [row for row in shared_rows if row[0] == "annotation"]
    shared_fields = [row for row in shared_rows if row[0] == "field"]
    if len(shared_annotations) != 2 or shared_annotations[0] != shared_annotations[1]:
        raise RuntimeError(f"Shared annotation syntax or identity changed: {shared_annotations!r}")
    if [(row[1], decode(row[4]), decode(row[5]), decode(row[6])) for row in shared_fields] != [
        (shared_annotations[0][1], "SharedFields", "first", "LPeer;"),
        (shared_annotations[0][1], "SharedFields", "second", "LPeer;"),
    ]:
        raise RuntimeError(f"Compiler did not retain both shared field owners: {shared_fields!r}")
    inherited = output / "Inherited.java"
    inherited.write_text(
        'import api.Mapping; interface Contract { void route(); }\n'
        'final class Inherited implements Contract { @Mapping("/orders") public void route() {} }\n',
        encoding="utf-8",
    )
    inherited_command = [args.java, str(collector), str(inherited), str(demands), "21", str(archive)]
    inherited_methods = [
        line.split("\t") for line in run(output, "inherited", inherited_command).splitlines()
        if line.startswith("method\t")
    ]
    if [(decode(row[4]), decode(row[5]), row[6]) for row in inherited_methods] != [
        ("Inherited", "route", "inherited"),
    ]:
        raise RuntimeError("Compiler capture did not preserve the interface hierarchy qualification")
    competing = output / "competing.jar"
    competing.write_bytes(archive.read_bytes())
    run(output, "competing", command + [str(competing)], b"Competing archive definitions")
    shadow = output / "Shadow.java"
    shadow.write_text(
        "package api; @interface Mapping {} @Mapping class Shadow {}",
        encoding="utf-8",
    )
    shadow_command = [args.java, str(collector), str(shadow), str(demands), "21", str(archive)]
    if any(line.startswith("annotation\t") for line in run(output, "source-shadow", shadow_command).splitlines()):
        raise RuntimeError("The collector attributed a source-owned annotation to an archive")
    invalid = output / "Invalid.java"
    invalid.write_text("import api.Mapping; @Mapping(value = ) class Invalid {}", encoding="utf-8")
    invalid_command = [args.java, str(collector), str(invalid), str(demands), "21", str(archive)]
    run(output, "malformed", invalid_command, b"Compiler refused")
    duplicate_demands = output / "duplicate-demands.txt"
    duplicate_demands.write_text("api.Mapping\napi.Mapping\n", encoding="utf-8")
    duplicate_command = [args.java, str(collector), str(source), str(duplicate_demands), "21", str(archive)]
    run(output, "duplicate-demands", duplicate_command, b"Expected unique nonempty annotation demands")
    receipt = output / "receipt.json"
    if sha(collector) != collector_revision:
        raise RuntimeError("The javac collector changed during the focused control")
    receipt.write_text(json.dumps({
        "compiler": decode(header[2]), "release": header[3], "collector_sha256": collector_revision,
        "archive_sha256": sha(archive), "source_sha256": sha(source), "occurrences": spans,
        "method_owners": methods,
        "field_owners": [(start, owner, name, descriptor) for start, owner, name, descriptor, _ in fields],
        "shared_field_owners": [
            (row[1], decode(row[4]), decode(row[5]), decode(row[6])) for row in shared_fields
        ],
        "method_descriptors": operations,
        "inherited_method_owner": inherited_methods[0],
        "string_members": members,
        "peer_sha256": sha(peer),
        "competing_archive_refused": True, "malformed_source_refused": True,
        "duplicate_demands_refused": True,
        "source_shadow_not_attributed": True,
    }, indent=2) + "\n", encoding="utf-8")
    print(f"Java annotation receipt: {receipt}")


if __name__ == "__main__":
    main()
