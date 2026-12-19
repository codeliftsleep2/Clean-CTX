// src/dotnet_meta/general.rs
//
// General .NET patterns — Services, DI, validation, identity, caching, logging.
//
// Detects:
// - Service classes (interfaces, implementations)
// - DI registration patterns (AddScoped, AddSingleton, AddTransient, AddDbContext)
// - Validation attributes ([Required], [StringLength], etc.)
// - Identity/authentication (UserManager, SignInManager, [Authorize])
// - Caching (IMemoryCache, IDistributedCache, [ResponseCache])
// - Logging (ILogger<T>, ILoggerFactory)
// - Background jobs (BackgroundJob, RecurringJob)

use super::markers::{
    build_cache_line, build_common_line, build_custom_validator_line, build_di_line,
    build_identity_line, build_job_line, build_jwt_line, build_log_line, build_metric_line,
    build_output_line, build_rule_line, build_service_line, build_validator_line,
};
use crate::compression::Fidelity;
use crate::dotnet_meta::MetaBlock;

/// Extract general .NET markers from a single class capture.
///
/// This is the "catch-all" extractor for patterns that don't fit into
/// the specialized extractors (ASP.NET, EF Core, SignalR, AutoMapper, serialization).
#[allow(unused_variables)]
pub fn extract_general(class_source: &str, fidelity: Fidelity) -> Option<MetaBlock> {
    let mut lines = Vec::new();

    // Extract services
    lines.extend(extract_services(class_source));

    // Extract DI registrations
    lines.extend(extract_di_registrations(class_source));

    // Extract validation attributes
    lines.extend(extract_validation(class_source));

    // Extract identity/authentication
    lines.extend(extract_identity(class_source));

    // Extract caching
    lines.extend(extract_caching(class_source));

    // Extract logging
    lines.extend(extract_logging(class_source));

    // Extract background jobs
    lines.extend(extract_background_jobs(class_source));

    if lines.is_empty() {
        None
    } else {
        Some(MetaBlock { lines })
    }
}

/// Known .NET framework interfaces that should NOT be flagged as service interfaces.
/// These are built-in .NET types that follow the "I" prefix convention but are
/// not application-level services or repositories.
fn known_framework_interfaces() -> &'static [&'static str] {
    static INTERFACES: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
    INTERFACES.get_or_init(|| {
        serde_json::from_str(include_str!("framework-interface-reference.json"))
            .expect("valid .NET framework interface reference")
    })
}

/// Extract service classes (interfaces and implementations).
fn extract_services(class_source: &str) -> Vec<String> {
    let mut services = Vec::new();

    // Find all class/interface names
    let names = extract_all_class_names(class_source);

    for name in &names {
        // Service implementations (convention-based)
        if name.ends_with("Service") || name.ends_with("Repository") {
            services.push(build_service_line(name));
            continue;
        }

        // Interfaces starting with 'I' (convention) — but exclude known framework types
        if name.starts_with('I')
            && name.len() > 1
            && !known_framework_interfaces().contains(&name.as_str())
        {
            // Also require the name to appear in a DI registration context or
            // be referenced as a constructor parameter to avoid false positives
            // from generic usage of I-prefixed names in comments or strings.
            if appears_in_di_context(class_source, name)
                || appears_as_constructor_param(class_source, name)
            {
                services.push(build_service_line(name));
            }
        }
    }

    services
}

/// Check if an interface name appears in a DI registration context
/// (AddScoped, AddSingleton, AddTransient, AddDbContext).
fn appears_in_di_context(source: &str, name: &str) -> bool {
    super::detect::written_registration_prefixes()
        .iter()
        .any(|prefix| source.contains(&format!("{prefix}{name}")))
}

/// Check if an interface name appears as a constructor parameter.
fn appears_as_constructor_param(source: &str, name: &str) -> bool {
    // Look for patterns like "ClassName(ITypeName paramName)" or "ClassName( ITypeName paramName )"
    let patterns = [
        format!("({} ", name),
        format!("( {} ", name),
        format!(",{} ", name),
        format!(", {} ", name),
    ];
    for pattern in &patterns {
        if source.contains(pattern) {
            return true;
        }
    }
    false
}

/// Extract all class/interface names from source.
fn extract_all_class_names(source: &str) -> Vec<String> {
    let mut names = Vec::new();
    let patterns = [
        "public class ",
        "internal class ",
        "private class ",
        "protected class ",
        "class ",
        "public interface ",
        "internal interface ",
        "interface ",
    ];

    for pattern in &patterns {
        let mut search_start = 0;
        while let Some(pos) = source[search_start..].find(pattern) {
            let actual_pos = search_start + pos;
            let start = actual_pos + pattern.len();
            let rest = &source[start..];
            let end = rest
                .find(|c: char| c == ':' || c == '<' || c.is_whitespace() || c == '{')
                .unwrap_or(rest.len());
            let name = rest[..end].trim().to_string();
            if !name.is_empty() && !names.contains(&name) {
                names.push(name);
            }
            search_start = start + end;
        }
    }

    names
}

/// Extract DI registration patterns.
fn extract_di_registrations(class_source: &str) -> Vec<String> {
    let mut registrations = Vec::new();

    for &pattern in super::detect::written_registration_prefixes() {
        for (types, _) in super::written_operands::type_lists(class_source, pattern) {
            let (service, implementation) = types.split_once(',').unwrap_or((types, types));
            registrations.push(build_di_line(
                service.trim(),
                &format!("{pattern}{}>", implementation.trim()),
            ));
        }
    }

    registrations.dedup();
    // Keep the complete recognized written-fact set. Presentation economics
    // must not silently discard registrations before downstream rendering.
    registrations
}

/// Extract validation attributes and FluentValidation validators.
fn extract_validation(class_source: &str) -> Vec<String> {
    let mut validations = Vec::new();

    // Look for AbstractValidator<T> (FluentValidation)
    let prefix = super::detect::generic_markers().validator;
    if let Some((entity, _)) =
        super::written_operands::type_lists(class_source, prefix).next()
    {
        validations.push(build_validator_line(entity));
    }

    // Look for RuleFor chains
    if class_source.contains("RuleFor(") {
        let mut search_start = 0;
        while let Some(pos) = class_source[search_start..].find("RuleFor(") {
            let actual_pos = search_start + pos;
            let rest = &class_source[actual_pos + "RuleFor(".len()..];

            // Extract property name (x => x.PropertyName)
            if let Some(arrow_pos) = rest.find("=>") {
                let after_arrow = &rest[arrow_pos + 2..];
                if let Some(dot_pos) = after_arrow.find('.') {
                    let prop_rest = &after_arrow[dot_pos + 1..];
                    let prop_name = prop_rest
                        .split_whitespace()
                        .next()
                        .unwrap_or("")
                        .trim_end_matches(',')
                        .trim_end_matches(')')
                        .to_string();

                    if !prop_name.is_empty() {
                        // Extract validation rules
                        let rules = extract_validation_rules(rest);
                        validations.push(build_rule_line(&prop_name, &rules));
                    }
                }
            }

            search_start = actual_pos + 1;
        }
    }

    // Look for common validation attributes
    let attr_patterns = [
        ("[Required]", "Required"),
        ("[StringLength(", "StringLength"),
        ("[Range(", "Range"),
        ("[EmailAddress]", "EmailAddress"),
        ("[Phone]", "Phone"),
        ("[MinLength(", "MinLength"),
        ("[MaxLength(", "MaxLength"),
        ("[RegularExpression(", "RegularExpression"),
    ];

    for (attr, name) in &attr_patterns {
        if class_source.contains(attr) {
            validations.push(build_common_line(name));
        }
    }

    // Look for custom validators
    if class_source.contains("Custom(") {
        let mut search_start = 0;
        while let Some(pos) = class_source[search_start..].find("Custom(") {
            let actual_pos = search_start + pos;
            let rest = &class_source[actual_pos + "Custom(".len()..];

            if let Some(close_paren) = rest.find(')') {
                let custom_name = rest[..close_paren].trim().to_string();
                if !custom_name.is_empty() {
                    validations.push(build_custom_validator_line(&custom_name));
                }
            }

            search_start = actual_pos + 1;
        }
    }

    validations.dedup();
    validations.truncate(10);
    validations
}

/// Extract validation rules from a RuleFor chain.
fn extract_validation_rules(rule_chain: &str) -> Vec<String> {
    let mut rules = Vec::new();

    // Common validation methods
    let rule_patterns = [
        ".NotEmpty()",
        ".NotNull()",
        ".Length(",
        ".MinimumLength(",
        ".MaximumLength(",
        ".LessThan(",
        ".LessThanOrEqualTo(",
        ".GreaterThan(",
        ".GreaterThanOrEqualTo(",
        ".EmailAddress()",
        ".Phone()",
        ".Matches(",
        ".In(",
        ".IsInEnum()",
    ];

    for pattern in &rule_patterns {
        if rule_chain.contains(pattern) {
            let rule_name = pattern.trim_start_matches('.').trim_end_matches("()");
            if !rule_name.is_empty() {
                rules.push(rule_name.to_string());
            }
        }
    }

    rules.truncate(5);
    rules
}

/// Extract identity/authentication patterns.
fn extract_identity(class_source: &str) -> Vec<String> {
    let mut identity = Vec::new();

    // Look for UserManager<T>, SignInManager<T>
    for &prefix in &super::detect::generic_markers().identity {
        if let Some((user_type, _)) =
            super::written_operands::type_lists(class_source, prefix).next()
        {
            identity.push(build_identity_line(&format!("{prefix}{user_type}>")));
        }
    }

    // Look for JWT configuration
    let jwt = &super::detect::reference().jwt;
    if jwt.matches_written(class_source) {
        identity.push(build_jwt_line(jwt.marker));
    }

    identity
}

/// Extract caching patterns.
fn extract_caching(class_source: &str) -> Vec<String> {
    let mut caching = Vec::new();
    let profile = super::detect::reference();
    let in_memory = class_source.contains(profile.in_memory_cache);

    // Look for IMemoryCache, IDistributedCache
    if in_memory {
        caching.push(build_cache_line(profile.in_memory_cache));
    }

    if class_source.contains(profile.distributed_cache) {
        caching.push(build_cache_line(profile.distributed_cache));
    }

    // Look for [ResponseCache]
    if let Some(attribute) = profile.response_cache.strip_prefix('[')
        && class_source.contains(profile.response_cache)
    {
        caching.push(build_output_line(attribute));
    }

    // Look for IMemoryCache injection
    if in_memory && class_source.contains("constructor") {
        caching.push(build_cache_line("injected"));
    }

    caching
}

/// Extract logging patterns.
fn extract_logging(class_source: &str) -> Vec<String> {
    let mut logging = Vec::new();

    // Look for ILogger<T>
    let prefix = super::detect::generic_markers().logger;
    for (logger_type, _) in super::written_operands::type_lists(class_source, prefix) {
        logging.push(build_log_line(&format!("{prefix}{logger_type}>")));
    }

    // Look for ILoggerFactory
    let factory = super::detect::reference().logger_factory;
    if class_source.contains(factory) {
        logging.push(build_log_line(factory));
    }

    // Look for Application Insights / OpenTelemetry
    logging.extend(
        super::detect::reference()
            .telemetry
            .iter()
            .filter(|entry| entry.matches_written(class_source))
            .map(|entry| build_metric_line(entry.marker)),
    );

    logging.dedup();
    logging.truncate(5);
    logging
}

/// Extract background job patterns.
fn extract_background_jobs(class_source: &str) -> Vec<String> {
    super::detect::reference()
        .jobs
        .iter()
        .copied()
        .filter(|job| class_source.contains(*job))
        .map(build_job_line)
        .collect()
}

#[cfg(test)]
#[path = "../tests/dotnet_meta/general.rs"]
mod tests;
