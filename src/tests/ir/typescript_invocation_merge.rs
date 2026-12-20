use super::{Resolution, merge_references};

#[test]
fn invocation_merge_preserves_competing_reference_sites_and_precedence() {
    let unresolved = |name: &str| Resolution::Unresolved(name.to_owned());
    let ambiguous = Resolution::Ambiguous(Vec::new());
    let merged = Resolution::Merged(Vec::new());
    let mut ordinary = vec![
        (2, 4, unresolved("initial")),
        (2, 4, unresolved("competing")),
        (5, 6, ambiguous.clone()),
    ];

    merge_references(
        &mut ordinary,
        vec![
            (7, 8, unresolved("first")),
            (2, 4, merged.clone()),
            (1, 2, unresolved("earlier span")),
            (2, 4, unresolved("late")),
            (5, 6, merged.clone()),
            (7, 8, merged.clone()),
        ],
    );

    assert_eq!(
        ordinary,
        [
            (1, 2, unresolved("earlier span")),
            (2, 4, merged.clone()),
            (2, 4, unresolved("competing")),
            (5, 6, ambiguous),
            (7, 8, merged),
        ]
    );
}
