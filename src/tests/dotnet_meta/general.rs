// src/tests/dotnet_meta/general.rs
//
// Tests for general .NET patterns (services, DI, validation, identity, caching, logging).

#[cfg(test)]
#[allow(clippy::module_inception)]
mod tests {
    use crate::compression::Fidelity;
    use crate::dotnet_meta::general::extract_general;

    #[test]
    fn test_extracts_services() {
        let source = r#"
            public interface IUserService {
                Task<User> GetUserAsync(int id);
            }
            
            public class UserService : IUserService {
                public async Task<User> GetUserAsync(int id) {
                    return null;
                }
            }
        "#;
        let result = extract_general(source, Fidelity::Medium);
        assert!(result.is_some());
        let block = result.unwrap();
        assert!(block.lines.iter().any(|l| l.contains("Φsvc:IUserService")));
        assert!(block.lines.iter().any(|l| l.contains("Φsvc:UserService")));
    }

    #[test]
    fn test_extracts_di_registrations() {
        let source = r#"
            public class Startup {
                public void ConfigureServices(IServiceCollection services) {
                    services.AddScoped< IUserService , UserService >();
                    services.AddSingleton<ICacheService, MemoryCacheService>();
                }
            }
        "#;
        let result = extract_general(source, Fidelity::Medium);
        assert!(result.is_some());
        let block = result.unwrap();
        assert!(block.lines.iter().any(|l| l.contains("Φdi:IUserService")));
        assert!(block.lines.iter().any(|l| l.contains("Φdi:ICacheService")));
    }

    #[test]
    fn issue_192_services_and_di_markers_share_written_registration_selection() {
        let source = "interface ICache {} interface IDisposable {} class Startup {
            void Configure() {
                services.AddScoped<ICache, Cache>();
                services.AddSingleton<IDisposable, Resource>();
            }
        }";
        crate::work_observations_af_perf_002::reset();
        let block = extract_general(source, Fidelity::Medium).unwrap();
        assert!(block.lines.iter().any(|line| line == "Φsvc:ICache"));
        assert!(!block.lines.iter().any(|line| line == "Φsvc:IDisposable"));
        assert!(block.lines.iter().any(|line| line.starts_with("Φdi:IDisposable")));
        assert_eq!(crate::work_observations_af_perf_002::snapshot().clr_written_registration_scans, 1);
    }

    #[test]
    fn issue_192_service_names_preserve_compatibility_order_and_coalesce() {
        let source = "class PlainService {} internal class InternalService {}
            public class PublicService {} public class InternalService {}
            interface IPlainService {} public interface IPublicService {}
            class Startup { void Configure() {
                services.AddScoped<IPlainService, PlainService>();
                services.AddScoped<IPublicService, PublicService>();
            } }";
        let markers = extract_general(source, Fidelity::Medium).unwrap();
        let services: Vec<_> = markers.lines.iter().filter_map(|line| line.strip_prefix("Φsvc:")).collect();
        assert_eq!(services, ["PublicService", "InternalService", "PlainService", "IPublicService", "IPlainService"]);
    }

    #[test]
    fn test_extracts_validation() {
        let source = r#"
            public class UserValidator : AbstractValidator<User> {
                public UserValidator() {
                    RuleFor(x => x.Email).NotEmpty().EmailAddress();
                    RuleFor(x => x.Age).GreaterThan(18);
                }
            }
        "#;
        let result = extract_general(source, Fidelity::Medium);
        assert!(result.is_some());
        let block = result.unwrap();
        assert!(block.lines.iter().any(|l| l.contains("Φvalid:User")));
        assert!(block.lines.iter().any(|l| l.contains("Φrule:Email")));
    }

    #[test]
    fn test_extracts_logging() {
        let source = r#"
            public class MyService {
                private readonly ILogger< MyService > _logger;
            }
        "#;
        let result = extract_general(source, Fidelity::Medium);
        assert!(result.is_some());
        let block = result.unwrap();
        assert!(
            block
                .lines
                .iter()
                .any(|l| l.contains("Φlog:ILogger<MyService>"))
        );
    }

    #[test]
    fn test_extracts_caching() {
        let source = r#"
            public class CacheService {
                private readonly IMemoryCache _cache;
            }
        "#;
        let result = extract_general(source, Fidelity::Medium);
        assert!(result.is_some());
        let block = result.unwrap();
        assert!(
            block
                .lines
                .iter()
                .any(|l| l.contains("Φcache:IMemoryCache"))
        );
    }
}
