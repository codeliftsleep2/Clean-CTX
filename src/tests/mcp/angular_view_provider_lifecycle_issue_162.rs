use super::*;
use crate::layers::meta::semantic::SemanticRelation;

fn both_positions() -> String {
    SOURCE.replace("})\nexport class", ",viewProviders:[{provide:Left,useValue:1},{provide:Right,useValue:2},{provide:Left,useValue:3}]})\nexport class")
}

fn composed_positions() -> String {
    let entries = "{provide:Left,useValue:1},{provide:Right,useValue:2},{provide:Left,useValue:3}";
    both_positions()
        .replace(
            "@View",
            &format!("const GROUP=[{entries}]; const ALIAS=GROUP; @View"),
        )
        .replace(&format!("providers:[{entries}]"), "providers:GROUP")
        .replace(
            &format!("viewProviders:[{entries}]"),
            "viewProviders:[...[ALIAS]]",
        )
}

pub(super) fn view_proof(state: &crate::mcp::McpState, file: &str) -> Value {
    let snapshot = state
        .semantic_snapshot(&state.alias_for_path(file).unwrap())
        .unwrap();
    assert!(snapshot.authority.admits_relation_evidence(&snapshot.edges));
    let authority = snapshot.authority.typescript_authority.as_ref().unwrap();
    let owner = authority
        .declaration_facets
        .iter()
        .find(|facet| {
            facet.declaration.name == "ProviderHost" && facet.declaration.source == authority.source
        })
        .unwrap();
    use crate::angular_meta::decorators::ClassKind;
    let kind =
        crate::angular_meta::class_role_authority::declaration_role(authority, &owner.declaration)
            .unwrap();
    let owner_type = match kind {
        ClassKind::Component => "Component",
        ClassKind::Directive => "Directive",
        ClassKind::Module => "Module",
        _ => panic!("unexpected owner"),
    };
    let registrations: Vec<_> = snapshot
        .edges
        .iter()
        .filter(|edge| {
            matches!(
                edge.relation,
                SemanticRelation::RegistersProvider | SemanticRelation::RegistersViewProvider
            )
        })
        .map(|edge| {
            assert!(edge.subject.canonical.is_some() && edge.object.canonical.is_some());
            assert_eq!(edge.subject.entity_type, owner_type);
            json!([edge.relation, edge.subject.canonical, edge.object.canonical])
        })
        .collect();
    assert_eq!(
        registrations.len(),
        if kind == ClassKind::Component { 6 } else { 3 },
        "three occurrences per admitted position before index deduplication"
    );
    json!({"authority":snapshot.authority.typescript_authority,"registrations":registrations})
}

pub(super) fn position_answers(
    state: &crate::mcp::McpState,
    p: &Path,
    ordinary: &[&str],
    view: &[&str],
    tokens: &[&str],
) {
    position_answers_as(state, p, "Component", ordinary, view, tokens);
}

pub(super) fn position_answers_as(
    state: &crate::mcp::McpState,
    p: &Path,
    owner_type: &str,
    ordinary: &[&str],
    view: &[&str],
    tokens: &[&str],
) {
    for file in ["app.ts", "neighbor.ts"] {
        if p.join(file).exists() {
            let response = call(
                state,
                p,
                "workspace_query",
                json!({"type":"entities_in_file","file_path":p.join(file),"fidelity":"high"}),
            );
            assert!(response.get("error").is_none(), "{response}");
        }
    }
    let response = call(
        state,
        p,
        "workspace_query",
        json!({"type":"forward_edges","domain":"angular","entity_type":owner_type,"name":"ProviderHost"}),
    );
    assert!(response.get("error").is_none(), "{response}");
    for (relation, owners) in [
        ("RegistersProvider", ordinary),
        ("RegistersViewProvider", view),
    ] {
        let mut actual: Vec<_> = response["result"]["structuredContent"]["edges"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|edge| edge["relation"] == relation)
            .map(|edge| {
                assert_eq!(edge["object"]["name"], "AuditApi");
                (
                    crate::dictionary::path::canonical_identity_key(
                        edge["subject"]["file"].as_str().unwrap(),
                    ),
                    crate::dictionary::path::canonical_identity_key(
                        edge["object"]["file"].as_str().unwrap(),
                    ),
                )
            })
            .collect();
        let mut expected: Vec<_> = owners
            .iter()
            .flat_map(|owner| {
                tokens.iter().map(move |token| {
                    (
                        crate::dictionary::path::canonical_identity_key(
                            &p.join(owner).to_string_lossy(),
                        ),
                        crate::dictionary::path::canonical_identity_key(
                            &p.join(token).to_string_lossy(),
                        ),
                    )
                })
            })
            .collect();
        actual.sort();
        expected.sort();
        assert_eq!(actual, expected, "exact independent {relation} facts");
    }
}

#[test]
fn issue_162_provider_positions_keep_exact_strategy_occurrences() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, config, _) = setup_with_files(
        SOURCE,
        &[(
            "group.ts",
            "import {AuditApi as Left} from './left'; import {makeAudit as Build} from './factory-left'; export const GROUP=[{provide:Left,useFactory:Build}];",
        )],
    );
    let p = root.path();
    let app = p.join("app.ts");
    std::fs::write(
        &app,
        r#"
import {View} from './api';
import {AuditApi as Left} from './left';
import {AuditApi as Right} from './right';
import {GROUP} from './group';
@View({providers:[{provide:Left,useClass:Left},{provide:Left,useExisting:Right}],
  viewProviders:[...GROUP,{provide:Left,useValue:1}]})
export class ProviderHost {}
"#,
    )
    .unwrap();
    let state = crate::mcp::McpState::new(config);
    let refresh = || {
        call(
            &state,
            p,
            "workspace_query",
            json!({"type":"entities_in_file","file_path":app,"fidelity":"high"}),
        )
    };
    refresh();
    let forward = || {
        call(&state, p, "workspace_query", json!({
        "type":"forward_edges","domain":"angular","entity_type":"Component","name":"ProviderHost",
    }))["result"]["structuredContent"].clone()
    };
    let result = forward();
    let positions = |result: &Value| {
        result["edges"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|edge| {
                matches!(
                    edge["relation"].as_str(),
                    Some("RegistersProvider" | "RegistersViewProvider")
                ) && edge["subject"]["file"]
                    .as_str()
                    .is_some_and(|file| file.ends_with("app.ts"))
            })
            .cloned()
            .collect::<Vec<_>>()
    };
    let edges = positions(&result);
    assert_eq!(edges.len(), 2, "{result}");
    for (relation, position, expected) in [
        (
            "RegistersProvider",
            "providers",
            vec!["useClass", "useExisting"],
        ),
        ("RegistersViewProvider", "viewProviders", vec!["useFactory"]),
    ] {
        let edge = edges
            .iter()
            .find(|edge| edge["relation"] == relation)
            .unwrap();
        let evidence = &edge["evidence"]["provider_strategies"];
        assert_eq!(evidence["position"], position, "{result}");
        assert_eq!(evidence["exhaustive"], false);
        let strategies = evidence["entries"].as_array().unwrap();
        assert_eq!(
            strategies
                .iter()
                .map(|entry| entry["strategy"].as_str().unwrap())
                .collect::<Vec<_>>(),
            expected
        );
        assert!(
            strategies
                .iter()
                .all(|entry| entry["target_identity"].is_object())
        );
        if position == "viewProviders" {
            assert_eq!(strategies[0]["target"]["name"], "makeAudit");
            assert!(
                strategies[0]["entry"]["file"]
                    .as_str()
                    .unwrap()
                    .ends_with("group.ts")
            );
        }
    }
    let reverse = call(&state, p, "workspace_query", json!({
        "type":"reverse_edges","domain":"angular","entity_type":"ProviderToken","name":"AuditApi",
    }))["result"]["structuredContent"].clone();
    let reverse = positions(&reverse);
    assert!(
        reverse
            .iter()
            .any(|edge| edge["evidence"]["provider_strategies"]["position"] == "viewProviders")
    );

    std::fs::write(p.join("group.ts"), "export const GROUP=[];").unwrap();
    refresh();
    let changed = positions(&forward());
    assert!(
        changed
            .iter()
            .any(|edge| edge["relation"] == "RegistersProvider"
                && edge["evidence"]["provider_strategies"].is_object())
    );
    let view = changed
        .iter()
        .find(|edge| edge["relation"] == "RegistersViewProvider")
        .unwrap();
    assert!(view["evidence"].get("provider_strategies").is_none());
}

#[test]
fn issue_162_view_provider_lifecycle_sqlite_restore_and_independent_position_retirement() {
    restart_positions(both_positions(), false);
}

#[test]
fn issue_162_provider_composition_lifecycle_sqlite_restore_and_position_retirement() {
    restart_positions(composed_positions(), true);
}

fn restart_positions(source: String, composed: bool) {
    let _serial = crate::protocol::handler_response_serial();
    let (root, config, _) = setup(&source);
    let p = root.path();
    let database = rusqlite::Connection::open(&config.persistence.db_path).unwrap();
    let mut expected = Vec::new();
    for file in ["app.ts", "neighbor.ts"] {
        let encoded: String = database
            .query_row(
                "SELECT edges_json FROM semantic_edge_snapshots WHERE file_path = ?1",
                [p.join(file).to_string_lossy().into_owned()],
                |row| row.get(0),
            )
            .unwrap();
        let durable: Value = serde_json::from_str(&encoded).unwrap();
        let registrations: Vec<_> = durable["edges"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|edge| {
                matches!(
                    edge["relation"].as_str(),
                    Some("RegistersProvider" | "RegistersViewProvider")
                )
            })
            .map(|edge| {
                json!([
                    edge["relation"],
                    edge["subject"]["canonical"],
                    edge["object"]["canonical"]
                ])
            })
            .collect();
        assert_eq!(
            registrations.len(),
            6,
            "nonempty complete durable positions"
        );
        expected.push(
            json!({"authority":durable["typescript_authority"],"registrations":registrations}),
        );
    }
    drop(database);
    let state = crate::mcp::McpState::new(config);
    for (file, expected) in ["app.ts", "neighbor.ts"].into_iter().zip(expected) {
        let file = p.join(file).to_string_lossy().into_owned();
        let response = call(&state, p, "restore_context", json!({"filePath":file}));
        assert!(response.get("error").is_none(), "{response}");
        assert_eq!(
            view_proof(&state, &file),
            expected,
            "complete authority/endpoints before query reacquisition"
        );
        let owner = state.semantic_owner_path(&file);
        assert_eq!(
            serde_json::to_value(
                state
                    .workspace_index_read()
                    .retained_typescript_authority(&owner)
                    .unwrap()
            )
            .unwrap(),
            expected["authority"]
        );
    }
    let files: &[&str] = &["app.ts", "neighbor.ts"];
    let tokens = &["left.ts", "right.ts"];
    position_answers(&state, p, files, files, tokens);
    for (field, ordinary, view) in [
        ("providers", &["neighbor.ts"][..], files),
        ("viewProviders", files, &["neighbor.ts"][..]),
    ] {
        let array = if composed {
            if field == "providers" {
                "providers:GROUP".to_owned()
            } else {
                "viewProviders:[...[ALIAS]]".to_owned()
            }
        } else {
            format!(
                "{field}:[{{provide:Left,useValue:1}},{{provide:Right,useValue:2}},{{provide:Left,useValue:3}}]"
            )
        };
        std::fs::write(
            p.join("app.ts"),
            source.replace(&array, &format!("{field}:[]")),
        )
        .unwrap();
        position_answers(&state, p, ordinary, view, tokens);
        std::fs::write(p.join("app.ts"), &source).unwrap();
        position_answers(&state, p, files, files, tokens);
    }
    std::fs::write(p.join("app.ts"), "export class ProviderHost {}").unwrap();
    position_answers(&state, p, &["neighbor.ts"], &["neighbor.ts"], tokens);
    std::fs::remove_file(p.join("neighbor.ts")).unwrap();
    let response = call(&state, p, "refresh_workspace", json!({}));
    assert!(response.get("error").is_none(), "{response}");
    position_answers(&state, p, &[], &[], &[]);
}

#[test]
fn issue_162_view_provider_lifecycle_stale_token_api_package_refusal_and_repair() {
    stale_positions(both_positions());
}

#[test]
fn issue_162_provider_composition_lifecycle_stale_token_api_package_refusal_and_repair() {
    stale_positions(composed_positions());
}

fn stale_positions(source: String) {
    let _serial = crate::protocol::handler_response_serial();
    for mutation in ["token", "api", "version"] {
        let (root, config, _) = setup(&source);
        let p = root.path();
        let (file, replacement) = match mutation {
            "token" => (
                p.join("right.ts"),
                "export interface AuditApi {}".to_owned(),
            ),
            "api" => (
                p.join("api.ts"),
                "export function View(metadata:unknown){return metadata;}".to_owned(),
            ),
            _ => (
                p.join("node_modules/@angular/core/package.json"),
                std::fs::read_to_string(p.join("node_modules/@angular/core/package.json"))
                    .unwrap()
                    .replace("20.0.0", "20.0.1"),
            ),
        };
        let original = std::fs::read(&file).unwrap();
        std::fs::write(&file, replacement).unwrap();
        let state = crate::mcp::McpState::new(config);
        for name in ["app.ts", "neighbor.ts"] {
            let file = p.join(name).to_string_lossy().into_owned();
            let response = call(&state, p, "restore_context", json!({"filePath":file}));
            assert!(
                response.get("error").is_some(),
                "stale {mutation} positions adopted: {response}"
            );
            assert!(state.alias_for_path(&file).is_none());
        }
        let tokens: &[&str] = match mutation {
            "token" => &["left.ts"],
            "api" => &[],
            _ => &["left.ts", "right.ts"],
        };
        position_answers(
            &state,
            p,
            &["app.ts", "neighbor.ts"],
            &["app.ts", "neighbor.ts"],
            tokens,
        );
        std::fs::write(file, original).unwrap();
        position_answers(
            &state,
            p,
            &["app.ts", "neighbor.ts"],
            &["app.ts", "neighbor.ts"],
            &["left.ts", "right.ts"],
        );
        for name in ["app.ts", "neighbor.ts"] {
            assert_eq!(std::fs::read_to_string(p.join(name)).unwrap(), source);
        }
    }
}

#[test]
fn issue_162_provider_composition_initializer_and_alias_mutation_preserves_owner_declaration() {
    let _serial = crate::protocol::handler_response_serial();
    for mutation in ["initializer", "mutable", "alias"] {
        let source = composed_positions();
        let (root, config, _) = setup(&source);
        let p = root.path();
        let changed = match mutation {
            "initializer" => source.replace("{provide:Right,useValue:2},", ""),
            "mutable" => source.replace("const GROUP=", "let GROUP="),
            _ => source.replace("const ALIAS=GROUP", "const ALIAS=missing"),
        };
        assert_ne!(source, changed, "fixture must mutate its intended route");
        assert_eq!(
            source.split_once("@View").unwrap().1,
            changed.split_once("@View").unwrap().1,
            "Component declaration and metadata remain byte-identical"
        );
        std::fs::write(p.join("app.ts"), &changed).unwrap();
        let state = crate::mcp::McpState::new(config);
        let file = p.join("app.ts").to_string_lossy().into_owned();
        let response = call(&state, p, "restore_context", json!({"filePath":file}));
        assert!(
            response.get("error").is_some(),
            "changed initializer adopted stale snapshot: {response}"
        );
        assert!(state.alias_for_path(&file).is_none());
        for repaired in [false, true] {
            if repaired {
                std::fs::write(p.join("app.ts"), &source).unwrap();
            }
            for name in ["app.ts", "neighbor.ts"] {
                let response = call(
                    &state,
                    p,
                    "workspace_query",
                    json!({"type":"entities_in_file","file_path":p.join(name),"fidelity":"high"}),
                );
                assert!(response.get("error").is_none(), "{response}");
            }
            let response = call(
                &state,
                p,
                "workspace_query",
                json!({"type":"forward_edges","domain":"angular","entity_type":"Component","name":"ProviderHost"}),
            );
            assert!(response.get("error").is_none(), "{response}");
            for relation in ["RegistersProvider", "RegistersViewProvider"] {
                let mut actual: Vec<_> = response["result"]["structuredContent"]["edges"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|edge| edge["relation"] == relation)
                    .map(|edge| {
                        (
                            crate::dictionary::path::canonical_identity_key(
                                edge["subject"]["file"].as_str().unwrap(),
                            ),
                            crate::dictionary::path::canonical_identity_key(
                                edge["object"]["file"].as_str().unwrap(),
                            ),
                        )
                    })
                    .collect();
                let app_tokens: &[&str] = if repaired {
                    &["left.ts", "right.ts"]
                } else if mutation == "initializer" {
                    &["left.ts"]
                } else if mutation == "alias" && relation == "RegistersProvider" {
                    &["left.ts", "right.ts"]
                } else {
                    &[]
                };
                let mut expected: Vec<_> = [
                    ("app.ts", app_tokens),
                    ("neighbor.ts", &["left.ts", "right.ts"][..]),
                ]
                .into_iter()
                .flat_map(|(owner, tokens)| {
                    tokens.iter().map(move |token| {
                        (
                            crate::dictionary::path::canonical_identity_key(
                                &p.join(owner).to_string_lossy(),
                            ),
                            crate::dictionary::path::canonical_identity_key(
                                &p.join(token).to_string_lossy(),
                            ),
                        )
                    })
                })
                .collect();
                actual.sort();
                expected.sort();
                assert_eq!(actual, expected, "{mutation}/{relation}/repair={repaired}");
            }
            assert_eq!(
                std::fs::read_to_string(p.join("neighbor.ts")).unwrap(),
                source,
                "independent same-named Component source remains unchanged"
            );
        }
    }
}
