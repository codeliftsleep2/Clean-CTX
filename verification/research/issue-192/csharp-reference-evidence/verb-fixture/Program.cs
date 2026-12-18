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

    [HttpPost("/orders/{id}")]
    public string Create(int id) => id.ToString();

    [HttpPut("/orders/{id}")]
    public string Replace(int id) => id.ToString();

    [HttpDelete("/orders/{id}")]
    public string Remove(int id) => id.ToString();

    [HttpPatch("/orders/{id}")]
    public string Update(int id) => id.ToString();

    [HttpHead("/orders/{id}")]
    public string Head(int id) => id.ToString();

    [HttpOptions("/orders/{id}")]
    public string Options(int id) => id.ToString();
}
