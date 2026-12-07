use super::*;

#[test]
fn resolver_predicate_qualifications_keep_relevant_omissions_and_positive_evidence() {
    let root = fixture();
    write(
        root.path(),
        "app.ts",
        &format!(
            "{POSITIVE}\n{}",
            r#"
const unrelated = {enabled, run() {}};
const hidden = {...defaults};
const relevant = {path:'users', resolve:build()};
const different = {path:'other', resolve:build()};
const shorthand = {path:'users', resolve:{user}};
const computed = {path:'other', resolve:{[key]:UserResolver}};
const unsupportedValue = {path:'users', resolve:{extra:factory()}};
"#
        ),
    );
    let execute = |query| {
        Session::new(vec![root.path().to_path_buf()], limits())
            .unwrap()
            .execute(query)
            .unwrap()
    };
    let forward = execute(query(root.path(), "users"));
    let mut reverse_query = query(root.path(), "UserResolver");
    reverse_query.direction = "reverse".into();
    reverse_query.selector_basis = "written_reference".into();
    let reverse = execute(reverse_query);
    let absent = execute(query(root.path(), "missing"));

    for (out, expected_counts, observations) in [
        (&forward, [4, 2, 2], 2),
        (&reverse, [2, 5, 1], 1),
        (&absent, [6, 2, 0], 0),
    ] {
        let metrics = &out.measurements()["omission_relevance"];
        let [irrelevant, potential, direct] = expected_counts;
        assert_eq!(
            *metrics,
            json!({
                "provably_irrelevant": irrelevant,
                "potentially_relevant": potential,
                "directly_relevant": direct,
            })
        );
        println!(
            "{} omission relevance: {metrics}",
            out.dto().value()["query"]
        );

        let value = out.dto().value();
        let coverage = &value["coverage"]["supported_written_source"];
        let omissions = coverage["omissions"].as_array().unwrap();
        assert_eq!(coverage["state"], "open");
        assert_eq!(omissions.len(), (potential + direct) as usize);
        assert!(omissions.iter().all(|entry| {
            entry["code"] == "unsupported_container"
                && entry["detail"]
                    .as_str()
                    .is_some_and(|detail| detail.starts_with("UnsupportedContainer at "))
        }));
        assert_eq!(
            value["observations"].as_array().unwrap().len(),
            observations
        );
        assert_eq!(value["canonical_registrations"], json!([]));
    }
    assert_eq!(
        absent.dto().value()["search_conclusion"]["state"],
        "not_observed_unknown"
    );
    let observations = forward.dto().value()["observations"].as_array().unwrap();
    assert!(
        observations.iter().any(|entry| {
            entry["key"] == "user" && entry["expression"]["text"] == "UserResolver"
        })
    );
    assert!(observations.iter().any(|entry| {
        entry["key"] == "extra"
            && entry["expression"]["kind"] == "unsupported"
            && entry["expression"]["text"] == "factory()"
    }));
}

#[test]
fn resolver_predicate_closes_only_the_selected_written_scope() {
    let root = fixture();
    write(
        root.path(),
        "app.ts",
        &format!("{POSITIVE}\nconst other = {{path:'other', resolve:build()}};"),
    );
    for representation in [1, 2] {
        let execute = |query| {
            Session::new(vec![root.path().to_path_buf()], limits())
                .unwrap()
                .execute_representation(query, representation)
                .unwrap()
        };
        let forward = execute(query(root.path(), "missing"));
        let mut reverse_query = query(root.path(), "MissingResolver");
        reverse_query.direction = "reverse".into();
        reverse_query.selector_basis = "written_reference".into();
        let reverse = execute(reverse_query);
        let matching_path = execute(query(root.path(), "other"));
        let observed = execute(query(root.path(), "users"));

        let forward = forward.dto().value();
        assert_eq!(
            forward["coverage"]["supported_written_source"]["omissions"],
            json!([])
        );
        assert_eq!(
            forward["coverage"]["supported_written_source"]["state"],
            "closed"
        );
        assert_eq!(
            forward["response_completeness"]["closure_support_communicated"],
            true
        );
        assert_eq!(
            forward["search_conclusion"]["state"],
            "absent_within_closed_predicate"
        );

        for out in [&reverse, &matching_path] {
            let value = out.dto().value();
            assert_eq!(
                value["coverage"]["supported_written_source"]["state"],
                "open"
            );
            assert_eq!(
                value["coverage"]["supported_written_source"]["omissions"]
                    .as_array()
                    .unwrap()
                    .len(),
                1
            );
            assert_eq!(value["search_conclusion"]["state"], "not_observed_unknown");
        }
        let observed = observed.dto().value();
        assert_eq!(observed["search_conclusion"]["state"], "observed");
        assert_eq!(
            observed["observations"][0]["expression"]["text"],
            "UserResolver"
        );
        for value in [
            forward,
            reverse.dto().value(),
            matching_path.dto().value(),
            observed,
        ] {
            assert_eq!(value["coverage"]["angular"]["state"], "open");
            assert_eq!(value["coverage"]["workspace"]["state"], "open");
            assert_eq!(value["canonical_registrations"], json!([]));
        }
    }

    let stale = Session::new(vec![root.path().to_path_buf()], limits())
        .unwrap()
        .before_serving(query(root.path(), "missing"), || {
            write(
                root.path(),
                "app.ts",
                "const changed = {path:'missing', resolve:{item:NowRelevant}};",
            );
        })
        .unwrap();
    let value = stale.dto().value();
    assert_eq!(
        value["coverage"]["supported_written_source"]["state"],
        "open"
    );
    assert_eq!(value["search_conclusion"]["state"], "not_observed_unknown");
    assert!(
        value["failures"]
            .as_array()
            .unwrap()
            .iter()
            .any(|failure| { failure["code"] == "source_changed" })
    );
}
