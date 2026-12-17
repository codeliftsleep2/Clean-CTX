use super::*;
use crate::semantic_intelligence::catalog::builtin_roles;
use crate::semantic_intelligence::typescript::Operation;
use crate::workspace::scope::WorkspaceScope;
use std::{num::NonZeroUsize, sync::Arc};

#[test]
fn issue_192_angular_mixed_owners_share_package_observation() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path();
    crate::tests::angular_authority_fixture::install(root);
    let enrolled = root.join("enrolled");
    std::fs::create_dir(&enrolled).unwrap();
    let owner = enrolled.join("panel.ts");
    let source = r#"
import { Component } from '@angular/core';
import { Peer } from '../peer';
@Component({ standalone: true, imports: [Peer] })
export class Panel {}
"#;
    std::fs::write(&owner, source).unwrap();
    std::fs::write(
        root.join("peer.ts"),
        "import { Component } from '@angular/core'; @Component({standalone: true}) export class Peer {}",
    )
    .unwrap();
    let authority = TypeScriptAuthority::capture_with_demands(
        &owner,
        source,
        &[root.to_owned()],
        None,
        crate::angular_meta::module_metadata::DECLARATION_FIELDS,
        &[],
    );
    let operation = Operation::open(
        &authority,
        source,
        crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION,
        None,
    )
    .unwrap();
    let package = builtin_roles(
        "angular",
        "@angular/core",
        "angular:class-role",
        &[("Component", "Component")],
    );
    let plan =
        super::super::Plan::compile([package], NonZeroUsize::MIN, NonZeroUsize::MIN, |claim| {
            Some(claim.to_owned())
        })
        .unwrap();
    let installed = InstalledRolePlan {
        plan: Some(Arc::new(plan)),
        scope: WorkspaceScope::new(enrolled.to_str(), &[]).unwrap(),
        dependencies: Vec::new(),
    };
    let facet = |name: &str| {
        authority
            .declaration_facets
            .iter()
            .find(|facet| facet.declaration.name == name)
            .unwrap_or_else(|| panic!("native capture must retain the {name} declaration facet"))
    };
    let panel = facet("Panel");
    let peer = facet("Peer");
    assert!(installed.admits(&panel.declaration));
    assert!(!installed.admits(&peer.declaration));
    let mut roles = RoleEvidence::new(&authority);
    roles.install(installed);
    roles.bind_operation(&operation);
    let (_, peer_kind) = roles.select(peer).unwrap().unwrap();
    assert_eq!(peer_kind, ClassKind::Component);
    assert_eq!(
        roles
            .installed_packages
            .as_ref()
            .unwrap()
            .observation_count(),
        1
    );
    let (_, panel_kind) = roles.select(panel).unwrap().unwrap();
    assert_eq!(panel_kind, ClassKind::Component);
    assert_eq!(
        roles
            .installed_packages
            .as_ref()
            .unwrap()
            .observation_count(),
        1
    );
}
