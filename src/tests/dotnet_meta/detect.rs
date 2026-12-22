// src/tests/dotnet_meta/detect.rs
//
// Tests for .NET file detection heuristic.

#[cfg(test)]
#[allow(clippy::module_inception)]
mod tests {
    use crate::dotnet_meta::detect::{is_dotnet_file, is_dotnet_file_with_regions};
    use crate::meta_util::LexicalRegions;

    #[test]
    fn compilation_scoped_detection_matches_standalone_detection_contract() {
        let profile = super::super::attribute_detection();
        assert_eq!(profile.written_patterns.len(), 2 * profile.names.len());
        let sources = [
            "public class Controller { [HttpGet] public IActionResult Get() => Ok(); }",
            "public class AppDbContext : DbContext {}",
            "public class ProfileConfig : Profile {}",
            "public class CacheService { IMemoryCache cache; }",
            "public class Utility { string Format(string value) => value.Trim(); }",
        ];

        for source in sources {
            let regions = LexicalRegions::new(source);
            assert_eq!(
                is_dotnet_file_with_regions(source, &regions),
                is_dotnet_file(source),
                "compilation detector differs for {source:?}"
            );
            assert!(std::ptr::eq(profile, super::super::attribute_detection()));
        }
    }

    #[test]
    fn red_t1_detects_pure_mstest_file() {
        let source = "[TestClass]\npublic class FooTests { [TestMethod] public void Works() {} }";
        assert!(is_dotnet_file(source));
    }

    #[test]
    fn test_detects_aspnet_controller() {
        let source = r#"
            [ApiController]
            [Route("api/[controller]")]
            public class UserController : ControllerBase {
                [HttpGet]
                public IActionResult Get() { return Ok(); }
            }
        "#;
        assert!(is_dotnet_file(source));
    }

    #[test]
    fn aspnet_detection_preserves_verb_signal_scope() {
        let get = r#"class Handler { [HttpGet("orders")] public void Read() {} }"#;
        let head = r#"class Handler { [HttpHead("orders")] public void Read() {} }"#;
        for (source, expected) in [(get, true), (head, false)] {
            assert_eq!(is_dotnet_file(source), expected);
            let regions = LexicalRegions::new(source);
            assert_eq!(is_dotnet_file_with_regions(source, &regions), expected);
        }
    }

    #[test]
    fn test_detects_efcore_dbcontext() {
        let source = r#"
            public class AppDbContext : DbContext {
                public DbSet<User> Users { get; set; }
            }
        "#;
        assert!(is_dotnet_file(source));
    }

    #[test]
    fn test_detects_signalr_hub() {
        let source = r#"
            public class ChatHub : Hub<IChatClient> {
                public async Task SendMessage(string message) {
                    await Clients.All.ReceiveMessage(message);
                }
            }
        "#;
        assert!(is_dotnet_file(source));
    }

    #[test]
    fn test_detects_automapper_profile() {
        let source = r#"
            public class UserProfile : Profile {
                public UserProfile() {
                    CreateMap<User, UserDto>();
                }
            }
        "#;
        assert!(is_dotnet_file(source));
    }

    #[test]
    fn test_detects_fluent_validation() {
        let source = r#"
            public class UserValidator : AbstractValidator<User> {
                public UserValidator() {
                    RuleFor(x => x.Email).NotEmpty().EmailAddress();
                }
            }
        "#;
        assert!(is_dotnet_file(source));
    }

    #[test]
    fn test_detects_identity() {
        let source = r#"
            public class AuthService {
                private readonly UserManager<ApplicationUser> _userManager;
            }
        "#;
        assert!(is_dotnet_file(source));
    }

    #[test]
    fn test_detects_caching() {
        let source = r#"
            public class CacheService {
                private readonly IMemoryCache _cache;
            }
        "#;
        assert!(is_dotnet_file(source));
    }

    #[test]
    fn test_detects_logging() {
        let source = r#"
            public class MyService {
                private readonly ILogger<MyService> _logger;
            }
        "#;
        assert!(is_dotnet_file(source));
    }

    #[test]
    fn test_detects_background_jobs() {
        let source = r#"
            public class JobService {
                public void ScheduleJob() {
                    BackgroundJob.Enqueue(() => DoWork());
                }
            }
        "#;
        assert!(is_dotnet_file(source));
    }

    #[test]
    fn test_rejects_plain_csharp() {
        let source = r#"
            public class Utility {
                public string HelperMethod(string input) {
                    return input.ToUpper();
                }
            }
        "#;
        assert!(!is_dotnet_file(source));
    }

    #[test]
    fn test_rejects_simple_poco() {
        let source = r#"
            public class Person {
                public string Name { get; set; }
                public int Age { get; set; }
            }
        "#;
        assert!(!is_dotnet_file(source));
    }
}

#[test]
fn issue_192_written_type_prefixes_preserve_occurrence_order() {
    let prefixes = ["CreateMap<", "AliasMap<", "Map<"].map(str::to_owned);
    let source = "AliasMap<First, Second>(); Other<Skip>(); CreateMap<Third, Fourth>();";
    let types: Vec<_> = crate::dotnet_meta::written_operands::type_lists_for_prefixes(source, &prefixes)
        .map(|(types, _)| types)
        .collect();
    assert_eq!(types, ["First, Second", "Third, Fourth"]);
}
