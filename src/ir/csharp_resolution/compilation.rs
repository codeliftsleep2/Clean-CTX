//! Compilation-local assembly of neutral C# class-resolution inputs.

use super::{
    CSharpAliasContext, CSharpAliasDirective, CSharpInheritanceArc, CSharpInheritanceGraph,
    CSharpOrdinaryImportContext, CSharpResolution, CSharpResolutionEvidence, CSharpSourceSpan,
    CSharpTypeIdentity, resolve_alias_type_reference, resolve_attribute_type_reference,
    resolve_explicit_type_reference, resolve_ordinary_import_type_reference, resolve_type_ancestry,
    source_identity,
};
use crate::compression::capture_pipeline::CapEntry;
use crate::ir::csharp_symbols::{CSharpDeclarationPart, CSharpSourceSymbolIndex, CSharpSymbolKey};
use crate::ir::pipeline::CSharpDeclarationInputs;
use std::collections::{HashMap, VecDeque};

#[path = "compilation/attribute_inputs.rs"]
mod attribute_inputs;
use attribute_inputs::{direct_attributes, index_attribute_captures};
#[path = "compilation/method_inputs.rs"]
mod method_inputs;
use method_inputs::index_methods;
#[path = "compilation/resolved_methods.rs"]
mod method_resolution;
use method_resolution::resolve_members;
#[path = "compilation/property_inputs.rs"]
mod property_inputs;
pub(crate) use property_inputs::{PropertyArgumentDemands, PropertyDemand, ResolvedProperty};

#[cfg(feature = "csharp")]
mod dependencies;
#[cfg(feature = "csharp")]
pub(crate) use dependencies::{
    AncestryObligations, ancestry_obligations, dependency_obligations, resolve_units_and_obligations,
    resolve_units_and_owner_obligations,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CSharpResolvedClass {
    pub owner: String,
    pub files: Vec<String>,
    pub raw_parts: Vec<CSharpClassPart>,
    pub method_ids: Vec<(String, Vec<String>)>,
    pub methods: Vec<CSharpResolvedMethod>,
    pub attributes: Vec<CSharpResolvedAttribute>,
    pub properties: Vec<property_inputs::ResolvedProperty>,
    pub ancestry: CSharpResolution<CSharpTypeIdentity>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CSharpClassPart {
    pub file: String,
    pub span: CSharpSourceSpan,
    pub source: String,
    pub(crate) non_class_members: Vec<CSharpSourceSpan>,
    #[cfg(any(test, feature = "dotnet"))]
    pub(crate) written_fields: Vec<property_inputs::WrittenField>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CSharpResolvedAttribute {
    pub written: String,
    pub file: String,
    pub owner_span: CSharpSourceSpan,
    pub type_operand: Option<(usize, usize)>,
    pub span: CSharpSourceSpan,
    pub positional_string: Option<(usize, usize)>,
    pub without_arguments: bool,
    pub explicit_target: bool,
    pub resolution: CSharpResolution<CSharpTypeIdentity>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CSharpResolvedMethod {
    pub name: String,
    pub file: String,
    pub span: CSharpSourceSpan,
    pub attributes: Vec<CSharpResolvedAttribute>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CSharpCompilationUnit {
    classes: Vec<ClassInput>,
    other_types: Vec<CSharpDeclarationPart>,
}

#[cfg(feature = "csharp")]
impl CSharpCompilationUnit {
    #[cfg(feature = "dotnet")]
    pub(crate) fn written_class_bases(&self) -> impl Iterator<Item = (&str, &str)> {
        self.written_class_base_operands().filter_map(|(owner, operands)| {
            let (_, written) = operands.first()?;
            (!written.is_empty()).then_some((owner, written.as_str()))
        })
    }

    #[cfg(feature = "dotnet")]
    pub(crate) fn written_class_base_operands(&self) -> impl Iterator<Item = (&str, &[WrittenBaseOperand])> {
        self.classes.iter().map(|input| (input.part.key.name.as_str(), input.written_bases.as_slice()))
    }

    /// Neutral declaration evidence for producer-owned reference obligations.
    pub(crate) fn declaration_parts(&self) -> impl Iterator<Item = &CSharpDeclarationPart> {
        self.classes.iter().map(|input| &input.part).chain(&self.other_types)
    }
}

type WrittenBaseOperand = (CSharpSourceSpan, String);

#[derive(Debug, Clone, PartialEq, Eq)]
struct ClassInput {
    part: CSharpDeclarationPart,
    scope: Scope,
    raw_class: String,
    non_class_members: Vec<CSharpSourceSpan>,
    written_bases: Vec<WrittenBaseOperand>,
    method_ids: Vec<String>,
    methods: Vec<MethodInput>,
    attributes: Vec<AttributeInput>,
    properties: property_inputs::PropertyInputs,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AttributeInput {
    written: String,
    span: CSharpSourceSpan,
    positional_string: Option<(usize, usize)>,
    named_members: Vec<WrittenAttributeMember>,
    type_operand: Option<(usize, usize)>,
    without_arguments: bool,
    explicit_target: bool,
    property_identity: Option<property_inputs::PropertyAttributeIdentity>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WrittenAttributeMember {
    name: String,
    pub(crate) value: (usize, usize),
    pub(crate) string: Option<(usize, usize)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct MethodInput {
    name: String,
    span: CSharpSourceSpan,
    attributes: Vec<AttributeInput>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Scope {
    namespace_path: Vec<String>,
    containing_type_path: Vec<String>,
    ordinary_imports: Vec<Vec<String>>,
    aliases: CSharpAliasContext,
}

#[cfg(feature = "dotnet")]
#[path = "compilation/direct_bases.rs"]
mod direct_bases;
#[cfg(feature = "dotnet")]
pub(crate) use direct_bases::{DirectBaseObservation, resolve_compilation_class_ancestry};

pub(crate) fn collect_compilation_unit(
    captures: &[CapEntry],
    file: &str,
    instructions: &[crate::ir::opcodes::CoreOp],
    declarations: &CSharpDeclarationInputs,
) -> CSharpCompilationUnit {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|counts| counts.csharp_compilation_unit_collections += 1);
    class_inputs(captures, file, instructions, declarations)
}

#[cfg(test)]
pub(crate) fn resolve_compilation_units(
    units: &[CSharpCompilationUnit],
    known_external: &[CSharpTypeIdentity],
) -> Vec<CSharpResolvedClass> {
    resolve_compilation_units_for_properties(units, known_external, |_| PropertyDemand::All)
}

#[cfg(test)]
pub(crate) fn resolve_compilation_units_for_properties<'a>(
    units: &[CSharpCompilationUnit],
    known_external: &[CSharpTypeIdentity],
    property_demand: impl Fn(&str) -> PropertyDemand<'a>,
) -> Vec<CSharpResolvedClass> {
    let parts = units
        .iter()
        .flat_map(|unit| unit.declaration_parts().cloned());
    let index = CSharpSourceSymbolIndex::build(parts);
    resolve_indexed_units(units, known_external, &index, property_demand, |_, _| {})
}

fn resolve_indexed_units<'a>(
    units: &[CSharpCompilationUnit],
    known_external: &[CSharpTypeIdentity],
    index: &CSharpSourceSymbolIndex,
    property_demand: impl Fn(&str) -> PropertyDemand<'a>,
    mut observe_properties: impl FnMut(&ClassInput, &[ResolvedProperty]),
) -> Vec<CSharpResolvedClass> {
    let mut inputs = std::collections::HashMap::new();
    for input in units.iter().flat_map(|unit| &unit.classes) {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|work| work.csharp_part_index_entries += 1);
        inputs
            .entry((input.part.file.as_str(), input.part.span))
            .or_insert(input);
    }
    let input_for = |part: &CSharpDeclarationPart| {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|work| work.csharp_part_index_probes += 1);
        inputs.get(&(part.file.as_str(), part.span)).copied()
    };
    let mut graph = CSharpInheritanceGraph::default();

    for symbol in index.resolved_symbols() {
        let Some(written) = symbol.base_reference.as_deref() else {
            continue;
        };
        let Some(part) = symbol.parts.iter().find(|part| {
            part.base_references
                .iter()
                .any(|base| base.trim() == written)
        }) else {
            continue;
        };
        let Some(input) = input_for(part) else {
            continue;
        };
        let mut resolved = resolve_direct_base(written, &input.scope, known_external, index);
        if let CSharpResolution::Resolved { evidence, .. } = &mut resolved {
            evidence.insert(
                0,
                CSharpResolutionEvidence {
                    file: part.file.clone(),
                    span: part.span,
                },
            );
        }
        graph.arcs.push(CSharpInheritanceArc {
            source: source_identity(symbol),
            resolved_base: resolved,
        });
    }

    index
        .resolved_symbols()
        .filter(|symbol| symbol.kind == super::CSharpDeclarationKind::Class)
        .map(|symbol| {
            let mut class = CSharpResolvedClass {
                owner: symbol.key.name.clone(),
                files: symbol.parts.iter().map(|part| part.file.clone()).collect(),
                raw_parts: Vec::new(),
                method_ids: Vec::new(),
                methods: Vec::new(),
                attributes: Vec::new(),
                properties: Vec::new(),
                ancestry: resolve_type_ancestry(&source_identity(symbol), &graph),
            };
            for input in symbol.parts.iter().filter_map(&input_for) {
                let part = &input.part;
                let demand = property_demand(&part.file);
                class.raw_parts.push(CSharpClassPart {
                    file: part.file.clone(),
                    span: part.span,
                    source: input.raw_class.clone(),
                    non_class_members: input.non_class_members.clone(),
                    #[cfg(any(test, feature = "dotnet"))]
                    written_fields: input.properties.written_fields(demand),
                });
                class
                    .method_ids
                    .push((part.file.clone(), input.method_ids.clone()));
                resolve_members(input, known_external, index, &mut class);
                let properties = property_inputs::resolve(input, known_external, index, demand);
                observe_properties(input, &properties);
                class.properties.extend(properties);
            }
            class
        })
        .collect()
}

fn scoped_attribute_resolution(
    written: &str,
    scope: &Scope,
    known_external: &[CSharpTypeIdentity],
    index: &CSharpSourceSymbolIndex,
) -> CSharpResolution<CSharpTypeIdentity> {
    resolve_attribute_type_reference(
        written,
        &CSharpOrdinaryImportContext {
            namespace_path: scope.namespace_path.clone(),
            containing_type_path: scope.containing_type_path.clone(),
            ordinary_imports: scope.ordinary_imports.clone(),
        },
        &scope.aliases,
        known_external,
        index,
    )
}

fn with_attribute_evidence(
    mut resolution: CSharpResolution<CSharpTypeIdentity>,
    file: &str,
    span: CSharpSourceSpan,
) -> CSharpResolution<CSharpTypeIdentity> {
    if let CSharpResolution::Resolved { evidence, .. } = &mut resolution {
        evidence.insert(
            0,
            CSharpResolutionEvidence {
                file: file.to_string(),
                span,
            },
        );
    }
    resolution
}

fn resolve_direct_base(
    written: &str,
    scope: &Scope,
    known_external: &[CSharpTypeIdentity],
    index: &CSharpSourceSymbolIndex,
) -> CSharpResolution<CSharpTypeIdentity> {
    let type_head = written.split('<').next().unwrap_or_default().trim();
    let head = type_head.split('.').next().unwrap_or_default().trim();
    if scope
        .aliases
        .directives
        .iter()
        .any(|directive| directive.alias == head)
    {
        return resolve_alias_type_reference(written, &scope.aliases, known_external, index);
    }
    if type_head.starts_with("global::") || type_head.contains('.') {
        return resolve_explicit_type_reference(written, known_external, index);
    }
    resolve_ordinary_import_type_reference(
        written,
        &CSharpOrdinaryImportContext {
            namespace_path: scope.namespace_path.clone(),
            containing_type_path: scope.containing_type_path.clone(),
            ordinary_imports: scope.ordinary_imports.clone(),
        },
        known_external,
        index,
    )
}

mod other_types;

fn class_inputs(
    captures: &[CapEntry],
    file: &str,
    instructions: &[crate::ir::opcodes::CoreOp],
    declarations: &CSharpDeclarationInputs,
) -> CSharpCompilationUnit {
    let attributes = index_attribute_captures(captures, &declarations.property_captures, declarations);
    let mut methods = index_methods(captures, declarations, &attributes);
    let mut nesting = index_class_nesting(captures);
    let namespaces = collect_namespaces(captures);
    let imports = collect_imports(captures, &namespaces, file);
    let mut properties = property_inputs::collect(&declarations.property_captures, &attributes, declarations);
    use crate::ir::opcodes::CoreOp;
    let mut available_classes = HashMap::<&str, VecDeque<&str>>::new();
    let mut methods_by_owner = HashMap::<&str, Vec<&str>>::new();
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|counts| {
        counts.csharp_compilation_unit_opcode_visits += instructions.len();
    });
    for instruction in instructions {
        match instruction {
            CoreOp::DefClass(id, name) => available_classes.entry(name).or_default().push_back(id),
            CoreOp::DefMethod(owner, id, _) => methods_by_owner.entry(owner).or_default().push(id),
            _ => {}
        }
    }
    let other_types = other_types::collect(captures, file, declarations, &nesting, &namespaces);
    let classes = captures
        .iter()
        .filter(|capture| capture.name == "class.root")
        .filter_map(|owner| {
            let name = (!owner.text.is_empty()).then(|| owner.text.clone())?;
            let span = span(owner);
            let class_nesting = nesting.remove(&span).unwrap_or_default();
            let scope = scope_for(span, class_nesting.parents, &namespaces, &imports);
            let generic_arity = declarations
                .type_arities
                .get(&(owner.start_byte, owner.end_byte))
                .copied()
                .unwrap_or(0);
            let written_bases: Vec<_> = class_nesting.bases.into_iter()
                .map(|base| (span(base), base.raw_text.trim().to_owned())).collect();
            let base_references = written_bases.first().map(|(_, written)| written.clone()).into_iter().collect();
            let part = CSharpDeclarationPart {
                key: CSharpSymbolKey {
                    namespace_path: scope.namespace_path.clone(),
                    containing_type_path: scope.containing_type_path.clone(),
                    name,
                    generic_arity,
                },
                kind: super::CSharpDeclarationKind::Class,
                is_partial: declaration_is_partial(&owner.raw_text),
                file: file.to_string(),
                span,
                base_references,
            };
            let method_ids = available_classes.get_mut(part.key.name.as_str())
                .and_then(VecDeque::pop_front)
                .and_then(|id| methods_by_owner.get(id))
                .into_iter().flatten().map(|id| (*id).to_owned()).collect();
            let methods = methods.remove(&(span.start_byte, span.end_byte)).unwrap_or_default();
            Some(ClassInput {
                scope,
                part,
                raw_class: owner.raw_text.clone(),
                non_class_members: class_nesting.non_class_members,
                written_bases,
                method_ids,
                methods,
                attributes: direct_attributes(&attributes, (owner.start_byte, owner.end_byte), declarations, "csharp.class_attribute", &declarations.type_targeted_attributes),
                properties: properties.remove(&(span.start_byte, span.end_byte)).unwrap_or_default(),
            })
        })
        .collect();
    CSharpCompilationUnit { classes, other_types }
}

fn scope_for(
    owner: CSharpSourceSpan,
    containing_type_path: Vec<String>,
    namespaces: &[NamespaceInput<'_>],
    imports: &[ScopedImport],
) -> Scope {
    let namespace_path = namespaces.iter()
        .filter(|namespace| contains_span(namespace.root, owner)
            || (namespace.file_scoped && namespace.root.start_byte <= owner.start_byte))
        .flat_map(|namespace| namespace.path.iter().cloned())
        .collect();
    let mut ordinary_imports = Vec::new();
    let mut directives = Vec::new();
    for import in imports.iter().filter(|import| import.enclosing.is_none_or(|scope| {
        scope.start_byte <= owner.start_byte && owner.end_byte <= scope.end_byte
    })) {
        ordinary_imports.extend(import.ordinary.iter().cloned());
        directives.extend(import.alias.iter().cloned());
    }
    Scope {
        namespace_path,
        containing_type_path,
        ordinary_imports,
        aliases: CSharpAliasContext { directives },
    }
}

struct NamespaceInput<'a> {
    root: &'a CapEntry,
    path: Vec<String>,
    file_scoped: bool,
}

fn collect_namespaces(captures: &[CapEntry]) -> Vec<NamespaceInput<'_>> {
    let mut roots = captures
        .iter()
        .filter(|capture| capture.name == "csharp.namespace_root")
        .collect::<Vec<_>>();
    roots.sort_by_key(|capture| capture.start_byte);
    let mut names: Vec<_> = captures.iter()
        .filter(|capture| capture.name == "csharp.namespace_name").collect();
    names.sort_by_key(|name| name.start_byte);
    roots.into_iter().map(|root| {
        let offset = names.partition_point(|name| name.start_byte < root.start_byte);
        let path = names[offset..].iter()
            .take_while(|name| name.start_byte < root.end_byte)
            .find(|name| contains(root, name))
            .map(|name| name.raw_text.trim().split('.').map(str::to_owned).collect())
            .unwrap_or_default();
        NamespaceInput { root, path, file_scoped: is_file_scoped_namespace(root) }
    }).collect()
}

fn contains_span(capture: &CapEntry, owner: CSharpSourceSpan) -> bool {
    capture.start_byte <= owner.start_byte && owner.end_byte <= capture.end_byte
}

fn is_file_scoped_namespace(capture: &CapEntry) -> bool {
    capture
        .raw_text
        .split_once(';')
        .is_some_and(|(declaration, _)| {
            declaration.trim_start().starts_with("namespace ") && !declaration.contains('{')
        })
}

#[derive(Default)]
struct ClassNesting<'a> {
    parents: Vec<String>,
    bases: Vec<&'a CapEntry>,
    non_class_members: Vec<CSharpSourceSpan>,
}

fn index_class_nesting(captures: &[CapEntry]) -> HashMap<CSharpSourceSpan, ClassNesting<'_>> {
    let mut roots: Vec<_> = captures.iter()
        .filter(|capture| matches!(capture.name.as_str(),
            "class.root" | "csharp.base_type" | "struct.root" | "record.root" | "interface.root" | "enum.root"))
        .collect();
    roots.sort_by_key(|capture| (capture.start_byte, std::cmp::Reverse(capture.end_byte)));
    let mut owners: Vec<&CapEntry> = Vec::new();
    let mut nesting = HashMap::<_, ClassNesting<'_>>::new();
    for capture in roots {
        while owners.last().is_some_and(|owner| !contains(owner, capture)) {
            owners.pop();
        }
        if capture.name == "csharp.base_type" {
            if let Some(owner) = owners.last().filter(|owner| owner.name == "class.root") {
                let bases = &mut nesting.entry(span(owner)).or_default().bases;
                if bases.last().is_none_or(|base| span(base) != span(capture)) {
                    bases.push(capture);
                }
            }
        } else if capture.name == "class.root" {
            nesting.entry(span(capture)).or_default().parents = owners.iter()
                .filter(|owner| owner.start_byte < capture.start_byte && capture.end_byte < owner.end_byte)
                .map(|owner| owner.text.clone())
                .collect();
            owners.push(capture);
        } else {
            if let Some(owner) = owners.last().filter(|owner| owner.name == "class.root") {
                nesting.entry(span(owner)).or_default().non_class_members.push(span(capture));
            }
            nesting.entry(span(capture)).or_default().parents = owners.iter()
                .filter(|owner| span(owner) != span(capture))
                .map(|owner| owner.text.clone()).collect();
            owners.push(capture);
        }
    }
    nesting
}

struct ScopedImport {
    enclosing: Option<CSharpSourceSpan>,
    ordinary: Option<Vec<String>>,
    alias: Option<CSharpAliasDirective>,
}

fn collect_imports(captures: &[CapEntry], namespaces: &[NamespaceInput<'_>], file: &str) -> Vec<ScopedImport> {
    captures.iter().filter(|capture| capture.name == "import.root").map(|import| {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|counts| counts.csharp_import_collections += 1);
        let mut depth = 0;
        let enclosing = namespaces.iter().map(|namespace| namespace.root)
            .filter(|scope| contains(scope, import))
            .inspect(|_| depth += 1)
            .min_by_key(|scope| scope.end_byte - scope.start_byte)
            .map(span);
        ScopedImport {
            enclosing,
            ordinary: parse_ordinary_import(&import.raw_text),
            alias: parse_alias(import, depth, file),
        }
    }).collect()
}

fn parse_ordinary_import(written: &str) -> Option<Vec<String>> {
    let written = written.trim();
    let rest = written
        .strip_prefix("global ")
        .unwrap_or(written)
        .strip_prefix("using ")?;
    let target = rest.trim_end_matches(';').trim();
    (!target.contains('=') && !target.starts_with("static "))
        .then(|| target.split('.').map(str::to_string).collect())
}

fn parse_alias(
    capture: &CapEntry,
    scope_depth: usize,
    file: &str,
) -> Option<CSharpAliasDirective> {
    let written = capture.raw_text.trim();
    let rest = written
        .strip_prefix("global ")
        .unwrap_or(written)
        .strip_prefix("using ")?
        .trim_end_matches(';');
    let (alias, target) = rest.split_once('=')?;
    Some(CSharpAliasDirective {
        alias: alias.trim().to_string(),
        target: target.trim().to_string(),
        scope_depth,
        file: file.to_string(),
        span: span(capture),
    })
}

fn declaration_is_partial(raw: &str) -> bool {
    raw.split_once("class")
        .is_some_and(|(prefix, _)| prefix.split_whitespace().any(|word| word == "partial"))
}

fn contains(owner: &CapEntry, nested: &CapEntry) -> bool {
    owner.start_byte <= nested.start_byte && nested.end_byte <= owner.end_byte
}

fn span(capture: &CapEntry) -> CSharpSourceSpan {
    CSharpSourceSpan {
        start_byte: capture.start_byte,
        end_byte: capture.end_byte,
    }
}
