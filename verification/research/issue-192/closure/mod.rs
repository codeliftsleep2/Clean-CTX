use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};

type Span = (usize, usize);

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct Identity {
    source: String,
    revision: String,
    name: String,
    kind: String,
    span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
enum Value {
    Text(String),
    Bool(bool),
    Reference(Identity),
    Object(Vec<(String, Written)>),
    Unresolved,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct Written {
    span: Span,
    value: Value,
}

struct Initializer {
    owner: Identity,
    member: Identity,
    span: Span,
    owner_selector: String,
    target: String,
    form: String,
    args: Vec<Written>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
#[serde(rename_all = "snake_case")]
enum Demand { MetadataImports }

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    id: String,
    revision: u32,
    package: String,
    demands: BTreeSet<Demand>,
    rules: Vec<Rule>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    target: String,
    form: String,
    owner: String,
    min: usize,
    max: usize,
    projections: Vec<Projection>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Projection {
    relation: String,
    name: Option<Name>,
    fields: Vec<Field>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Name {
    argument: usize,
    property: String,
    suffix: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Field {
    label: String,
    argument: usize,
    property: Option<String>,
}

struct Plan {
    profiles: Vec<Profile>,
    index: HashMap<(String, String), (usize, usize)>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct Row {
    relation: String,
    owner: Identity,
    member: Identity,
    initializer: Span,
    form: String,
    name: Option<String>,
    fields: Vec<(String, Written)>,
}

#[derive(Debug, PartialEq, Eq)]
struct Receipt {
    profile: String,
    revision: u32,
    row: Row,
}

impl Plan {
    fn compile(profiles: Vec<Profile>) -> Result<Self, &'static str> {
        let mut index = HashMap::new();
        let mut profile_ids = BTreeSet::new();
        for (p, profile) in profiles.iter().enumerate() {
            if profile.id.is_empty() || profile.package.is_empty() || profile.revision == 0
                || !profile_ids.insert(&profile.id)
            {
                return Err("invalid profile identity");
            }
            for (r, rule) in profile.rules.iter().enumerate() {
                if rule.min > rule.max || rule.max > 8 || rule.projections.is_empty()
                    || rule.owner.is_empty() || rule.form.is_empty()
                    || !rule.target.starts_with(&format!("{}#", profile.package))
                    || rule.projections.iter().any(|projection| {
                        projection.relation.is_empty()
                            || projection.name.as_ref().is_some_and(|name| name.argument >= rule.max || name.property.is_empty())
                            || projection.fields.iter().any(|field| field.argument >= rule.max || field.label.is_empty())
                    })
                    || index.insert((rule.target.clone(), rule.form.clone()), (p, r)).is_some()
                {
                    return Err("invalid or competing projection rule");
                }
            }
        }
        Ok(Self { profiles, index })
    }

    fn demands(&self, packages: &BTreeSet<String>) -> BTreeSet<Demand> {
        self.profiles.iter().filter(|profile| packages.contains(&profile.package))
            .flat_map(|profile| profile.demands.iter().copied()).collect()
    }

    fn evaluate(
        &self, evidence: &[Initializer], packages: &BTreeSet<String>, retained: &BTreeSet<Demand>,
    ) -> Result<Vec<Receipt>, &'static str> {
        if !self.demands(packages).is_subset(retained) {
            return Err("insufficient retained evidence");
        }
        let mut rows = Vec::new();
        for site in evidence {
            let Some(&(p, r)) = self.index.get(&(site.target.clone(), site.form.clone())) else { continue };
            let profile = &self.profiles[p];
            let rule = &profile.rules[r];
            if !packages.contains(&profile.package) || site.owner_selector != rule.owner {
                continue;
            }
            for projection in &rule.projections {
                if projection.name.is_none() && !(rule.min..=rule.max).contains(&site.args.len()) {
                    continue;
                }
                let name = projection.name.as_ref().and_then(|name| {
                    if !(rule.min..=rule.max).contains(&site.args.len()) {
                        return None;
                    }
                    match select(&site.args, name.argument, Some(&name.property)) {
                        None => Some(format!("{}{}", site.member.name, name.suffix)),
                        Some(Written { value: Value::Text(value), .. }) if !value.is_empty() =>
                            Some(format!("{value}{}", name.suffix)),
                        _ => None,
                    }
                });
                let fields = projection.fields.iter().filter_map(|field| {
                    select(&site.args, field.argument, field.property.as_deref())
                        .map(|written| (field.label.clone(), written))
                }).collect();
                rows.push(Receipt { profile: profile.id.clone(), revision: profile.revision, row: Row {
                    relation: projection.relation.clone(), owner: site.owner.clone(),
                    member: site.member.clone(), initializer: site.span, form: site.form.clone(),
                    name, fields,
                }});
            }
        }
        Ok(rows)
    }
}

fn select(arguments: &[Written], index: usize, key: Option<&str>) -> Option<Written> {
    let argument = arguments.get(index)?;
    let Some(key) = key else { return Some(argument.clone()) };
    let unresolved = || Written { span: argument.span, value: Value::Unresolved };
    let Value::Object(properties) = &argument.value else { return Some(unresolved()) };
    let mut values = properties.iter().filter(|(property, _)| property == key);
    let (_, value) = values.next()?;
    if values.next().is_some() { Some(unresolved()) } else { Some(value.clone()) }
}

mod allocation;
mod angular;
mod run;

#[test]
fn issue_192_native_closure() {
    run::run();
}
