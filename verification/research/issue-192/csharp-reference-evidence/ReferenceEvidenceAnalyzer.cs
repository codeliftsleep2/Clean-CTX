using System.Collections.Immutable;
using System.Reflection.PortableExecutable;
using System.Reflection.Metadata;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Microsoft.CodeAnalysis.Diagnostics;

namespace CleanCtx.ReferenceEvidence;

[DiagnosticAnalyzer(LanguageNames.CSharp)]
public sealed class ReferenceEvidenceAnalyzer : DiagnosticAnalyzer
{
    private static readonly DiagnosticDescriptor Receipt = new(
        "CCTX0192", "Exact referenced C# attribute", "{0}", "CleanCtxEvidence",
        DiagnosticSeverity.Info, isEnabledByDefault: true);
    private static readonly DiagnosticDescriptor CompilationReceipt = new(
        "CCTX0193", "Observed C# compilation inputs", "{0}", "CleanCtxEvidence",
        DiagnosticSeverity.Info, isEnabledByDefault: true);

    public override ImmutableArray<DiagnosticDescriptor> SupportedDiagnostics => [Receipt, CompilationReceipt];

    public override void Initialize(AnalysisContext context)
    {
        context.ConfigureGeneratedCodeAnalysis(GeneratedCodeAnalysisFlags.None);
        context.RegisterCompilationStartAction(start =>
        {
            var inputs = start.Options.AdditionalFiles
                .Where(file => Path.GetFileName(file.Path) == "clean-ctx-attribute-demands.txt")
                .Take(2).ToArray();
            if (inputs.Length != 1)
                return;
            var text = inputs[0].GetText(start.CancellationToken);
            if (text is null)
                return;
            var demands = text.Lines.Select(line => line.ToString().Trim())
                .Where(line => line.Length > 0).ToHashSet(StringComparer.Ordinal);
            if (demands.Count == 0)
                return;

            var references = new Dictionary<IAssemblySymbol, PortableExecutableReference?>(
                SymbolEqualityComparer.Default);
            foreach (var reference in start.Compilation.References.OfType<PortableExecutableReference>())
            {
                if (start.Compilation.GetAssemblyOrModuleSymbol(reference) is IAssemblySymbol assembly
                    && !references.TryAdd(assembly, reference))
                    references[assembly] = null;
            }
            var fingerprints = new Dictionary<PortableExecutableReference, string?>();
            var sourceHashes = new Dictionary<SyntaxTree, string>();
            start.RegisterSemanticModelAction(model => Observe(model, demands, references, fingerprints, sourceHashes));
            start.RegisterCompilationEndAction(end => ObserveCompilation(end, fingerprints, sourceHashes));
        });
    }

    private static void Observe(
        SemanticModelAnalysisContext context,
        HashSet<string> demands,
        Dictionary<IAssemblySymbol, PortableExecutableReference?> references,
        Dictionary<PortableExecutableReference, string?> fingerprints,
        Dictionary<SyntaxTree, string> sourceHashes)
    {
        var tree = context.SemanticModel.SyntaxTree;
        if (!Path.IsPathFullyQualified(tree.FilePath))
            return;
        var root = tree.GetRoot(context.CancellationToken);
        var source = tree.GetText(context.CancellationToken).ToString();
        string? sourceHash = null;
        var textOffset = 0;
        var byteOffset = 0;
        foreach (var attribute in root.DescendantNodes().OfType<AttributeSyntax>())
        {
            var symbol = context.SemanticModel.GetSymbolInfo(attribute, context.CancellationToken);
            if (symbol.Symbol is not IMethodSymbol constructor || symbol.CandidateReason != CandidateReason.None)
                continue;
            var type = constructor.ContainingType.ToDisplayString();
            if (!demands.Contains(type)
                || !references.TryGetValue(constructor.ContainingAssembly, out var reference)
                || reference?.FilePath is not string path
                || !Path.IsPathFullyQualified(path))
                continue;
            if (!fingerprints.TryGetValue(reference, out var assemblyHash))
            {
                assemblyHash = HashLoadedReference(reference, path);
                fingerprints.Add(reference, assemblyHash);
            }
            if (assemblyHash is null)
                continue;
            if (sourceHash is null)
            {
                sourceHash = Hash(Encoding.UTF8.GetBytes(source));
                sourceHashes.Add(tree, sourceHash);
            }
            // DescendantNodes walks in source order. Advancing the offset
            // avoids rereading the file prefix for each requested attribute.
            byteOffset += Encoding.UTF8.GetByteCount(source.AsSpan(textOffset, attribute.SpanStart - textOffset));
            textOffset = attribute.SpanStart;
            var declaration = attribute.Parent?.Parent as MethodDeclarationSyntax;
            var action = declaration is null
                ? null
                : context.SemanticModel.GetDeclaredSymbol(declaration, context.CancellationToken);
            var operation = action is null ? null : OperationKey(action);
            var receipt = JsonSerializer.Serialize(new
            {
                source = tree.FilePath,
                source_hash = sourceHash,
                start = byteOffset,
                end = byteOffset + Encoding.UTF8.GetByteCount(source.AsSpan(textOffset, attribute.Span.Length)),
                type,
                assembly = path,
                assembly_identity = constructor.ContainingAssembly.Identity.ToString(),
                assembly_hash = assemblyHash,
                operation,
                action_start = operation is null ? (int?)null : Encoding.UTF8.GetByteCount(source.AsSpan(0, declaration!.SpanStart)),
                action_end = operation is null ? (int?)null : Encoding.UTF8.GetByteCount(source.AsSpan(0, declaration!.Span.End)),
                application_assembly = operation is null ? null : action!.ContainingAssembly.Identity.ToString(),
            });
            context.ReportDiagnostic(Diagnostic.Create(Receipt, attribute.GetLocation(), receipt));
        }
    }

    private static void ObserveCompilation(
        CompilationAnalysisContext context,
        Dictionary<PortableExecutableReference, string?> fingerprints,
        Dictionary<SyntaxTree, string> sourceHashes)
    {
        var paths = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (var tree in context.Compilation.SyntaxTrees)
        {
            if (!Path.IsPathFullyQualified(tree.FilePath))
                return;
            var text = tree.GetText(context.CancellationToken);
            if (!sourceHashes.TryGetValue(tree, out var textHash))
                textHash = Hash(Encoding.UTF8.GetBytes(text.ToString()));
            var hash = HashObservedSource(tree.FilePath, text.Encoding, textHash);
            if (hash is null)
                return;
            if (!paths.TryAdd(tree.FilePath, hash))
                return;
        }
        var sources = paths.OrderBy(entry => entry.Key, StringComparer.Ordinal).ToArray();
        paths.Clear();
        foreach (var input in context.Compilation.References)
        {
            if (input is not PortableExecutableReference reference ||
                reference.FilePath is not string path || !Path.IsPathFullyQualified(path))
                return;
            if (!fingerprints.TryGetValue(reference, out var hash))
                hash = HashLoadedReference(reference, path);
            if (hash is null)
                return;
            if (!paths.TryAdd(path, hash) && paths[path] != hash)
                return;
        }
        var manifest = JsonSerializer.Serialize(new
        {
            assembly = context.Compilation.Assembly.Identity.ToString(),
            sources = sources.Select(entry => new { path = entry.Key, hash = entry.Value }),
            references = paths.OrderBy(entry => entry.Key, StringComparer.Ordinal)
                .Select(entry => new { path = entry.Key, hash = entry.Value }),
        });
        context.ReportDiagnostic(Diagnostic.Create(CompilationReceipt, Location.None, manifest));
    }

    private static string? HashObservedSource(string path, Encoding? encoding, string textHash)
    {
        try
        {
            var bytes = File.ReadAllBytes(path);
            using var input = new MemoryStream(bytes, writable: false);
            using var reader = new StreamReader(input, encoding ?? Encoding.UTF8, detectEncodingFromByteOrderMarks: true);
            var observed = Hash(Encoding.UTF8.GetBytes(reader.ReadToEnd()));
            return observed == textHash ? Hash(bytes) : null;
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            return null;
        }
    }

    private static string? OperationKey(IMethodSymbol method)
    {
        var type = method.ContainingType;
        if (type.ContainingType is not null || type.Arity != 0 || method.Arity != 0 ||
            method.MethodKind != MethodKind.Ordinary)
            return null;
        var parameters = new List<string>();
        foreach (var parameter in method.Parameters)
        {
            if (parameter.RefKind != RefKind.None ||
                parameter.Type is not INamedTypeSymbol { ContainingType: null, Arity: 0 } named)
                return null;
            parameters.Add(MetadataName(named));
        }
        return $"{MetadataName(type)}::{method.MetadataName}({string.Join(",", parameters)})";
    }

    private static string MetadataName(INamedTypeSymbol type) =>
        type.ContainingNamespace.IsGlobalNamespace
            ? type.MetadataName
            : $"{type.ContainingNamespace.ToDisplayString()}.{type.MetadataName}";

    private static unsafe string? HashLoadedReference(PortableExecutableReference reference, string path)
    {
        try
        {
            using var acquired = reference.GetMetadata();
            if (acquired is not AssemblyMetadata metadata)
                return null;
            var modules = metadata.GetModules();
            if (modules.Length != 1)
                return null;
            var bytes = File.ReadAllBytes(path);
            using var stream = new MemoryStream(bytes, writable: false);
            using var pe = new PEReader(stream);
            var loaded = modules[0].GetMetadataReader();
            var loadedBytes = new ReadOnlySpan<byte>(loaded.MetadataPointer, loaded.MetadataLength);
            return loadedBytes.SequenceEqual(pe.GetMetadata().GetContent().AsSpan()) ? Hash(bytes) : null;
        }
        catch (Exception error) when (error is IOException or BadImageFormatException or UnauthorizedAccessException)
        {
            return null;
        }
    }

    private static string Hash(byte[] bytes) => Convert.ToHexString(SHA256.HashData(bytes)).ToLowerInvariant();
}
