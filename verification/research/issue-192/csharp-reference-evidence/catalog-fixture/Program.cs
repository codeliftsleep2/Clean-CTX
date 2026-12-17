using System;
using CleanCtx.Fixture;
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
    [CatalogGet("/orders/{id}")]
    public string Read(int id) => id.ToString();
}
