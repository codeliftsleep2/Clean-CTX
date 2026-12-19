// src/dotnet_meta/aspnet.rs
//
// ASP.NET Core extraction — Controllers, Minimal APIs, actions, models, auth.
//
// Detects:
// - `[ApiController]` / `[Controller]` classes
// - `[Route("...")]` on class or method
// - HTTP verb attributes: `[HttpGet]`, `[HttpPost]`, `[HttpPut]`, `[HttpDelete]`, `[HttpPatch]`
// - Action methods with parameters and return types
// - `[Authorize]` with optional policy/roles
// - `[FromBody]`, `[FromRoute]`, `[FromQuery]` parameter bindings
// - Input/output model DTOs

use super::markers::{
    build_action_line, build_api_controller_line, build_auth_line, build_controller_line,
};
use crate::compression::Fidelity;
use crate::dotnet_meta::MetaBlock;

pub(crate) struct AspNetAnalysis {
    pub block: MetaBlock,
}

/// Extract ASP.NET Core markers from a single class capture.
///
/// Returns `None` when the class is not an ASP.NET Core construct.
pub fn extract_aspnet(class_source: &str, fidelity: Fidelity) -> Option<MetaBlock> {
    analyze_aspnet(class_source, fidelity).map(|analysis| analysis.block)
}

pub(crate) fn analyze_aspnet(class_source: &str, fidelity: Fidelity) -> Option<AspNetAnalysis> {
    #[cfg(test)]
    super::class_analysis_metrics::record_analysis();

    // Detect controller class
    let has_controller_attribute =
        class_source.contains("[ApiController]") || class_source.contains("[Controller]");
    let is_controller = has_controller_attribute
        || class_source.contains(": ControllerBase")
        || class_source.contains(": Controller");

    if !is_controller {
        return None;
    }

    analyze_controller_markers(class_source, fidelity)
}

/// Render markers for a textual ASP.NET candidate. This function has no
/// semantic authority; resolved C# identities own durable controller facts.
fn analyze_controller_markers(class_source: &str, fidelity: Fidelity) -> Option<AspNetAnalysis> {
    let mut lines = Vec::new();

    // Extract class name
    let class_name = super::written_operands::class_name(class_source)?;

    // Detect ApiController attribute
    if class_source.contains("[ApiController]") {
        lines.push(build_api_controller_line(class_name));
    }

    // Detect controller with route
    let route = extract_route(class_source);
    lines.push(build_controller_line(class_name, route.as_deref()));

    // Detect authorization
    if class_source.contains("[Authorize]") || class_source.contains("[Authorize(") {
        let policy = extract_authorize_policy(class_source);
        lines.push(build_auth_line(policy.as_deref()));
    }

    // Extract actions (methods with HTTP verb attributes)
    if fidelity != Fidelity::Low {
        lines.extend(action_markers(class_source));
    }

    // Extract models/DTOs
    if fidelity == Fidelity::High {
        lines.extend(extract_models(class_source));
    }

    if lines.is_empty() {
        None
    } else {
        Some(AspNetAnalysis {
            block: MetaBlock { lines },
        })
    }
}

/// Extract route template from [Route("...")] attribute.
fn extract_route(source: &str) -> Option<String> {
    if let Some(pos) = source.find("[Route(") {
        let start = pos + "[Route(".len();
        let rest = &source[start..];
        if let Some(quote_end) = rest.find('"') {
            let route = rest[..quote_end].to_string();
            return Some(route);
        }
    }
    None
}

/// Extract authorization policy from [Authorize(Policy = "...")] or [Authorize(Roles = "...")].
fn extract_authorize_policy(source: &str) -> Option<String> {
    if let Some(pos) = source.find("[Authorize(") {
        let start = pos + "[Authorize(".len();
        let rest = &source[start..];
        if let Some(policy_pos) = rest.find("Policy = \"") {
            let policy_start = policy_pos + "Policy = \"".len();
            if let Some(quote_end) = rest[policy_start..].find('"') {
                return Some(rest[policy_start..policy_start + quote_end].to_string());
            }
        }
        if let Some(roles_pos) = rest.find("Roles = \"") {
            let roles_start = roles_pos + "Roles = \"".len();
            if let Some(quote_end) = rest[roles_start..].find('"') {
                return Some(rest[roles_start..roles_start + quote_end].to_string());
            }
        }
    }
    None
}

/// Preserve the written marker contract of one occurrence per verb.
fn action_markers(class_source: &str) -> impl Iterator<Item = String> {
    super::semantic::aspnet_http_profile::written_methods().filter_map(move |(prefix, method)| {
        let (_, trailing) = class_source.split_once(prefix)?;
        let (name, params, return_type) = extract_method_signature(trailing)?;
        Some(build_action_line(method.as_str(), name, params, return_type))
    })
}

fn extract_method_signature(source: &str) -> Option<(&str, &str, Option<&str>)> {
    for visibility in ["public ", "private ", "protected ", "internal "] {
        if let Some((_, rest)) = source.split_once(visibility)
            && let Some((signature, params)) = rest.split_once('(')
        {
            let (params, _) = params.split_once(')')?;
            let method_name = signature.split_whitespace().last()?;
            // The historical marker renders the final signature token.
            let return_type = signature.rsplit_once(' ').map(|(_, token)| token);
            return Some((method_name, params, return_type));
        }
    }
    None
}

/// Extract model/DTO references from action parameters.
fn extract_models(class_source: &str) -> Vec<String> {
    let mut models = Vec::new();

    if let Some(pos) = class_source.find("[FromBody]") {
        let rest = &class_source[pos + "[FromBody]".len()..];
        if let Some(paren_pos) = rest.find('(') {
            let param_type = &rest[..paren_pos];
            if let Some(type_name) = param_type.split_whitespace().last() {
                if !type_name.is_empty() && !is_primitive(type_name) {
                    models.push(super::markers::build_model_line(type_name));
                }
            }
        }
    }

    models
}

/// Check if a type is a primitive (skip these).
fn is_primitive(type_name: &str) -> bool {
    matches!(
        type_name,
        "int" | "long" | "string" | "bool" | "double" | "float" | "decimal" | "Guid" | "DateTime"
    )
}

#[cfg(test)]
#[path = "../tests/dotnet_meta/aspnet.rs"]
mod tests;
