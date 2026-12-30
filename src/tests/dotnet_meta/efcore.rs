// src/tests/dotnet_meta/efcore.rs
//
// Tests for EF Core extraction.

#[cfg(test)]
#[allow(clippy::module_inception)]
mod tests {
    use crate::compression::Fidelity;
    use crate::dotnet_meta::efcore::extract_efcore;

    #[test]
    fn test_extracts_dbcontext() {
        let source = r#"
            public class AppDbContext : DbContext {
                public DbSet<User> Users { get; set; }
                public DbSet<Order> Orders { get; set; }
                public DbSet<User> ArchivedUsers { get; set; }
                [Key] public int Id;
                protected void OnModelCreating(ModelBuilder modelBuilder) {
                    modelBuilder.Entity< Order >();
                    modelBuilder.Entity<User>();
                }
            }
        "#;
        let file = "AppDbContext.cs";
        let edges = crate::dotnet_meta::efcore::authorized_entity_edges("AppDbContext", file, source);
        let targets: Vec<_> = edges
            .iter()
            .map(|edge| {
                assert_eq!(
                    edge.relation,
                    crate::layers::meta::semantic::SemanticRelation::HasEntity
                );
                assert_eq!(edge.subject.name, "AppDbContext");
                assert_eq!(edge.subject.file.as_deref(), Some(file));
                assert_eq!(edge.object.file.as_deref(), Some(file));
                edge.object.name.as_str()
            })
            .collect();
        assert_eq!(targets, vec!["User", "Order"]);
        let misleading = format!("// public class OtherContext {{}}\n{source}");
        let retained =
            crate::dotnet_meta::efcore::authorized_entity_edges("AppDbContext", file, &misleading);
        assert_eq!(
            serde_json::to_value(&retained).unwrap(),
            serde_json::to_value(&edges).unwrap(),
            "written class spelling cannot replace the native owner"
        );
        let result = extract_efcore(source, Fidelity::Medium);
        assert!(result.is_some());
        let block = result.unwrap();
        assert!(block.lines.iter().any(|l| l.contains("Φef:AppDbContext")));
        assert!(block.lines.iter().any(|l| l.contains("Φdbset:Users")));
        assert!(block.lines.iter().any(|l| l.contains("Φdbset:Orders")));
        assert!(block.lines.iter().any(|l| l == "Φdbset:ArchivedUsers"));
        assert!(!block.lines.iter().any(|l| l.starts_with("Φcfg:")));
        let high = extract_efcore(source, Fidelity::High).unwrap();
        assert_eq!(
            high.lines
                .iter()
                .filter(|line| line.starts_with("Φentity:"))
                .map(String::as_str)
                .collect::<Vec<_>>(),
            ["Φentity:User { Id }", "Φentity:Order { Id }", "Φentity:User { Id }"]
        );
        assert_eq!(high.lines.iter().filter(|line| line.starts_with("Φcfg:")).map(String::as_str).collect::<Vec<_>>(), ["Φcfg:Order", "Φcfg:User"]);
    }

    #[test]
    fn test_returns_none_for_non_dbcontext() {
        let source = r#"
            public class User {
                public string Name { get; set; }
            }
        "#;
        let result = extract_efcore(source, Fidelity::Medium);
        assert!(result.is_none());
    }
}
