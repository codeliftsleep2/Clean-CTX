//! Owner-specific visibility over already admitted native declaration facets.
use super::{canonical, standalone};
use crate::angular_meta::{class_role_authority as roles, decorators::ClassKind};
use crate::ir::typescript_resolution::declaration_facets::{ExpressionFacet, ExpressionValue};
use crate::ir::typescript_resolution::{DeclarationId, Resolution, TypeScriptAuthority};
use crate::semantic_intelligence::{Refusal, typescript::select_field};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) struct Visibility<'a> {
    pub declarations: BTreeSet<DeclarationId>,
    pub complete: bool,
    authority: &'a TypeScriptAuthority,
}

impl<'a> Visibility<'a> {
    pub(crate) fn derive(
        authority: &'a TypeScriptAuthority,
        root: &DeclarationId,
        module: bool,
        admits: impl Fn(&DeclarationId) -> bool,
        mut metadata_current: impl FnMut(&DeclarationId, &ExpressionFacet) -> bool,
    ) -> Self {
        let recipe = super::metadata_fields();
        let mut result = Self {
            declarations: BTreeSet::new(),
            complete: true,
            authority,
        };
        let mut standalone_results = BTreeMap::new();
        let mut standalone = |id: &DeclarationId| {
            *standalone_results
                .entry(id.clone())
                .or_insert_with(|| standalone::eligible(authority, id))
        };
        let mut module_roles = BTreeMap::new();
        let mut is_module = |id: &DeclarationId| {
            *module_roles.entry(id.clone()).or_insert_with(|| {
                roles::declaration_role(authority, id) == Some(ClassKind::Module)
            })
        };
        if module {
            let declarations = result.field(root, recipe.declarations, &mut metadata_current);
            for id in declarations {
                if standalone(&id) == Some(false) {
                    result.declarations.insert(id);
                } else {
                    result.complete = false;
                }
            }
        } else {
            result.declarations.insert(root.clone());
        }
        let mut pending = Vec::new();
        for id in result.field(root, recipe.imports, &mut metadata_current) {
            if is_module(&id) {
                pending.push((id, false));
            } else if standalone(&id) == Some(true) {
                result.declarations.insert(id);
            } else {
                result.complete = false;
            }
        }
        let mut active = BTreeSet::new();
        let mut done = BTreeSet::new();
        while let Some((module, exit)) = pending.pop() {
            if exit {
                active.remove(&module);
                done.insert(module);
                continue;
            }
            if done.contains(&module) {
                continue;
            }
            if !active.insert(module.clone()) {
                result.complete = false;
                continue;
            }
            pending.push((module.clone(), true));
            if !admits(&module) {
                result.complete = false;
                continue;
            }
            let exports = result.field(&module, recipe.exports, &mut metadata_current);
            let mut declarations = None;
            let mut imports = None;
            for id in exports {
                if is_module(&id) {
                    pending.push((id, false));
                    continue;
                }
                let eligible = match standalone(&id) {
                    Some(true) => imports
                        .get_or_insert_with(|| {
                            result.field(&module, recipe.imports, &mut metadata_current)
                        })
                        .contains(&id),
                    Some(false) => declarations
                        .get_or_insert_with(|| {
                            result.field(&module, recipe.declarations, &mut metadata_current)
                        })
                        .contains(&id),
                    None => false,
                };
                if eligible {
                    result.declarations.insert(id);
                } else {
                    result.complete = false;
                }
            }
        }
        result
    }

    pub(crate) fn metadata(&self, id: &DeclarationId) -> Option<(ClassKind, &ExpressionFacet)> {
        let (decorator, kind) = roles::unique_decorator_role(self.authority, self.facet(id)?)?;
        let [argument] = decorator.arguments.as_slice() else {
            return None;
        };
        Some((kind, argument))
    }

    fn facet(
        &self,
        id: &DeclarationId,
    ) -> Option<&crate::ir::typescript_resolution::declaration_facets::DeclarationFacet> {
        self.authority.declaration_facet(id)
    }

    fn field(
        &mut self,
        owner: &DeclarationId,
        key: &str,
        metadata_current: &mut impl FnMut(&DeclarationId, &ExpressionFacet) -> bool,
    ) -> BTreeSet<DeclarationId> {
        let mut leaves = BTreeSet::new();
        let Some(fields) = self
            .metadata(owner)
            .filter(|(_, arg)| metadata_current(owner, arg))
            .and_then(|(_, arg)| canonical::object(self.authority, arg, &mut BTreeSet::new()))
        else {
            self.complete = false;
            return leaves;
        };
        if fields.iter().any(|(name, _)| name.is_empty()) {
            self.complete = false;
            return leaves;
        }
        let value = match select_field(fields, key) {
            Ok(value) => value,
            Err(Refusal::MissingProof) => return leaves,
            Err(_) => {
                self.complete = false;
                return leaves;
            }
        };
        let mut pending = vec![(value, None, true)];
        let mut active = BTreeSet::new();
        let mut done = BTreeSet::new();
        let mut complete = true;
        while let Some((value, exit, array_required)) = pending.pop() {
            if let Some(id) = exit {
                active.remove(&(id, array_required));
                done.insert((id, array_required));
                continue;
            }
            match &value.value {
                ExpressionValue::Array(items) => {
                    pending.extend(items.iter().map(|item| (item, None, false)))
                }
                ExpressionValue::Spread(inner) if !array_required => {
                    pending.push((inner, None, true))
                }
                ExpressionValue::Reference(Resolution::Resolved(id)) => {
                    if let Some(initializer) =
                        self.facet(id).and_then(|facet| facet.initializer.as_ref())
                    {
                        if done.contains(&(id, array_required)) {
                            continue;
                        }
                        if !active.insert((id, array_required)) {
                            complete = false;
                            continue;
                        }
                        pending.push((value, Some(id), array_required));
                        pending.push((initializer, None, array_required));
                    } else if array_required {
                        complete = false;
                    } else {
                        leaves.insert(id.clone());
                    }
                }
                _ => complete = false,
            }
        }
        self.complete &= complete;
        leaves
    }
}

pub(crate) fn standalone_owner(
    authority: &TypeScriptAuthority,
    id: &DeclarationId,
) -> Option<bool> {
    standalone::eligible(authority, id)
}
