using Microsoft.AspNetCore.Mvc.Routing;

namespace CleanCtx.Fixture;

public sealed class CatalogGetAttribute(string route)
    : HttpMethodAttribute(new[] { "GET" }, route)
{
}
