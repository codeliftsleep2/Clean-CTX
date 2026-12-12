using System.Reflection;
using System.Reflection.Metadata;
using System.Reflection.PortableExecutable;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text.Json;
using Microsoft.AspNetCore.Mvc.Controllers;
using Microsoft.AspNetCore.Routing;

namespace CleanCtx.ReferenceEvidence;

public static class EndpointManifest
{
    /// <summary>Observe already registered controller actions without invoking them.</summary>
    public static string Capture(string service, IEndpointRouteBuilder application, Assembly serviceAssembly)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(service);
        var images = new Dictionary<Assembly, string?>();
        var serviceHash = ReadLoadedImageHash(serviceAssembly);
        images.Add(serviceAssembly, serviceHash);
        var registrations = new List<Registration>();
        var seen = new HashSet<Microsoft.AspNetCore.Http.Endpoint>(ReferenceEqualityComparer.Instance);
        foreach (var endpoint in application.DataSources.SelectMany(source => source.Endpoints))
        {
            if (!seen.Add(endpoint))
                continue;
            if (endpoint is not RouteEndpoint routeEndpoint)
                continue;
            var action = endpoint.Metadata.GetMetadata<ControllerActionDescriptor>();
            if (action is null)
                continue;
            var method = action.MethodInfo;
            var key = OperationKey(method);
            if (key is null || method.DeclaringType is null)
                continue;
            var assembly = method.DeclaringType.Assembly;
            if (!images.TryGetValue(assembly, out var image))
            {
                image = ReadLoadedImageHash(assembly);
                images.Add(assembly, image);
            }
            if (image is null)
                continue;
            registrations.Add(new Registration(
                key,
                assembly.FullName ?? "",
                image,
                method.Module.ModuleVersionId,
                method.MetadataToken,
                endpoint.Metadata.GetMetadata<IHttpMethodMetadata>()?.HttpMethods.ToArray() ?? [],
                routeEndpoint.RoutePattern.RawText));
        }
        var serviceImage = serviceHash is not null && serviceAssembly.FullName is string identity
            ? new ServiceImage(identity, serviceHash, serviceAssembly.ManifestModule.ModuleVersionId)
            : null;
        var mvcAssembly = typeof(ControllerActionDescriptor).Assembly;
        var runtime = new RuntimeIdentity(RuntimeInformation.FrameworkDescription, mvcAssembly.FullName,
            mvcAssembly.GetCustomAttribute<AssemblyInformationalVersionAttribute>()?.InformationalVersion);
        return JsonSerializer.Serialize(new Manifest(1, service, seen.Count, serviceImage, runtime, registrations), new JsonSerializerOptions
        {
            PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower,
        });
    }

    private static string? OperationKey(MethodInfo method)
    {
        var type = method.DeclaringType;
        if (type?.FullName is not string owner || type.IsNested ||
            type.IsGenericType || method.IsGenericMethod)
            return null;
        var parameters = new List<string>();
        foreach (var parameter in method.GetParameters())
        {
            var parameterType = parameter.ParameterType;
            if (parameterType.IsByRef || parameterType.IsPointer || parameterType.IsArray ||
                parameterType.IsGenericType || parameterType.IsNested ||
                parameterType.FullName is not string name)
                return null;
            parameters.Add(name);
        }
        return $"{owner}::{method.Name}({string.Join(",", parameters)})";
    }

    private static unsafe string? ReadLoadedImageHash(Assembly assembly)
    {
        if (assembly.IsDynamic || string.IsNullOrEmpty(assembly.Location))
            return null;
        try
        {
            var bytes = File.ReadAllBytes(assembly.Location);
            using var stream = new MemoryStream(bytes, writable: false);
            using var pe = new PEReader(stream);
            var metadata = pe.GetMetadataReader();
            var module = metadata.GetGuid(metadata.GetModuleDefinition().Mvid);
            if (module == Guid.Empty || module != assembly.ManifestModule.ModuleVersionId ||
                !assembly.TryGetRawMetadata(out var loaded, out var length) ||
                !new ReadOnlySpan<byte>(loaded, length).SequenceEqual(pe.GetMetadata().GetContent().AsSpan()))
                return null;
            return Convert.ToHexString(SHA256.HashData(bytes)).ToLowerInvariant();
        }
        catch (Exception error) when (error is IOException or BadImageFormatException or UnauthorizedAccessException)
        {
            return null;
        }
    }

    private sealed record Manifest(int Schema, string Service, int ObservedEndpoints, ServiceImage? ServiceImage, RuntimeIdentity Runtime, List<Registration> Registrations);
    private sealed record RuntimeIdentity(string FrameworkDescription, string? MvcAssemblyIdentity, string? MvcInformationalVersion);
    private sealed record ServiceImage(string AssemblyIdentity, string AssemblyHash, Guid ModuleMvid);
    private sealed record Registration(
        string Operation, string AssemblyIdentity, string AssemblyHash, Guid ModuleMvid, int MethodToken,
        string[] HttpMethods, string? RouteTemplate);
}
