//! Core capture emission and language-layer finalization passes.

use super::{IRPass, PassContext, PassError, locate_method_body};
use crate::compaction::{
    extract_bare_class_name, extract_bare_field_name, extract_field, extract_method_sig,
    extract_rust_struct_name,
};
use crate::compression::Fidelity;
use crate::compression::capture_pipeline::{CapturedNode, run_core_capture_pipeline_with_tree};
use crate::ir::calls::{
    ARROW_NAME_CAPTURE, ARROW_ROOT_CAPTURE, CALL_ARGUMENT_CAPTURE, CALL_CALLEE_CAPTURE,
    CALL_SPREAD_CAPTURE,
};
use crate::ir::opcodes::{ControlSummary, CoreOp, DeclarationModifier};
use crate::ir::symbol_table::SymbolKind;
use std::collections::{HashMap, HashSet};

#[cfg(all(test, feature = "typescript"))]
#[path = "../../tests/ir/ci_runtime_core_query.rs"]
mod ci_runtime_query_tests;

mod csharp;
pub(crate) use csharp::CSharpDeclarationInputs;
mod typescript;
use csharp::{apply_csharp_declaration_names, emit_csharp_class_base_type};

/// Pass 1: Core IR emission from tree-sitter captures.
pub struct CoreIRPass;

impl CoreIRPass {
    pub fn new() -> Self {
        Self
    }
}

impl Default for CoreIRPass {
    fn default() -> Self {
        Self::new()
    }
}

impl IRPass for CoreIRPass {
    fn name(&self) -> &str {
        "core_ir"
    }

    fn run(&self, state: &mut PassContext) -> Result<(), PassError> {
        if state.source.is_empty() {
            return Ok(());
        }

        let language = state.language.clone().ok_or_else(|| PassError {
            pass_name: self.name().to_string(),
            message: "no tree-sitter language configured".to_string(),
        })?;
        let query_string = state.query_string.clone();
        let source = state.source.clone();
        let fidelity = state.fidelity;
        let file_id = state.file_id.clone();
        let skip_set = state.skip_set.clone();
        let focus = state.focus.clone();

        // ONE tree-sitter parse: the language's invocation-capture query (when a
        // native call producer exists) is compiled into the SAME query, so the
        // call facts are captured by the walk that already parses the file.
        let retain_typescript_tree = query_string == crate::queries::TS_QUERY
            && crate::compression::language::safe_typescript_language().as_ref() == Some(&language);
        let (mut captures, tree) = run_core_capture_pipeline_with_tree(
            language,
            &query_string,
            &source,
            fidelity,
            |capture_name, raw, fidelity| match capture_name {
                "class.root" => Some(extract_bare_class_name(raw)),
                "interface.root" => Some(extract_bare_class_name(raw)),
                "struct.root" | "trait.root" | "impl.root" => Some(extract_rust_struct_name(raw)),
                "enum.root" => {
                    if query_string == crate::queries::CS_QUERY {
                        Some(extract_bare_class_name(raw))
                    } else {
                        Some(extract_rust_struct_name(raw))
                    }
                }
                "method.root" => Some(extract_method_sig(raw, fidelity)),
                "field.root" => Some(extract_field(raw, fidelity)),
                _ => Some(raw.to_string()),
            },
        )
        .map_err(|error| PassError {
            pass_name: self.name().to_string(),
            message: format!("capture pipeline error: {error}"),
        })?;
        state.typescript_tree = retain_typescript_tree.then_some(tree);

        if query_string == crate::queries::CS_QUERY {
            apply_csharp_declaration_names(&mut captures);
            state.csharp_declarations.collect_class_arities(&captures);
            state
                .csharp_declarations
                .collect_attribute_evidence(&captures);
            captures.retain(|capture| {
                !capture.name.starts_with("csharp.attribute_string")
                    && capture.name != "csharp.attribute_explicit_target"
                    && capture.name != "csharp.attribute_method_target"
                    && capture.name != "csharp.attribute_type_target"
                    && capture.name != "csharp.attribute_without_arguments"
                    && capture.name != "_attribute_arguments"
                    && capture.name != "csharp.method_attribute_owner"
                    && capture.name != "csharp.class_attribute_owner"
            });
        }
        if query_string == crate::queries::TS_QUERY {
            typescript::apply_declaration_names(&mut captures);
            captures.retain(|capture| !capture.name.starts_with("ts.identity."));
        }

        if query_string == crate::queries::TS_QUERY || query_string == crate::queries::CS_QUERY {
            state.invocation_occurrences =
                crate::ir::invocation_evidence::collect_invocations(&captures);
        }

        #[cfg(feature = "typescript")]
        if query_string == crate::queries::TS_QUERY {
            state.angular_initializers = crate::angular_meta::inject_evidence::collect(
                &source,
                &captures,
                &state.invocation_occurrences,
            );
            captures.retain(|capture| !capture.name.starts_with("angular.initializer."));
            state.ngrx_class_actions =
                crate::angular_meta::ngrx::legacy::collect(&source, &captures);
            state.ngrx_selector_declarations =
                crate::angular_meta::ngrx::selector_declarations::collect(
                    &source,
                    state.canonical_path.as_deref(),
                    &captures,
                    state.typescript_tree.as_ref(),
                );
            state.ngrx_action_type_bindings = crate::angular_meta::ngrx::type_binding::collect(
                &source,
                state.canonical_path.as_deref(),
                &captures,
                &state.ngrx_class_actions,
            );
            state.ngrx_legacy_discriminants = crate::angular_meta::ngrx::discriminants::collect(
                &source,
                state.canonical_path.as_deref(),
                &captures,
                state.typescript_tree.as_ref(),
            );
            state.ngrx_legacy_transitions = crate::angular_meta::ngrx::transitions::collect(
                &source,
                state.canonical_path.as_deref(),
                &captures,
                &state.ngrx_action_type_bindings,
            );
            state.ngrx_constructor_dispatches = crate::angular_meta::ngrx::constructors::collect(
                &source,
                state.canonical_path.as_deref(),
                &captures,
                &state.ngrx_class_actions,
                &state.invocation_occurrences,
            );
            state.ngrx_service_dispatches = crate::angular_meta::ngrx::service_owners::collect(
                &source,
                state.canonical_path.as_deref(),
                &captures,
                &state.invocation_occurrences,
                &state.angular_initializers,
                &state.ngrx_constructor_dispatches,
                state.typescript_tree.as_ref(),
            );
            captures.retain(|capture| {
                !capture.name.starts_with("ngrx.service.")
                    && !capture.name.starts_with("ngrx.ctor.")
                    && !capture.name.starts_with("ngrx.transition.")
                    && !capture.name.starts_with("ngrx.legacy.")
                    && !capture.name.starts_with("ngrx.selector.")
                    && !capture.name.starts_with("ngrx.type.")
            });
        }

        // TypeScript places `export` on an `export_statement` wrapper rather
        // than inside the declaration node captured as `class.root` or
        // `interface.root`. Join the structural wrapper capture to its exact
        // declaration child by source span. This deliberately does not inspect
        // descendant or surrounding source text.
        let exported_classes: HashSet<(usize, usize)> = captures
            .iter()
            .filter(|cap| cap.name == "export.class")
            .map(|cap| (cap.start_byte, cap.end_byte))
            .collect();
        let exported_interfaces: HashSet<(usize, usize)> = captures
            .iter()
            .filter(|cap| cap.name == "export.interface")
            .map(|cap| (cap.start_byte, cap.end_byte))
            .collect();

        let mut csharp_class_owners: HashMap<(usize, usize), String> = HashMap::new();
        for cap in &captures {
            // Private evidence captures must not affect canonical emission or
            // the timing of existing callable-scope transitions.
            if cap.name.starts_with("invoke.")
                || matches!(
                    cap.name.as_str(),
                    "csharp.generic_class" | "csharp.class_type_parameter"
                )
            {
                continue;
            }
            // Callable-scope maintenance is independent of filtering: the walk
            // has advanced past `cap.start_byte` either way, so scopes whose
            // region closed are popped and their call facts settled.
            state.refresh_callable_owner(cap.start_byte);

            // The CBM filter-first skip test is defined on the public
            // `CapEntry` projection (it reads only the capture name and text),
            // so the richer node walk projects on demand. The projection is
            // only built on the skip path.
            if let Some(skip) = &skip_set
                && !skip.is_empty()
                && crate::compression::pipeline::should_skip_capture(&cap.to_entry(), skip)
            {
                continue;
            }
            match cap.name.as_str() {
                // Native call facts: the generic producer assembles
                // `CoreOp::Call` from the callee + argument captures of one
                // query match and settles them when the owning callable's
                // region closes.
                CALL_CALLEE_CAPTURE => state.record_call_callee(
                    cap.match_index,
                    cap.start_byte,
                    cap.end_byte,
                    &cap.text,
                ),
                CALL_ARGUMENT_CAPTURE => state.record_call_argument(cap.match_index),
                CALL_SPREAD_CAPTURE => state.record_call_spread(cap.match_index),
                // Bound-arrow callable identity rides the same adapter query
                // and the same query-match identity as the invocation captures.
                // The name is recorded here (the name node precedes the arrow
                // node in document order) and consumed exactly once, when the
                // arrow declaration capture of that match is visited.
                ARROW_NAME_CAPTURE => state
                    .call_producer
                    .record_arrow_name(cap.match_index, &cap.text),
                ARROW_ROOT_CAPTURE => register_arrow_capture(state, cap, &file_id),
                "export.class" | "export.interface" => {}
                "class.root" | "struct.root" | "enum.root" | "trait.root" | "record.root" => {
                    let class_id = state.next_id("C");
                    state
                        .instructions
                        .push(CoreOp::DefClass(class_id.clone(), cap.text.clone()));
                    if query_string == crate::queries::CS_QUERY && cap.name == "class.root" {
                        csharp_class_owners
                            .insert((cap.start_byte, cap.end_byte), class_id.clone());
                    }
                    if exported_classes.contains(&(cap.start_byte, cap.end_byte)) {
                        state.instructions.push(CoreOp::ClassModifiers(
                            class_id.clone(),
                            vec![DeclarationModifier::Export],
                        ));
                    }
                    state.push_type_scope(class_id.clone(), cap.end_byte);
                    state.layer_context.current_class_name = Some(cap.raw_text.clone());
                    state.layer_context.current_class_bare_name = Some(cap.text.clone());
                    state.layer_context.symbol_table_mut().register(
                        class_id,
                        cap.text.clone(),
                        SymbolKind::Class,
                        &file_id,
                    );
                    for layer in state.language_layers.iter_mut() {
                        state.instructions.extend(layer.process_capture(
                            &cap.name,
                            &cap.raw_text,
                            &mut state.layer_context,
                        ));
                    }
                }
                "interface.root" => {
                    let interface_id = state.next_id("I");
                    state
                        .instructions
                        .push(CoreOp::DefInterface(interface_id.clone(), cap.text.clone()));
                    if exported_interfaces.contains(&(cap.start_byte, cap.end_byte)) {
                        state.instructions.push(CoreOp::InterfaceModifiers(
                            interface_id.clone(),
                            vec![DeclarationModifier::Export],
                        ));
                    }
                    state.push_interface_scope(interface_id.clone(), cap.end_byte);
                    state.layer_context.current_class_name = Some(cap.raw_text.clone());
                    state.layer_context.current_class_bare_name = Some(cap.text.clone());
                    state.layer_context.symbol_table_mut().register(
                        interface_id,
                        cap.text.clone(),
                        SymbolKind::Interface,
                        &file_id,
                    );
                    for layer in state.language_layers.iter_mut() {
                        state.instructions.extend(layer.process_capture(
                            &cap.name,
                            &cap.raw_text,
                            &mut state.layer_context,
                        ));
                    }
                }
                "impl.root" => process_impl_capture(state, cap),
                "method.root" | "constructor.root" | "func.root" => {
                    process_method_capture(
                        state,
                        cap,
                        &file_id,
                        fidelity,
                        focus.as_ref(),
                        query_string == crate::queries::CS_QUERY,
                    );
                }
                "field.root" => {
                    state.refresh_type_owner(cap.start_byte);
                    let field_name = extract_bare_field_name(&cap.raw_text);
                    if field_name.is_empty() {
                        continue;
                    }
                    let field_id = state.next_id("F");
                    if let Some(class_id) = state.current_class.clone() {
                        state.instructions.push(CoreOp::DefField(
                            class_id,
                            field_id.clone(),
                            field_name.clone(),
                        ));
                    } else if let Some(interface_id) = state.current_interface.clone() {
                        state.instructions.push(CoreOp::DefInterfaceField(
                            interface_id,
                            field_id.clone(),
                            field_name.clone(),
                        ));
                    } else {
                        continue;
                    }
                    for layer in state.language_layers.iter_mut() {
                        state.instructions.extend(layer.process_capture(
                            &cap.name,
                            &cap.text,
                            &mut state.layer_context,
                        ));
                    }
                }
                "import.root" | "package.root" => {
                    state.emit_import_ir(&cap.raw_text);
                    for layer in state.language_layers.iter_mut() {
                        state.instructions.extend(layer.process_capture(
                            &cap.name,
                            &cap.text,
                            &mut state.layer_context,
                        ));
                    }
                }
                "type.root" => {
                    let alias_id = state.next_id("T");
                    state.instructions.push(CoreOp::TypeAlias(
                        alias_id,
                        canonical_type_alias_target(&cap.raw_text),
                    ));
                    dispatch_capture(state, cap, false);
                }
                "mod.root" => dispatch_capture(state, cap, false),
                "if.root" => push_control_summary(state, ControlSummary::Branch),
                "for.root" | "while.root" | "loop.root" => {
                    push_control_summary(state, ControlSummary::Loop);
                }
                "return.root" => push_control_summary(state, ControlSummary::Return),
                "throw.root" => push_control_summary(state, ControlSummary::Throw),
                "do.root" | "try.root" | "switch.root" | "match.root" => {
                    push_control_summary(state, ControlSummary::Branch);
                }
                "csharp.base_type" if query_string == crate::queries::CS_QUERY => {
                    emit_csharp_class_base_type(state, cap, &captures, &csharp_class_owners);
                }
                _ => dispatch_capture(state, cap, false),
            }
        }

        // Settle the last callable's call facts before flushing its summaries.
        state.flush_callable_calls();
        state.flush_control_summaries();
        state.captures = captures.iter().map(CapturedNode::to_entry).collect();
        Ok(())
    }
}

fn process_impl_capture(state: &mut PassContext, cap: &CapturedNode) {
    let previous_class = state.current_class.clone();
    state.refresh_type_owner(cap.start_byte);
    match state.current_class.clone() {
        Some(class_id) => state.push_type_scope(class_id, cap.end_byte),
        None => {
            if let Some(class_id) = previous_class {
                state.push_type_scope(class_id, cap.end_byte);
            } else {
                let self_type = cap.text.split(':').next().unwrap_or(&cap.text).to_string();
                if !self_type.is_empty() {
                    let class_id = state.next_id("C");
                    state
                        .instructions
                        .push(CoreOp::DefClass(class_id.clone(), self_type.clone()));
                    state.push_type_scope(class_id, cap.end_byte);
                    state.layer_context.current_class_name = Some(cap.raw_text.clone());
                    state.layer_context.current_class_bare_name = Some(self_type);
                }
            }
        }
    }
    dispatch_capture(state, cap, true);
}

fn process_method_capture(
    state: &mut PassContext,
    cap: &CapturedNode,
    file_id: &str,
    fidelity: Fidelity,
    focus: Option<&std::collections::HashSet<String>>,
    is_csharp: bool,
) {
    let Some(owner) = resolve_callable_owner(state, cap, file_id) else {
        return;
    };

    state.flush_control_summaries();
    let method_id = state.next_id("M");
    state.current_method = Some(method_id.clone());
    // Native call facts: this declaration's source span owns every invocation
    // inside it (excluding any nested callable, which pushes its own scope).
    state.push_callable_scope(method_id.clone(), cap.start_byte, cap.end_byte);
    state.layer_context.current_method = Some(method_id.clone());
    state.layer_context.current_method_name = Some(cap.text.clone());
    let method_name = state.emit_method_ir(&owner, &method_id, &cap.text);
    if is_csharp {
        state.csharp_declarations.methods.insert(
            (cap.start_byte, cap.end_byte),
            (method_id.clone(), method_name.clone()),
        );
    }
    if is_csharp {
        let raw_signature = extract_method_sig(&cap.raw_text, Fidelity::High);
        let declared_return = super::parse_method_sig(&raw_signature).return_type;
        if let Some(CoreOp::Return(_, return_type)) = state
            .instructions
            .iter_mut()
            .rev()
            .find(|op| matches!(op, CoreOp::Return(owner, _) if owner == &method_id))
        {
            *return_type = declared_return;
        }
    }

    if fidelity == Fidelity::Edit
        && focus.is_none_or(|focused| focused.contains(&method_name))
        && let Some((body, body_offset)) = locate_method_body(&cap.raw_text)
    {
        state.instructions.push(CoreOp::Body(
            method_id,
            body,
            Some(cap.start_byte as u64 + body_offset as u64),
            Some(cap.end_byte as u64),
        ));
    }
    dispatch_capture(state, cap, true);
}

/// Resolve the class a callable declaration belongs to: the innermost open type
/// scope, or the file-wide synthetic class for a top-level callable
/// (`func.root` / `arrow.root` with no enclosing class).
///
/// `None` means the declaration has no home in this compilation (a member
/// declaration outside every type), and the caller must register nothing.
fn resolve_callable_owner(
    state: &mut PassContext,
    cap: &CapturedNode,
    file_id: &str,
) -> Option<super::TypeOwner> {
    state.refresh_type_owner(cap.start_byte);
    match (state.current_class.clone(), state.current_interface.clone()) {
        (Some(class_id), None) => Some(super::TypeOwner::Class(class_id)),
        (None, Some(interface_id)) => Some(super::TypeOwner::Interface(interface_id)),
        (None, None) if cap.name == "func.root" || cap.name == ARROW_ROOT_CAPTURE => {
            let class_id = state.next_id("C");
            let file_class = format!("__file_{file_id}");
            state
                .instructions
                .push(CoreOp::DefClass(class_id.clone(), file_class.clone()));
            state.push_file_scope(class_id.clone());
            state.layer_context.current_class_name = Some(file_class.clone());
            state.layer_context.current_class_bare_name = Some(file_class);
            Some(super::TypeOwner::Class(class_id))
        }
        _ => None,
    }
}

/// Register one BOUND ARROW declaration as a callable: its written owner name
/// becomes a `DefMethod` identity (`builtin` / `Method` / `<name>` downstream)
/// and its own source span becomes the innermost callable scope.
///
/// This is the SAME ownership machinery the method/function declarations use —
/// `push_callable_scope` — so no second ownership algorithm exists: an
/// invocation inside the arrow body is owned by the arrow, an invocation inside
/// a nested ANONYMOUS arrow is still owned by this arrow (the anonymous arrow
/// pushes no scope), and everything after the arrow's span falls back to the
/// enclosing callable.
///
/// Deliberately narrow, so no existing stream changes:
///   * no `Param` / `Return` / `Body` ops — an arrow declares no signature this
///     model can recover, and the write path's units stay body-backed as before;
///   * `current_method`, the accumulated method flags and the layer context are
///     left untouched — the arrow is an identity plus an ownership scope, never
///     a method-flag carrier, so flag placement and layer dispatch for the
///     enclosing declaration are byte-identical to before;
///   * no layers are dispatched, so no language layer sees an unknown capture.
///
/// `take_arrow_name` returns `None` when the declaration carries no stable name
/// in this walk (its name capture was skipped or never bound). Nothing is then
/// registered: an anonymous arrow is never given an invented caller identity.
fn register_arrow_capture(state: &mut PassContext, cap: &CapturedNode, file_id: &str) {
    let Some(name) = state.call_producer.take_arrow_name(cap.match_index) else {
        return;
    };
    let Some(owner) = resolve_callable_owner(state, cap, file_id) else {
        return;
    };
    let method_id = state.next_id("M");
    match owner {
        super::TypeOwner::Class(class_id) => {
            state
                .instructions
                .push(CoreOp::DefMethod(class_id, method_id.clone(), name))
        }
        super::TypeOwner::Interface(interface_id) => state.instructions.push(
            CoreOp::DefInterfaceMethod(interface_id, method_id.clone(), name),
        ),
    }
    state.push_callable_scope(method_id, cap.start_byte, cap.end_byte);
}

/// Extract a canonical TypeScript type-alias target (`Identifier = string`
/// yields `string`) without trusting the presentation-normalized capture text.
/// A root with no explicit assignment falls back to that capture text.
fn canonical_type_alias_target(raw: &str) -> String {
    let line = raw.lines().next().unwrap_or(raw).trim();
    if let Some((_, target)) = line.split_once('=') {
        let target = target.trim().trim_end_matches(';').trim();
        if !target.is_empty() {
            return target.to_string();
        }
    }
    line.to_string()
}

fn dispatch_capture(state: &mut PassContext, cap: &CapturedNode, use_raw_text: bool) {
    let text = if use_raw_text {
        &cap.raw_text
    } else {
        &cap.text
    };
    for layer in state.language_layers.iter_mut() {
        state
            .instructions
            .extend(layer.process_capture(&cap.name, text, &mut state.layer_context));
    }
}

fn push_control_summary(state: &mut PassContext, summary: ControlSummary) {
    if state.current_method.is_some() {
        state.current_control_summaries.push(summary);
    }
}

/// Pass 2: Language layer finalization.
pub struct LanguageLayerPass;

impl LanguageLayerPass {
    pub fn new() -> Self {
        Self
    }
}

impl Default for LanguageLayerPass {
    fn default() -> Self {
        Self::new()
    }
}

impl IRPass for LanguageLayerPass {
    fn name(&self) -> &str {
        "language_layer"
    }

    fn run(&self, state: &mut PassContext) -> Result<(), PassError> {
        for layer in state.language_layers.iter_mut() {
            state
                .instructions
                .extend(layer.finalize(&mut state.layer_context));
        }
        Ok(())
    }
}

#[cfg(all(test, feature = "typescript"))]
#[path = "../../tests/ir/native_feature_evidence.rs"]
mod native_feature_evidence_tests;
