// src/tests/dotnet_meta/automapper.rs
//
// Tests for AutoMapper extraction.

#[cfg(test)]
#[allow(clippy::module_inception)]
mod tests {
    use crate::compression::Fidelity;
    use crate::dotnet_meta::automapper::extract_automapper;

    #[test]
    fn test_extracts_profile() {
        let source = r#"
            public class UserProfile<T> : Profile {
                public UserProfile() {
                    CreateMap<User, UserDto>();
                    CreateMap<Order, OrderDto>();
                }
            }
        "#;
        let result = extract_automapper(source, Fidelity::Medium);
        assert!(result.is_some());
        let block = result.unwrap();
        assert!(block.lines.iter().any(|l| l.contains("Φmap:UserProfile")));
        assert!(
            block
                .lines
                .iter()
                .any(|l| l.contains("Φmapfrom:User → UserDto"))
        );
    }

    #[test]
    fn written_projections_preserve_adjacent_deduplication_and_limit() {
        let source = "public class UserProfile : Profile {
            public void Configure() {
                ProjectTo<User>(); ProjectTo<User>(); ProjectTo<Order>();
                ProjectTo<User>(); ProjectTo<Unrendered>();
            }
        }";
        let block = extract_automapper(source, Fidelity::High).unwrap();
        let projections: Vec<_> = block.lines.iter()
            .filter(|line| line.starts_with("Φproj:"))
            .map(String::as_str)
            .collect();
        assert_eq!(projections, ["Φproj:User", "Φproj:Order", "Φproj:User"]);
    }

    #[test]
    fn issue_192_automapper_ignore_uses_nearest_written_member_in_order() {
        let source = "class OrderProfile : Profile { void Configure() {
            unrelated.Ignore();
            ForMember(dest => dest.First, opt => opt.Ignore());
            ForMember(dest => dest.First, opt => opt.Ignore());
            ForMember(unknown, opt => opt.Ignore());
            ForMember(dest => dest.Second, opt => opt.Ignore());
            ForMember(dest => dest.Third, opt => opt.Ignore());
            ForMember(dest => dest.Fourth, opt => opt.Ignore());
            ForMember(dest => dest.Fifth, opt => opt.Ignore());
            ForMember(dest => dest.Unrendered, opt => opt.Ignore());
        } }";
        let block = extract_automapper(source, Fidelity::Medium).unwrap();
        let ignored: Vec<_> = block.lines.iter().filter_map(|line| line.strip_prefix("Φignore:")).collect();
        assert_eq!(ignored, ["First", "Second", "Third", "Fourth", "Fifth"]);
    }

    #[test]
    fn test_returns_none_for_non_profile() {
        let source = r#"
            public class Service {
                public void DoWork() { }
            }
        "#;
        let result = extract_automapper(source, Fidelity::Medium);
        assert!(result.is_none());
    }
}
