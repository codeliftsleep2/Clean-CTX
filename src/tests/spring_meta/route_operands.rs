use super::{EndpointRecipe, Method};
use crate::spring_meta::annotations::decode_verb_mappings;

#[test]
fn issue_192_spring_written_routes_consume_selected_endpoint_operands() {
    let recipe = EndpointRecipe::decode(
        r#"{"method":"GET","path_members":["route","value"],"allow_equal_path_aliases":false}"#,
    )
    .unwrap();
    let mappings = decode_verb_mappings(
        Method::Get,
        r#"route = {"/first", "/second"}"#,
        Some(&recipe),
    );
    assert_eq!(
        mappings.iter().map(|mapping| mapping.path.as_str()).collect::<Vec<_>>(),
        ["/first", "/second"]
    );
    assert!(decode_verb_mappings(Method::Get, r#"path = "/old""#, Some(&recipe)).is_empty());
    assert!(decode_verb_mappings(
        Method::Get,
        r#"route = dynamic, value = "/otherwise-valid""#,
        Some(&recipe),
    ).is_empty());
    assert!(decode_verb_mappings(
        Method::Get,
        r#""/positional", route = "/named""#,
        Some(&recipe),
    ).is_empty());
    assert_eq!(
        decode_verb_mappings(Method::Get, r#"{"/key=value"}"#, Some(&recipe))[0].path,
        "/key=value"
    );
    assert!(decode_verb_mappings(
        Method::Get,
        r#"route = "/same", value = "/same""#,
        Some(&recipe),
    ).is_empty());
    assert_eq!(
        decode_verb_mappings(Method::Get, r#"{route: "/object"}"#, Some(&recipe))[0].path,
        "/object"
    );
    let named_only = EndpointRecipe::decode(
        r#"{"method":"GET","path_members":["route"]}"#,
    )
    .unwrap();
    assert!(decode_verb_mappings(Method::Get, r#""/positional""#, Some(&named_only)).is_empty());
    assert!(decode_verb_mappings(Method::Get, r#"{"/positional"}"#, Some(&named_only)).is_empty());
    assert_eq!(
        decode_verb_mappings(Method::Get, r#"route = "/named""#, Some(&named_only))[0].path,
        "/named"
    );
}

#[cfg(all(feature = "spring_boot", any(feature = "typescript", feature = "csharp")))]
#[test]
fn issue_192_spring_written_catalog_does_not_require_angular() {
    use crate::spring_meta::annotations::{AnnotationKind, classify_annotation};

    let (verb, endpoint) = classify_annotation("GetMapping");
    assert_eq!(verb.role, AnnotationKind::Verb(Method::Get));
    assert_eq!(endpoint.unwrap().method, Method::Get);

    let (autowired, _) = classify_annotation("Autowired");
    assert!(autowired.field_owner_matches(AnnotationKind::Controller));
    assert!(autowired.field_owner_matches(AnnotationKind::RestController));
}
