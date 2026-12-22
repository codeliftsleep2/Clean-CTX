import com.sun.source.tree.AnnotationTree;
import com.sun.source.tree.ClassTree;
import com.sun.source.tree.CompilationUnitTree;
import com.sun.source.tree.MethodTree;
import com.sun.source.tree.ModifiersTree;
import com.sun.source.tree.VariableTree;
import com.sun.source.util.JavacTask;
import com.sun.source.util.TreePath;
import com.sun.source.util.TreePathScanner;
import com.sun.source.util.Trees;
import java.nio.charset.StandardCharsets;
import java.nio.ByteBuffer;
import java.io.InputStream;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.Base64;
import java.util.HexFormat;
import java.util.LinkedHashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import java.util.jar.Attributes;
import java.util.jar.JarFile;
import javax.lang.model.element.ElementKind;
import javax.lang.model.element.ExecutableElement;
import javax.lang.model.element.AnnotationValue;
import javax.lang.model.element.TypeElement;
import javax.tools.Diagnostic;
import javax.tools.DiagnosticCollector;
import javax.tools.JavaFileObject;
import javax.tools.SimpleJavaFileObject;
import javax.tools.StandardLocation;
import javax.tools.ToolProvider;

/**
 * Operator-only compiler evidence for explicit UTF-8 sources and an explicit
 * JAR classpath. Records archive identity independently of package version.
 */
class CollectAnnotations {
    record Witness(Path path, String hash) {}
    record SourceSnapshot(Witness witness, String text) {
        JavaFileObject compilerInput() {
            return new SimpleJavaFileObject(witness.path().toUri(), JavaFileObject.Kind.SOURCE) {
                @Override
                public CharSequence getCharContent(boolean ignoreEncodingErrors) {
                    return text;
                }
            };
        }
    }
    record ArchiveClass(Witness archive, String classHash) {}
    record MethodOwner(int start, int end, String binaryType, String name, boolean directType,
                       List<String> parameters, String descriptor) {}
    record TypeOwner(int start, int end, String binaryType) {}
    record FieldOwner(int start, int end, String binaryType, String name, String descriptor) {}
    record AnnotationMember(String name, boolean explicit, String kind, List<String> values) {}
    record Occurrence(int start, int end, String type, ArchiveClass origin, MethodOwner method, TypeOwner typeOwner,
                      FieldOwner field, List<AnnotationMember> members) {}

    public static void main(String[] args) throws Exception {
        if (args.length < 4) {
            throw new IllegalArgumentException(
                "usage: CollectAnnotations SOURCE DEMANDS RELEASE CLASSPATH_JAR... [--source PEER]...");
        }
        var primary = sourceSnapshot(Path.of(args[0]));
        var source = primary.witness();
        int[] offsets = utf8Offsets(primary.text());
        var demandFile = sourceSnapshot(Path.of(args[1]));
        var demandNames = demandFile.text().lines().toList();
        var demands = Set.copyOf(demandNames);
        if (demands.isEmpty() || demands.size() != demandNames.size()
                || demands.stream().anyMatch(name -> name.isBlank() || !name.equals(name.strip()))) {
            throw new IllegalArgumentException("Expected unique nonempty annotation demands");
        }
        var archives = new LinkedHashMap<String, ArchiveClass>();
        var demandedEntries = new HashSet<String>();
        for (String type : demands) {
            demandedEntries.add(type.replace('.', '/') + ".class");
        }
        var classpath = new ArrayList<Witness>();
        var sources = new LinkedHashMap<Path, SourceSnapshot>();
        sources.put(source.path(), primary);
        for (int i = 3; i < args.length; i++) {
            if (args[i].equals("--source")) {
                if (++i == args.length) {
                    throw new IllegalArgumentException("Missing peer source path");
                }
                var peer = sourceSnapshot(Path.of(args[i]));
                if (sources.putIfAbsent(peer.witness().path(), peer) != null) {
                    throw new IllegalArgumentException("Repeated compilation source");
                }
                continue;
            }
            var archive = witness(Path.of(args[i]));
            classpath.add(archive);
            try (var jar = new JarFile(archive.path().toFile())) {
                var manifest = jar.getManifest();
                if (manifest != null
                        && manifest.getMainAttributes().containsKey(Attributes.Name.CLASS_PATH)) {
                    throw new IllegalArgumentException("Unsupported indirect classpath");
                }
                if (jar.isMultiRelease() && jar.stream().map(entry -> entry.getName())
                        .filter(name -> name.startsWith("META-INF/versions/"))
                        .map(name -> name.split("/", 4))
                        .anyMatch(parts -> parts.length == 4 && demandedEntries.contains(parts[3]))) {
                    throw new IllegalArgumentException("Unsupported versioned annotation class");
                }
                for (String type : demands) {
                    var entry = jar.getJarEntry(type.replace('.', '/') + ".class");
                    if (entry != null) {
                        try (var bytes = jar.getInputStream(entry)) {
                            var origin = new ArchiveClass(archive, sha256(bytes));
                            if (archives.putIfAbsent(type, origin) != null) {
                                throw new IllegalArgumentException("Competing archive definitions for " + type);
                            }
                        }
                    }
                }
            }
        }
        if (classpath.isEmpty()) {
            throw new IllegalArgumentException("Expected at least one explicit classpath archive");
        }
        var compiler = ToolProvider.getSystemJavaCompiler();
        var diagnostics = new DiagnosticCollector<JavaFileObject>();
        var occurrences = new ArrayList<Occurrence>();
        try (var files = compiler.getStandardFileManager(diagnostics, null, StandardCharsets.UTF_8)) {
            files.setLocationFromPaths(StandardLocation.CLASS_PATH, classpath.stream().map(Witness::path).toList());
            files.setLocationFromPaths(StandardLocation.SOURCE_PATH, List.of());
            for (var candidate : archives.entrySet()) {
                var selected = files.getJavaFileForInput(
                    StandardLocation.CLASS_PATH, candidate.getKey(), JavaFileObject.Kind.CLASS);
                if (selected == null) {
                    throw new IllegalArgumentException("Compiler classpath lookup omitted " + candidate.getKey());
                }
                try (var bytes = selected.openInputStream()) {
                    if (!candidate.getValue().classHash().equals(sha256(bytes))) {
                        throw new IllegalArgumentException("Compiler classpath lookup disagreed for " + candidate.getKey());
                    }
                }
            }
            var task = (JavacTask) compiler.getTask(null, files, diagnostics,
                List.of("-proc:none", "--release", args[2]), null,
                sources.values().stream().map(SourceSnapshot::compilerInput).toList());
            var units = new ArrayList<CompilationUnitTree>();
            task.parse().forEach(units::add);
            task.analyze();
            if (diagnostics.getDiagnostics().stream().anyMatch(d -> d.getKind() == Diagnostic.Kind.ERROR)) {
                throw new IllegalArgumentException("Compiler refused the selected source or classpath");
            }
            var trees = Trees.instance(task);
            var attributedSources = new HashSet<Path>();
            for (var unit : units) {
                var unitPath = Path.of(unit.getSourceFile().toUri()).toRealPath();
                if (!sources.containsKey(unitPath) || !attributedSources.add(unitPath)) {
                    throw new IllegalArgumentException("Unexpected compiler source unit: " + unitPath);
                }
                if (!unitPath.equals(source.path())) {
                    continue;
                }
                new TreePathScanner<Void, Void>() {
                    @Override
                    public Void visitAnnotation(AnnotationTree node, Void ignored) {
                        var symbol = trees.getElement(new TreePath(getCurrentPath(), node.getAnnotationType()));
                        if (symbol instanceof TypeElement type
                                && type.getKind() == ElementKind.ANNOTATION_TYPE
                                && trees.getPath(type) == null) {
                            String binaryName = task.getElements().getBinaryName(type).toString();
                            var archive = archives.get(binaryName);
                            if (archive != null && task.getElements().getModuleOf(type).isUnnamed()) {
                                var positions = trees.getSourcePositions();
                                int start = Math.toIntExact(positions.getStartPosition(unit, node));
                                int end = Math.toIntExact(positions.getEndPosition(unit, node));
                                if (!hasByteSpan(offsets, start, end)) {
                                    throw new IllegalArgumentException("Missing byte span for demanded annotation");
                                }
                                occurrences.add(new Occurrence(
                                    offsets[start], offsets[end], binaryName, archive,
                                    methodOwner(task, trees, unit, getCurrentPath(), offsets),
                                    typeOwner(task, trees, unit, getCurrentPath(), offsets),
                                    fieldOwner(task, trees, unit, getCurrentPath(), offsets),
                                    annotationMembers(task, trees, getCurrentPath(), node)));
                            }
                        }
                        return super.visitAnnotation(node, ignored);
                    }
                }.scan(unit, null);
            }
            if (!attributedSources.equals(sources.keySet())) {
                throw new IllegalArgumentException("Compiler did not return every submitted source unit");
            }
        }
        for (var input : classpath) {
            requireCurrent(input);
        }
        for (var input : sources.values()) {
            requireCurrent(input.witness());
        }
        requireCurrent(demandFile.witness());
        // Text fields are base64 UTF-8 so paths and identity cannot split records.
        // Shared annotation syntax can be attributed to several field declarations.
        // Each consecutive annotation/owner/member group remains independently
        // attributed, with one written span shared by its compiler field owners.
        var annotationStarts = new HashSet<Integer>();
        boolean sharedAnnotation = false;
        for (var occurrence : occurrences) {
            sharedAnnotation |= !annotationStarts.add(occurrence.start());
        }
        System.out.printf("schema\t%d\t%s\t%s\t%s%n", sharedAnnotation ? 8 : 7,
            encode(Runtime.version().toString()), args[2], demandFile.witness().hash());
        System.out.printf("source\t%s\t%s%n", encode(source.path().toString()), source.hash());
        for (var snapshot : sources.values()) {
            var peer = snapshot.witness();
            if (!peer.path().equals(source.path())) {
                System.out.printf("peer\t%s\t%s%n", encode(peer.path().toString()), peer.hash());
            }
        }
        for (var archive : classpath) {
            System.out.printf("classpath\t%s\t%s%n", encode(archive.path().toString()), archive.hash());
        }
        for (var demand : demands.stream().sorted().toList()) {
            System.out.printf("demand\t%s%n", encode(demand));
        }
        for (var occurrence : occurrences) {
            System.out.printf("annotation\t%d\t%d\t%s\t%s\t%s\t%s%n",
                occurrence.start(), occurrence.end(), encode(occurrence.type()),
                encode(occurrence.origin().archive().path().toString()), occurrence.origin().archive().hash(),
                occurrence.origin().classHash());
            if (occurrence.method() != null) {
                var method = occurrence.method();
                System.out.printf("method\t%d\t%d\t%d\t%s\t%s\t%s",
                    occurrence.start(), method.start(), method.end(),
                    encode(method.binaryType()), encode(method.name()), method.directType() ? "direct" : "inherited");
                for (String parameter : method.parameters()) {
                    System.out.printf("\t%s", encode(parameter));
                }
                System.out.println();
                System.out.printf("operation\t%d\t%s%n", occurrence.start(), encode(method.descriptor()));
            }
            if (occurrence.typeOwner() != null) {
                var type = occurrence.typeOwner();
                System.out.printf("type\t%d\t%d\t%d\t%s%n",
                    occurrence.start(), type.start(), type.end(), encode(type.binaryType()));
            }
            if (occurrence.field() != null) {
                var field = occurrence.field();
                System.out.printf("field\t%d\t%d\t%d\t%s\t%s\t%s%n", occurrence.start(),
                    field.start(), field.end(), encode(field.binaryType()), encode(field.name()),
                    encode(field.descriptor()));
            }
            for (var member : occurrence.members()) {
                System.out.printf("member\t%d\t%s\t%s\t%s", occurrence.start(),
                    encode(member.name()), member.explicit() ? "explicit" : "default",
                    member.kind());
                for (String value : member.values()) {
                    System.out.printf("\t%s", encode(value));
                }
                System.out.println();
            }
        }
    }

    private static List<AnnotationMember> annotationMembers(JavacTask task, Trees trees,
                                                            TreePath annotation, AnnotationTree node) {
        var modifiers = annotation.getParentPath();
        if (modifiers == null || !(modifiers.getLeaf() instanceof ModifiersTree)
                || modifiers.getParentPath() == null) {
            return List.of();
        }
        var declaration = trees.getElement(modifiers.getParentPath());
        if (declaration == null) {
            return List.of();
        }
        var mirrors = declaration.getAnnotationMirrors().stream()
            .filter(mirror -> trees.getTree(declaration, mirror) == node)
            .toList();
        if (mirrors.size() != 1) {
            return List.of();
        }
        var mirror = mirrors.getFirst();
        var explicit = mirror.getElementValues();
        var result = new ArrayList<AnnotationMember>();
        for (var entry : task.getElements().getElementValuesWithDefaults(mirror).entrySet()) {
            var member = entry.getKey();
            var name = member.getSimpleName().toString();
            var written = explicit.containsKey(member);
            var value = entry.getValue().getValue();
            if (value instanceof String scalar) {
                result.add(new AnnotationMember(name, written, "scalar", List.of(scalar)));
            } else if (value instanceof Boolean scalar) {
                result.add(new AnnotationMember(name, written, "boolean", List.of(scalar.toString())));
            } else if (value instanceof List<?> array
                    && member.getReturnType() instanceof javax.lang.model.type.ArrayType type
                    && task.getTypes().isSameType(type.getComponentType(),
                        task.getElements().getTypeElement("java.lang.String").asType())) {
                var strings = new ArrayList<String>();
                for (Object item : array) {
                    if (item instanceof AnnotationValue annotationValue
                            && annotationValue.getValue() instanceof String text) {
                        strings.add(text);
                    }
                }
                if (strings.size() == array.size()) {
                    result.add(new AnnotationMember(name, written, "array", List.copyOf(strings)));
                } else if (written) {
                    result.add(new AnnotationMember(name, true, "unprojected", List.of()));
                }
            } else if (written) {
                result.add(new AnnotationMember(name, true, "unprojected", List.of()));
            }
        }
        result.sort(java.util.Comparator.comparing(AnnotationMember::name));
        return List.copyOf(result);
    }

    private static MethodOwner methodOwner(JavacTask task, Trees trees, CompilationUnitTree unit,
                                           TreePath annotation, int[] offsets) {
        var modifiers = annotation.getParentPath();
        var enclosing = modifiers == null ? null : modifiers.getParentPath();
        if (enclosing == null || !(modifiers.getLeaf() instanceof ModifiersTree)
                || !(enclosing.getLeaf() instanceof MethodTree method)
                || !(trees.getElement(enclosing) instanceof ExecutableElement symbol)
                || symbol.getKind() != ElementKind.METHOD
                || !(symbol.getEnclosingElement() instanceof TypeElement owner)) {
            return null;
        }
        var positions = trees.getSourcePositions();
        int start = Math.toIntExact(positions.getStartPosition(unit, method));
        int end = Math.toIntExact(positions.getEndPosition(unit, method));
        if (!hasByteSpan(offsets, start, end)) {
            throw new IllegalArgumentException("Missing byte span for demanded annotation method");
        }
        var parameters = symbol.getParameters().stream()
            .map(parameter -> task.getTypes().erasure(parameter.asType()).toString())
            .toList();
        var descriptor = new StringBuilder("(");
        for (var parameter : symbol.getParameters()) {
            descriptor.append(jvmType(task, task.getTypes().erasure(parameter.asType())));
        }
        descriptor.append(')').append(jvmType(task, task.getTypes().erasure(symbol.getReturnType())));
        var object = task.getElements().getTypeElement("java.lang.Object");
        boolean directType = owner.getKind() == ElementKind.CLASS && owner.getInterfaces().isEmpty()
            && task.getTypes().isSameType(owner.getSuperclass(), object.asType());
        return new MethodOwner(offsets[start], offsets[end],
            task.getElements().getBinaryName(owner).toString(), symbol.getSimpleName().toString(),
            directType, parameters, descriptor.toString());
    }

    private static String jvmType(JavacTask task, javax.lang.model.type.TypeMirror type) {
        return switch (type.getKind()) {
            case BOOLEAN -> "Z";
            case BYTE -> "B";
            case CHAR -> "C";
            case SHORT -> "S";
            case INT -> "I";
            case LONG -> "J";
            case FLOAT -> "F";
            case DOUBLE -> "D";
            case VOID -> "V";
            case ARRAY -> "[" + jvmType(task, ((javax.lang.model.type.ArrayType) type).getComponentType());
            case DECLARED -> "L" + task.getElements().getBinaryName(
                (TypeElement) ((javax.lang.model.type.DeclaredType) type).asElement()
            ).toString().replace('.', '/') + ";";
            default -> throw new IllegalArgumentException("No JVM descriptor for " + type);
        };
    }

    private static TypeOwner typeOwner(JavacTask task, Trees trees, CompilationUnitTree unit,
                                       TreePath annotation, int[] offsets) {
        var modifiers = annotation.getParentPath();
        var enclosing = modifiers == null ? null : modifiers.getParentPath();
        if (enclosing == null || !(modifiers.getLeaf() instanceof ModifiersTree)
                || !(enclosing.getLeaf() instanceof ClassTree declaration)
                || !(trees.getElement(enclosing) instanceof TypeElement type)) {
            return null;
        }
        var positions = trees.getSourcePositions();
        int start = Math.toIntExact(positions.getStartPosition(unit, declaration));
        int end = Math.toIntExact(positions.getEndPosition(unit, declaration));
        if (!hasByteSpan(offsets, start, end)) {
            throw new IllegalArgumentException("Missing byte span for demanded annotation type owner");
        }
        return new TypeOwner(offsets[start], offsets[end], task.getElements().getBinaryName(type).toString());
    }

    private static FieldOwner fieldOwner(JavacTask task, Trees trees, CompilationUnitTree unit,
                                         TreePath annotation, int[] offsets) {
        var modifiers = annotation.getParentPath();
        var enclosing = modifiers == null ? null : modifiers.getParentPath();
        if (enclosing == null || !(modifiers.getLeaf() instanceof ModifiersTree)
                || !(enclosing.getLeaf() instanceof VariableTree declaration)) {
            return null;
        }
        var field = trees.getElement(enclosing);
        if (field == null || field.getKind() != ElementKind.FIELD
                || !(field.getEnclosingElement() instanceof TypeElement type)) {
            return null;
        }
        var positions = trees.getSourcePositions();
        int start = Math.toIntExact(positions.getStartPosition(unit, declaration));
        int end = Math.toIntExact(positions.getEndPosition(unit, declaration));
        if (!hasByteSpan(offsets, start, end)) {
            throw new IllegalArgumentException("Missing byte span for demanded annotation field owner");
        }
        return new FieldOwner(offsets[start], offsets[end],
            task.getElements().getBinaryName(type).toString(), field.getSimpleName().toString(),
            jvmType(task, task.getTypes().erasure(field.asType())));
    }

    private static boolean hasByteSpan(int[] offsets, int start, int end) {
        return start >= 0 && end > start && end < offsets.length
            && offsets[start] >= 0 && offsets[end] >= 0;
    }

    private static int[] utf8Offsets(String source) {
        int[] offsets = new int[source.length() + 1];
        int bytes = 0;
        for (int index = 0; index < source.length();) {
            offsets[index] = bytes;
            int point = source.codePointAt(index);
            if (point < 0x80) {
                bytes += 1;
            } else if (point < 0x800) {
                bytes += 2;
            } else if (point < 0x10000) {
                bytes += 3;
            } else {
                offsets[++index] = -1;
                bytes += 4;
            }
            index++;
        }
        offsets[source.length()] = bytes;
        return offsets;
    }

    private static SourceSnapshot sourceSnapshot(Path path) throws IOException {
        path = path.toRealPath();
        byte[] bytes = Files.readAllBytes(path);
        String text = StandardCharsets.UTF_8.newDecoder().decode(ByteBuffer.wrap(bytes)).toString();
        String hash = HexFormat.of().formatHex(sha256Digest().digest(bytes));
        return new SourceSnapshot(new Witness(path, hash), text);
    }

    private static Witness witness(Path path) throws Exception {
        path = path.toRealPath();
        try (var input = Files.newInputStream(path)) {
            return new Witness(path, sha256(input));
        }
    }

    private static String sha256(InputStream input) throws IOException {
        var digest = sha256Digest();
        byte[] buffer = new byte[65536];
        for (int read; (read = input.read(buffer)) != -1;) {
            digest.update(buffer, 0, read);
        }
        return HexFormat.of().formatHex(digest.digest());
    }

    private static MessageDigest sha256Digest() {
        try {
            return MessageDigest.getInstance("SHA-256");
        } catch (java.security.NoSuchAlgorithmException unavailable) {
            throw new IllegalStateException("Required SHA-256 provider unavailable", unavailable);
        }
    }

    private static void requireCurrent(Witness input) throws Exception {
        if (!input.equals(witness(input.path()))) {
            throw new IllegalStateException("Compiler input changed during collection");
        }
    }

    private static String encode(String value) {
        return Base64.getEncoder().encodeToString(value.getBytes(StandardCharsets.UTF_8));
    }
}
