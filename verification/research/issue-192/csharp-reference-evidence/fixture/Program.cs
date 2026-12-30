using System;
using CleanCtx.ReferenceEvidence;
using Microsoft.AspNetCore.Builder;
using Microsoft.AspNetCore.Mvc;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.Extensions.Logging;

var builder = WebApplication.CreateBuilder(args);
builder.Logging.ClearProviders();
builder.Services.AddControllers();
await using var application = builder.Build();
application.MapControllers();
Console.WriteLine(EndpointManifest.Capture("orders", application, typeof(OrdersController).Assembly));

public sealed class OrdersController : ControllerBase
{
    [HttpGet("/orders/{id}")]
    public string Read(int id) => id.ToString();

    [NonAction]
    [Foreign.HttpGet("/orders/{id}")]
    public string Decoy(int id) => id.ToString();
}

namespace Foreign
{
    internal interface IOrderIdentity : IEquatable<int> { }

    [AttributeUsage(AttributeTargets.Method)]
    public sealed class HttpGetAttribute(string route) : Attribute
    {
        public string Route { get; } = route;
    }
}
