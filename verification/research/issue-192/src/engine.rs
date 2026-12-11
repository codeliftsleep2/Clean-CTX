use crate::catalog::{Extract, Form, Matched, Operation, Plan, Relation, Role};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Span(pub usize, pub usize);

impl Span {
    fn contains(self, other: Self) -> bool {
        self.0 <= other.0 && other.0 < other.1 && other.1 <= self.1
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Declaration<'a> {
    pub file: &'a str,
    pub revision: &'a str,
    pub span: Span,
    pub name: &'a str,
}

// This adapter boundary represents evidence after native admission. The standalone
// research driver supplies fixtures. No profile can deserialize or construct it.
#[derive(Clone, Copy)]
pub struct Api<'a> {
    pub package: &'a str,
    pub version: &'a str,
    pub resolved: Declaration<'a>,
    pub public_export: Declaration<'a>,
    pub manifest_witness: &'a str,
    pub current_manifest_witness: &'a str,
    pub form: Form,
    pub written: Span,
}

#[derive(Clone, Copy)]
pub enum Value<'a> {
    String(&'a str),
    Boolean(bool),
    Reference(Declaration<'a>),
    Object(&'a [Property<'a>]),
    Unknown,
}

#[derive(Clone, Copy)]
pub enum Property<'a> {
    Pair(&'a str, Written<'a>),
    Unsupported,
}

#[derive(Clone, Copy)]
pub struct Written<'a>(pub Span, pub Value<'a>);

pub struct Owner<'a> {
    pub declaration: Declaration<'a>,
    pub decorators: &'a [Api<'a>],
}

pub enum Site<'a> {
    Member {
        owner: Declaration<'a>,
        member: Declaration<'a>,
        initializer: Span,
        competing: bool,
        instance: bool,
        conflicting_decorator: bool,
    },
    ObjectMember {
        member: Declaration<'a>,
        argument: usize,
        value: Span,
        competing: bool,
    },
}

pub struct Call<'a> {
    pub api: Api<'a>,
    pub span: Span,
    pub site: Site<'a>,
    pub arguments: &'a [Written<'a>],
    pub unsupported_form: bool,
}

pub struct Snapshot<'a> {
    pub file: &'a str,
    pub revision: &'a str,
    pub current_revision: &'a str,
    pub length: usize,
    pub witnesses_current: bool,
    pub owners: &'a [Owner<'a>],
    pub calls: &'a [Call<'a>],
}

#[derive(Debug, Eq, PartialEq)]
pub struct Provenance<'a> {
    pub profile: &'a str,
    pub revision: u32,
    pub digest: &'a str,
    pub authority: &'a str,
    pub rule: &'a str,
    pub api: Declaration<'a>,
    pub written_api: Span,
    pub manifest_witness: &'a str,
}

#[derive(Debug, Eq, PartialEq)]
pub enum Evidence<'a> {
    String(&'a str, Span),
    Boolean(bool, Span),
    Reference(Declaration<'a>, Span),
    Unresolved(&'static str, Span),
}

#[derive(Debug, Eq, PartialEq)]
pub struct Fact<'a> {
    pub relation: Relation,
    pub owner: Option<Declaration<'a>>,
    pub member: Declaration<'a>,
    pub site: Span,
    pub provenance: Provenance<'a>,
    pub form: Form,
    pub public_name: Option<String>,
    pub locator: Option<Evidence<'a>>,
    pub options: Vec<(&'a str, Evidence<'a>)>,
}

#[derive(Default)]
pub struct Output<'a> {
    pub roles: Vec<(Declaration<'a>, Role, Provenance<'a>)>,
    pub facts: Vec<Fact<'a>>,
    pub dispatches: usize,
}

fn exact<'a>(plan: &'a Plan, api: Api<'a>) -> Option<Matched<'a>> {
    if api.resolved != api.public_export || api.manifest_witness.is_empty()
        || api.manifest_witness != api.current_manifest_witness
    {
        return None;
    }
    plan.find(api.package, api.version, api.resolved.name, api.form)
}

fn provenance<'a>(matched: &Matched<'a>, api: Api<'a>) -> Provenance<'a> {
    Provenance {
        profile: matched.profile,
        revision: matched.revision,
        digest: matched.digest,
        authority: matched.authority,
        rule: &matched.rule.id,
        api: api.resolved,
        written_api: api.written,
        manifest_witness: api.manifest_witness,
    }
}

enum PropertyValue<'a> {
    Absent,
    Unique(Written<'a>),
    Unresolved(&'static str, Span),
}

fn property<'a>(written: Written<'a>, key: &str) -> PropertyValue<'a> {
    let Value::Object(properties) = written.1 else {
        return PropertyValue::Unresolved("unsupported_options", written.0);
    };
    let mut value = None;
    let mut repeated = false;
    for entry in properties {
        match entry {
            Property::Pair(name, candidate) if *name == key => {
                repeated |= value.replace(*candidate).is_some();
            }
            Property::Unsupported => return PropertyValue::Unresolved("unsupported_options", written.0),
            Property::Pair(..) => {}
        }
    }
    if repeated {
        return PropertyValue::Unresolved("duplicate_property", written.0);
    }
    value.map_or(PropertyValue::Absent, PropertyValue::Unique)
}

fn extract(written: Written<'_>, kind: Extract) -> Evidence<'_> {
    match (kind, written.1) {
        (Extract::String, Value::String(value)) => Evidence::String(value, written.0),
        (Extract::Boolean, Value::Boolean(value)) => Evidence::Boolean(value, written.0),
        (Extract::Reference, Value::Reference(value)) => Evidence::Reference(value, written.0),
        _ => Evidence::Unresolved("unsupported_or_unproved_value", written.0),
    }
}

fn alias<'a>(args: &[Written<'a>], index: usize, key: &str) -> Option<Option<&'a str>> {
    if args.len() > index + 1 {
        return None;
    }
    match args.get(index).map(|arg| property(*arg, key)) {
        None | Some(PropertyValue::Absent) => Some(None),
        Some(PropertyValue::Unique(Written(_, Value::String(value)))) if !value.is_empty() => Some(Some(value)),
        _ => None,
    }
}

pub fn evaluate<'a>(plan: &'a Plan, snapshot: &Snapshot<'a>) -> Output<'a> {
    let mut output = Output::default();
    if snapshot.revision != snapshot.current_revision || !snapshot.witnesses_current {
        return output;
    }
    let source = Span(0, snapshot.length);
    let owns = |id: Declaration<'_>| {
        id.file == snapshot.file && id.revision == snapshot.revision && source.contains(id.span)
    };
    let mut roles = HashMap::new();
    for owner in snapshot.owners.iter().filter(|owner| owns(owner.declaration)) {
        let mut candidates = owner.decorators.iter().filter_map(|api| {
            if api.form != Form::Decorator || !source.contains(api.written) {
                return None;
            }
            output.dispatches += 1;
            let matched = exact(plan, *api)?;
            match &matched.rule.operation {
                Operation::Role { role } => Some((*role, provenance(&matched, *api))),
                _ => None,
            }
        });
        let candidate = candidates.next();
        let unique = candidates.next().is_none();
        let admitted = candidate.filter(|_| unique);
        roles.entry(owner.declaration).and_modify(|entry| *entry = None).or_insert(admitted);
    }
    for owner in snapshot.owners {
        if let Some(Some((role, proof))) = roles.remove(&owner.declaration) {
            output.roles.push((owner.declaration, role, proof));
        }
    }
    let admitted: HashMap<_, _> = output.roles.iter().map(|(id, role, _)| (*id, *role)).collect();
    for call in snapshot.calls {
        if call.unsupported_form || call.api.form == Form::Decorator || !source.contains(call.span)
            || !call.span.contains(call.api.written)
            || call.arguments.iter().any(|argument| !call.span.contains(argument.0))
        {
            continue;
        }
        output.dispatches += 1;
        let Some(matched) = exact(plan, call.api) else { continue };
        let fact = |relation, owner, member| Fact {
            relation, owner, member, site: call.span, provenance: provenance(&matched, call.api),
            form: call.api.form, public_name: None, locator: None, options: Vec::new(),
        };
        match (&matched.rule.operation, &call.site) {
            (operation, Site::Member {
                owner, member, initializer, competing: false, instance: true, conflicting_decorator,
            }) if owns(*member) && owner.span.contains(member.span)
                && member.span.contains(*initializer) && *initializer == call.span
                && admitted.get(owner).is_some_and(|role| matched.rule.owners.contains(role)) =>
            {
                match operation {
                    Operation::Bindings { relations, options, alias: key, output_suffix } => {
                        let name = alias(call.arguments, *options, key);
                        for relation in relations {
                            let mut result = fact(*relation, Some(*owner), *member);
                            // Written edge survives independent public-name qualification.
                            result.public_name = name.map(|alias| {
                                let base = alias.unwrap_or(member.name);
                                match (*relation, output_suffix) {
                                    (Relation::HasOutput, Some(suffix)) => format!("{base}{suffix}"),
                                    _ => base.to_owned(),
                                }
                            });
                            if name.is_none() {
                                result.options.push((key, Evidence::Unresolved("alias_unresolved", call.span)));
                            }
                            output.facts.push(result);
                        }
                    }
                    Operation::Query { relation, properties } if !conflicting_decorator => {
                        let (locator, options) = match call.arguments {
                            [locator] => (*locator, None),
                            [locator, options] => (*locator, Some(*options)),
                            _ => continue,
                        };
                        let mut result = fact(*relation, Some(*owner), *member);
                        let kind = if matches!(locator.1, Value::String(_)) {
                            Extract::String
                        } else {
                            Extract::Reference
                        };
                        result.locator = Some(extract(locator, kind));
                        for rule in properties {
                            let evidence = match options.map(|value| property(value, &rule.key)) {
                                None | Some(PropertyValue::Absent) => continue,
                                Some(PropertyValue::Unique(value)) => extract(value, rule.extract),
                                Some(PropertyValue::Unresolved(reason, span)) => Evidence::Unresolved(reason, span),
                            };
                            result.options.push((&rule.key, evidence));
                        }
                        output.facts.push(result);
                    }
                    _ => {}
                }
            }
            (Operation::ObjectReference { property: key },
                Site::ObjectMember { member, argument, value, competing: false })
                if owns(*member) && member.span.contains(*value) =>
            {
                let Some(container) = call.arguments.get(*argument) else { continue };
                if !container.0.contains(member.span) || member.name != key {
                    continue;
                }
                if let PropertyValue::Unique(written) = property(*container, key)
                    && written.0 == *value
                    && let reference @ Evidence::Reference(..) = extract(written, Extract::Reference)
                {
                    let mut result = fact(Relation::ReferencesValue, None, *member);
                    result.locator = Some(reference);
                    output.facts.push(result);
                }
            }
            _ => {}
        }
    }
    output
}
