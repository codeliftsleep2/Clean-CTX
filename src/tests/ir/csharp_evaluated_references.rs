use super::*;
use serde_json::json;

#[test]
fn issue_192_evaluated_references_distinguish_packs_and_packages() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("Controller.cs");
    std::fs::write(&source, "class Controller {}").unwrap();
    let owner = crate::dictionary::path::canonical_identity_key(source.to_str().unwrap());
    let project = temp.path().join("Application.csproj");
    std::fs::write(&project, "<Project />").unwrap();
    let framework = json!({
        "FullPath": temp.path().join("Mvc.Core.dll"),
        "FrameworkReferenceName": "Microsoft.AspNetCore.App",
        "FrameworkReferenceVersion": "8.0.12",
        "NuGetPackageId": "Microsoft.AspNetCore.App.Ref",
        "NuGetPackageVersion": "8.0.12"
    });
    let package = json!({
        "FullPath": temp.path().join("Mvc.Legacy.dll"),
        "NuGetPackageId": "Example.Mvc",
        "NuGetPackageVersion": "2.1.3"
    });
    let decode = |references| {
        EvaluatedReferences::decode(
            &serde_json::to_vec(&json!({
                "Properties": {"TargetFramework":"net8.0", "RuntimeFrameworkVersion":"8.0.99", "MSBuildProjectFullPath":project},
                "Items": {"Compile":[{"FullPath":source}], "ReferencePath":references}
            }))
            .unwrap(),
        )
        .unwrap()
    };
    let evaluated = decode(vec![framework.clone(), package]);
    let project = PathBuf::from(crate::dictionary::path::canonical_identity_key(
        project.to_str().unwrap(),
    ));
    let observed = evaluated.project_sources(&project, &owner).unwrap();
    assert_eq!(observed.project.file_name().unwrap(), "Application.csproj");
    assert_eq!(observed.target.framework, "net8.0");
    assert_eq!(observed.sources.len(), 1);
    assert!(evaluated.project_sources(&project, "unlisted.cs").is_none());
    assert!(
        evaluated
            .project_sources(&project.with_file_name("Foreign.csproj"), &owner)
            .is_none()
    );
    let (target, mvc) = evaluated.reference(&owner, "mvc.core").unwrap();
    assert_eq!(target, "net8.0");
    assert!(
        matches!(&mvc.owner, ReferenceOwner::FrameworkPack { framework, pack_version, .. }
        if framework == "Microsoft.AspNetCore.App" && pack_version == "8.0.12")
    );
    assert!(
        matches!(&evaluated.reference(&owner, "Mvc.Legacy").unwrap().1.owner,
        ReferenceOwner::Package { resolved_version, .. } if resolved_version == "2.1.3")
    );
    assert!(evaluated.reference("unlisted.cs", "Mvc.Core").is_none());
    assert!(
        decode(vec![framework.clone(), framework])
            .reference(&owner, "Mvc.Core")
            .is_none()
    );
}
