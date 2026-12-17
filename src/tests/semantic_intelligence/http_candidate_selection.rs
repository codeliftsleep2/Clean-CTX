use super::*;

#[test]
fn issue_192_http_candidate_selection_is_independent_of_native_witness_type() {
    let facts = [
        (RouteShape::from_written("/orders/{id}"), "java-method"),
        (RouteShape::from_written("/archive/{id}"), "other-method"),
    ];
    assert_eq!(
        select_candidate(Ok(Some(&facts)), Ok(None), &["orders", "42"], PartialEq::eq),
        Ok(&facts[0])
    );
    let competing = [
        (RouteShape::from_written("/orders/{id}"), "java-method"),
        (RouteShape::from_written("/orders/42"), "other-method"),
    ];
    assert_eq!(
        select_candidate(
            Ok(Some(&competing)),
            Ok(None),
            &["orders", "42"],
            PartialEq::eq
        ),
        Err(Outcome::Ambiguous)
    );
    let alternatives = [
        (RouteShape::from_written("/orders/{id}"), "java-method"),
        (RouteShape::from_written("/orders/42"), "java-method"),
    ];
    assert_eq!(
        select_candidate(
            Ok(Some(&alternatives)),
            Ok(None),
            &["orders", "42"],
            PartialEq::eq
        ),
        Ok(&alternatives[0])
    );
    let unqualified = [(RouteShape::Unqualified, "unresolved-method")];
    assert_eq!(
        select_candidate(
            Ok(Some(&facts)),
            Ok(Some(&unqualified)),
            &["orders", "42"],
            PartialEq::eq
        ),
        Err(Outcome::UnqualifiedRoute)
    );
    assert_eq!(
        select_candidate::<&str>(Ok(None), Ok(None), &["orders", "42"], PartialEq::eq),
        Err(Outcome::Incomplete)
    );
    #[cfg(feature = "java")]
    {
        let revision = |bucket: &[(RouteShape<'_>, &str)]| {
            shaped_partition_revision(bucket, |method| (*method).to_owned())
        };
        let reordered = [facts[1].clone(), facts[0].clone()];
        assert_eq!(revision(&facts), revision(&reordered));
        assert_ne!(revision(&facts), revision(&competing));
        assert_ne!(revision(&facts), revision(&[]));
        assert_ne!(revision(&[]), revision(&unqualified));
        let mut index = BoundedBuckets::empty();
        let bound = NonZeroUsize::MIN;
        for (shape, method_owner) in competing {
            index.insert_scoped((Method::Get, shape.arity()), (shape, method_owner), bound);
        }
        index.insert_scoped((Method::Post, Some(2)), facts[0].clone(), bound);
        assert!(matches!(
            index.get_scoped(&(Method::Get, Some(2))),
            Err(Refusal::CandidateLimit)
        ));
        assert_eq!(
            index.get_scoped(&(Method::Post, Some(2))).unwrap(),
            Some(&facts[..1])
        );
    }
}
