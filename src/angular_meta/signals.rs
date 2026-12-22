// src/angular_meta/signals.rs
//
// Signals Meta-Layer — Phase 3 of the Angular Ecosystem Deepening.
//
// Detects and compresses Angular Signals constructs — `signal()`,
// `computed()`, `effect()`, `toSignal()`, `toObservable()`,
// `linkedSignal()` — in Angular TypeScript files.
//
// # Purely additive
//
// The Signals meta-layer never modifies existing TS compression output.
// It only appends a `// --- Φ Signals Meta ---` block below the existing
// compacted class. Non-Signals files pay zero overhead (import-gate
// detection via `@angular/core`).

use crate::angular_meta::phi::PhiMarker;
use crate::compression::Fidelity;
use crate::ir::invocation_evidence::{InvocationEvidenceView, SourceSpan};

// ---------------------------------------------------------------------------
// SignalKind — single source of truth for Signals marker vocabulary
// ---------------------------------------------------------------------------

/// Every known `Φ` marker kind for Angular Signals constructs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Deserialize)]
pub enum SignalKind {
    Signal,
    Computed,
    SignalEffect,
    ToSignal,
    ToObservable,
    LinkedSignal,
}

impl PhiMarker for SignalKind {
    /// The `Φ` marker prefix for this kind.
    fn marker_prefix(self) -> &'static str {
        match self {
            Self::Signal => "Φsignal:",
            Self::Computed => "Φcomputed:",
            Self::SignalEffect => "Φsig-effect:",
            Self::ToSignal => "ΦtoSignal:",
            Self::ToObservable => "ΦtoObservable:",
            Self::LinkedSignal => "ΦlinkedSignal:",
        }
    }

    /// The human-readable expansion.
    fn expansion(self) -> &'static str {
        match self {
            Self::Signal => "signal()",
            Self::Computed => "computed()",
            Self::SignalEffect => "effect()",
            Self::ToSignal => "toSignal()",
            Self::ToObservable => "toObservable()",
            Self::LinkedSignal => "linkedSignal()",
        }
    }

    /// All variants in a canonical order.
    fn all_in_expand_order() -> &'static [SignalKind] {
        &[
            Self::SignalEffect, // Φsig-effect: (12 chars)
            Self::ToObservable, // ΦtoObservable: (14 chars)
            Self::LinkedSignal, // ΦlinkedSignal: (14 chars)
            Self::ToSignal,     // ΦtoSignal: (10 chars)
            Self::Computed,     // Φcomputed: (10 chars)
            Self::Signal,       // Φsignal: (8 chars)
        ]
    }

    /// Look up a [`SignalKind`] by its marker token string.
    fn from_token(token: &str) -> Option<SignalKind> {
        match token {
            "Φsignal" => Some(Self::Signal),
            "Φcomputed" => Some(Self::Computed),
            "Φsig-effect" => Some(Self::SignalEffect),
            "ΦtoSignal" => Some(Self::ToSignal),
            "ΦtoObservable" => Some(Self::ToObservable),
            "ΦlinkedSignal" => Some(Self::LinkedSignal),
            _ => None,
        }
    }

    /// Returns the token string.
    fn token(self) -> &'static str {
        match self {
            Self::Signal => "Φsignal",
            Self::Computed => "Φcomputed",
            Self::SignalEffect => "Φsig-effect",
            Self::ToSignal => "ΦtoSignal",
            Self::ToObservable => "ΦtoObservable",
            Self::LinkedSignal => "ΦlinkedSignal",
        }
    }
}

// ---------------------------------------------------------------------------
// Data structures
// ---------------------------------------------------------------------------

/// A single signal declaration.
#[derive(Debug, Clone)]
pub struct SignalDecl {
    pub name: String,
    pub kind: SignalKind,
    pub type_param: Option<String>,
}

/// The complete Signals shape extracted from a file.
#[derive(Debug, Clone, Default)]
pub struct SignalShape {
    pub signals: Vec<SignalDecl>,
}

impl SignalShape {
    /// Returns `true` if there are no signal artifacts to emit.
    pub fn is_empty(&self) -> bool {
        self.signals.is_empty()
    }

    /// Render the full `Φ Signals Meta` block at the given fidelity.
    pub fn render(&self, fidelity: Fidelity) -> String {
        if self.is_empty() {
            return String::new();
        }
        let mut s = String::new();
        s.push_str("// --- Φ Signals Meta ---\n");
        for sig in &self.signals {
            match fidelity {
                Fidelity::Low => {
                    // `marker_prefix()` already includes the trailing `:`
                    // (e.g. `"Φsignal:"`), so we must NOT add another one.
                    s.push_str(&format!("  {}{}\n", sig.kind.marker_prefix(), sig.name));
                }
                Fidelity::Medium | Fidelity::High | Fidelity::Edit | Fidelity::Verbatim => {
                    if let Some(ref tp) = sig.type_param {
                        // `expansion()` returns e.g. `"signal()"`.
                        // Insert the generic param before the `()` so we
                        // render `signal<number>()`, not `signal()number`.
                        let expansion = sig.kind.expansion();
                        let (base, suffix) = if let Some(paren_idx) = expansion.find('(') {
                            (&expansion[..paren_idx], &expansion[paren_idx..])
                        } else {
                            (expansion, "")
                        };
                        s.push_str(&format!(
                            "  {}{} = {}<{}>{}\n",
                            sig.kind.marker_prefix(),
                            sig.name,
                            base,
                            tp,
                            suffix
                        ));
                    } else {
                        s.push_str(&format!("  {}{}\n", sig.kind.marker_prefix(), sig.name));
                    }
                }
            }
        }
        s
    }
}

// ---------------------------------------------------------------------------
// Detection — import gate
// ---------------------------------------------------------------------------

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct SignalRecipe<'a> {
    module: &'a str,
    name: &'a str,
    kind: SignalKind,
    contexts: Vec<SignalContext>,
}

#[derive(Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum SignalContext {
    FieldInitializer,
    VariableInitializer,
    ThisAssignment,
    ExpressionStatement,
}

type SignalExports = std::collections::BTreeMap<&'static str, SignalRecipe<'static>>;
type SignalRecipes = std::collections::BTreeMap<&'static str, SignalExports>;

fn signal_recipes() -> &'static SignalRecipes {
    static RECIPES: std::sync::OnceLock<SignalRecipes> = std::sync::OnceLock::new();
    RECIPES.get_or_init(|| {
        let rows = crate::semantic_intelligence::compile_reference(
            include_str!("signal-reference.json"),
            |recipe: SignalRecipe<'static>| {
                let contexts = &recipe.contexts;
                (!recipe.module.trim().is_empty() && !contexts.is_empty()
                    && contexts.iter().enumerate().all(|(index, context)| !contexts[..index].contains(context)))
                    .then_some((recipe.name, recipe))
            },
        ).expect("valid embedded signal recipes");
        let mut recipes = SignalRecipes::new();
        for (name, recipe) in rows {
            recipes.entry(recipe.module).or_default().insert(name, recipe);
        }
        recipes
    })
}

/// Check the existing inexpensive import gate before acquiring syntax.
/// Exact value binding remains necessary for the emitted marker.
pub fn has_signal_imports(source: &str) -> bool {
    signal_recipes().iter().any(|(module, exports)| {
        source.contains(*module) && exports.keys().any(|name| source.contains(*name))
    })
}

/// Extract written signal initialization and effect registration markers.
pub fn extract_signal_shape(source: &str, _fidelity: Fidelity) -> Option<SignalShape> {
    extract_signal_shape_with_tree(source, None, None, None)
}

pub(crate) fn extract_signal_shape_with_tree<'source, 'tree>(
    source: &'source str,
    captured_tree: Option<&'tree tree_sitter::Tree>,
    shared: Option<&crate::ir::typescript_value_import_binding::ValueImportIndex<'source, 'tree>>,
    invocations: Option<&InvocationEvidenceView<'_>>,
) -> Option<SignalShape> {
    if !has_signal_imports(source) {
        return None;
    }
    if let (Some(tree), Some(imports)) = (captured_tree, shared)
        && imports.matches(source, tree.root_node())
    {
        let root = tree.root_node();
        return match invocations.filter(|view| view.borrows_source(source)) {
            Some(view) => project_retained_signals(source, root, imports, view),
            None => project_signals(source, root, imports),
        };
    }
    let local_tree = if captured_tree.is_none() {
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&crate::compression::language::safe_typescript_language()?)
            .ok()?;
        parser.parse(source, None)
    } else {
        None
    };
    let root = captured_tree.or(local_tree.as_ref())?.root_node();
    let imports = crate::ir::typescript_value_import_binding::ValueImportIndex::new(
        "angular-signal-presentation",
        source,
        root,
    );
    project_signals(source, root, &imports)
}

fn project_retained_signals(
    source: &str,
    root: tree_sitter::Node<'_>,
    imports: &crate::ir::typescript_value_import_binding::ValueImportIndex<'_, '_>,
    view: &InvocationEvidenceView<'_>,
) -> Option<SignalShape> {
    let signals: Vec<_> = view.occurrences().iter().filter_map(|call| {
        let reference = call.callee().reference_span()?;
        let (module, export) = imports.bind_callee(reference, matches!(call.callee(), crate::ir::invocation_evidence::WrittenCallee::Member { .. }))?;
        let recipe = signal_recipes().get(module)?.get(export)?;
        let span = call.span();
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|counts| counts.angular_signal_call_node_lookups += 1);
        let mut node = root.named_descendant_for_byte_range(span.start_byte(), span.end_byte())?;
        while node.start_byte() == span.start_byte() && node.end_byte() == span.end_byte() {
            if node.kind() == "call_expression" {
                return project_signal_call(source, node, recipe);
            }
            node = node.parent()?;
        }
        None
    }).collect();
    (!signals.is_empty()).then_some(SignalShape { signals })
}

fn project_signals(
    source: &str,
    root: tree_sitter::Node<'_>,
    imports: &crate::ir::typescript_value_import_binding::ValueImportIndex<'_, '_>,
) -> Option<SignalShape> {
    let mut signals = Vec::new();
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        let children: Vec<_> = node.named_children(&mut node.walk()).collect();
        pending.extend(children.into_iter().rev());
        if let Some(declaration) = signal_declaration(source, imports, node) {
            signals.push(declaration);
        }
    }
    (!signals.is_empty()).then_some(SignalShape { signals })
}

fn signal_declaration(
    source: &str,
    imports: &crate::ir::typescript_value_import_binding::ValueImportIndex<'_, '_>,
    call: tree_sitter::Node<'_>,
) -> Option<SignalDecl> {
    if call.kind() != "call_expression" {
        return None;
    }
    let callee = call.child_by_field_name("function")?;
    let span = SourceSpan::new(callee.start_byte(), callee.end_byte()).ok()?;
    let (module, export) = imports.bind_callee(span, callee.kind() == "member_expression")?;
    let recipe = signal_recipes().get(module)?.get(export)?;
    project_signal_call(source, call, recipe)
}

fn project_signal_call(source: &str, call: tree_sitter::Node<'_>, recipe: &SignalRecipe<'_>) -> Option<SignalDecl> {
    if call
            .children(&mut call.walk())
            .any(|child| matches!(child.kind(), "optional_chain" | "?."))
    {
        return None;
    }
    let owner = call.parent()?;
    let bytes = source.as_bytes();
    let (context, name) = match owner.kind() {
        "public_field_definition" | "variable_declarator"
            if owner.child_by_field_name("value") == Some(call) =>
        {
            let name = owner.child_by_field_name("name")?;
            if !matches!(name.kind(), "identifier" | "property_identifier") {
                return None;
            }
            let context = if owner.kind() == "public_field_definition" {
                SignalContext::FieldInitializer
            } else {
                SignalContext::VariableInitializer
            };
            (context, Some(name.utf8_text(bytes).ok()?))
        }
        "assignment_expression" if owner.child_by_field_name("right") == Some(call) => {
            let lhs = owner.child_by_field_name("left")?;
            let member = lhs.child_by_field_name("property")?;
            if lhs.kind() != "member_expression"
                || lhs.child_by_field_name("object")?.kind() != "this"
            {
                return None;
            }
            (SignalContext::ThisAssignment, Some(member.utf8_text(bytes).ok()?))
        }
        "expression_statement" => (SignalContext::ExpressionStatement, None),
        _ => return None,
    };
    if !recipe.contexts.contains(&context) {
        return None;
    }
    let type_param = call
        .named_children(&mut call.walk())
        .find(|child| child.kind() == "type_arguments")
        .and_then(|child| child.utf8_text(bytes).ok())
        .and_then(|text| text.strip_prefix('<')?.strip_suffix('>'))
        .map(|text| text.trim().to_owned());
    Some(SignalDecl {
        name: name.unwrap_or("?").to_owned(),
        kind: recipe.kind,
        type_param,
    })
}

// ---------------------------------------------------------------------------
// Expansion
// ---------------------------------------------------------------------------

/// Expand every recognised Signals `Φ` marker in a line back to its
/// human-readable form.
pub fn expand_phi_in_line(line: &str) -> String {
    crate::angular_meta::phi::expand_phi_in_line::<SignalKind>(line)
}

/// Expand a single Signals `Φ` marker token.
pub fn expand_phi(token: &str) -> Option<&'static str> {
    crate::angular_meta::phi::expand_phi::<SignalKind>(token)
}

#[cfg(test)]
#[path = "../tests/angular_meta/signals.rs"]
mod tests;
