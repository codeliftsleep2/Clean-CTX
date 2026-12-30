use super::{TestBedReference, ValueImportIndex, observe_in_tree, reference};

#[test]
fn issue_192_test_bed_compiled_profile_changes_operand_selection() {
    let revised = r#"{
        "module":"@angular/core/testing",
        "receiver":"TestBed",
        "configuration":{"method":"configureTestingModule","argument":1,"allow_trailing":false},
        "component":{"method":"createComponent","argument":1,"allow_trailing":true},
        "fields":[{"name":"imports"}]
    }"#;
    let profile = TestBedReference::compile(revised).unwrap();
    let source = r#"
import { TestBed as Bed } from "@angular/core/testing";
Bed.configureTestingModule(options, { imports: [NewComponent] });
Bed.createComponent(OldComponent, NewComponent, ...options);
Bed.createComponent(...unknown, UnprovedComponent);
"#;
    let (_, tree) = crate::ir::invocation_evidence::collect_typescript_source_with_tree(source).unwrap();
    let root = tree.root_node();
    let imports = ValueImportIndex::new("testing-profile.ts", source, root);
    let old = observe_in_tree(source, root, &imports, None, true, true, reference());
    let new = observe_in_tree(source, root, &imports, None, true, true, &profile);
    assert!(old.summaries.is_empty());
    assert!(old.components.iter().map(String::as_str).eq(["OldComponent"]));
    assert_eq!(new.summaries, ["imports=[NewComponent]"]);
    assert!(new.components.iter().map(String::as_str).eq(["NewComponent"]));

    let duplicate = revised.replace(
        r#"[{"name":"imports"}]"#,
        r#"[{"name":"imports"},{"name":"imports"}]"#,
    );
    assert!(TestBedReference::compile(&duplicate).is_none());
}

#[test]
fn issue_192_test_bed_method_key_competes_only_with_its_property() {
    let source = r#"
import { TestBed } from "@angular/core/testing";
TestBed.configureTestingModule({
    imports: [KeptComponent],
    providers: [UnprovedService],
    providers() {},
});
"#;
    let (_, tree) = crate::ir::invocation_evidence::collect_typescript_source_with_tree(source).unwrap();
    let root = tree.root_node();
    let imports = ValueImportIndex::new("testing-profile.ts", source, root);
    let observed = observe_in_tree(source, root, &imports, None, true, false, reference());
    assert_eq!(observed.summaries, ["imports=[KeptComponent]"]);
}
