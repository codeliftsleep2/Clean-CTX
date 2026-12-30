//! Owner-specific visibility over already admitted native declaration facets.
use super::canonical;
use crate::angular_meta::{class_role_authority as roles, decorators::ClassKind};
use crate::ir::typescript_resolution::declaration_facets::{ExpressionFacet, ExpressionValue};
use crate::ir::typescript_resolution::{DeclarationId, Resolution, TypeScriptAuthority};
use crate::semantic_intelligence::{
    Refusal,
    typescript::{declared_initializer, proves_reference, proves_structure, select_fields},
};
use std::collections::{BTreeMap, BTreeSet};

type MetadataFields<'a> = (&'a DeclarationId, [Result<&'a ExpressionFacet, Refusal>; 3]);

enum MetadataSlot {
    Declarations,
    Imports,
    Exports,
}

pub(crate) struct Visibility<'a> {
    pub declarations: BTreeSet<DeclarationId>,
    pub complete: bool,
    authority: &'a TypeScriptAuthority,
    roles: roles::RoleEvidence<'a>,
}

impl<'a> Visibility<'a> {
    pub(crate) fn new(authority: &'a TypeScriptAuthority) -> Self {
        Self {
            declarations: BTreeSet::new(),
            complete: true,
            authority,
            roles: roles::RoleEvidence::new(authority),
        }
    }

    pub(crate) fn component_standalone(&mut self, id: &DeclarationId) -> Option<bool> {
        if self.roles.declaration(id) != Some(ClassKind::Component) {
            return None;
        }
        self.roles.standalone(id)
    }

    pub(crate) fn derive(
        mut self,
        root: &DeclarationId,
        module: bool,
        admits: impl Fn(&DeclarationId) -> bool,
        mut metadata_current: impl FnMut(&DeclarationId, &ExpressionFacet) -> bool,
    ) -> Self {
        let mut objects = BTreeMap::new();
        if module {
            let declarations = self.field(root, MetadataSlot::Declarations, &mut objects, &mut metadata_current);
            for id in declarations {
                if self.roles.standalone(&id) == Some(false) {
                    self.declarations.insert(id);
                } else {
                    self.complete = false;
                }
            }
        } else {
            self.declarations.insert(root.clone());
        }
        let mut pending = Vec::new();
        for id in self.field(root, MetadataSlot::Imports, &mut objects, &mut metadata_current) {
            if self.roles.declaration(&id) == Some(ClassKind::Module) {
                pending.push((id, false));
            } else if self.roles.standalone(&id) == Some(true) {
                self.declarations.insert(id);
            } else {
                self.complete = false;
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
                self.complete = false;
                continue;
            }
            pending.push((module.clone(), true));
            if !admits(&module) {
                self.complete = false;
                continue;
            }
            let exports = self.field(&module, MetadataSlot::Exports, &mut objects, &mut metadata_current);
            let mut declarations = None;
            let mut imports = None;
            for id in exports {
                if self.roles.declaration(&id) == Some(ClassKind::Module) {
                    pending.push((id, false));
                    continue;
                }
                let eligible = match self.roles.standalone(&id) {
                    Some(true) => imports
                        .get_or_insert_with(|| {
                            self.field(&module, MetadataSlot::Imports, &mut objects, &mut metadata_current)
                        })
                        .contains(&id),
                    Some(false) => declarations
                        .get_or_insert_with(|| {
                            self.field(&module, MetadataSlot::Declarations, &mut objects, &mut metadata_current)
                        })
                        .contains(&id),
                    None => false,
                };
                if eligible {
                    self.declarations.insert(id);
                } else {
                    self.complete = false;
                }
            }
        }
        self
    }

    pub(crate) fn metadata(&mut self, id: &DeclarationId) -> Option<(ClassKind, &'a ExpressionFacet)> {
        let facet = self.authority.declaration_facet(id)?;
        let (decorator, kind) = self.roles.select(facet).ok().flatten()?;
        let [argument] = decorator.arguments.as_slice() else {
            return None;
        };
        Some((kind, argument))
    }

    fn facet(
        &self,
        id: &DeclarationId,
    ) -> Option<&'a crate::ir::typescript_resolution::declaration_facets::DeclarationFacet> {
        self.authority.declaration_facet(id)
    }

    fn field(
        &mut self,
        owner: &DeclarationId,
        slot: MetadataSlot,
        objects: &mut BTreeMap<DeclarationId, Option<MetadataFields<'a>>>,
        metadata_current: &mut impl FnMut(&DeclarationId, &ExpressionFacet) -> bool,
    ) -> BTreeSet<DeclarationId> {
        let mut leaves = BTreeSet::new();
        let fields = objects.entry(owner.clone()).or_insert_with(|| {
            let (_, argument) = self.metadata(owner)?;
            if !metadata_current(owner, argument) {
                return None;
            }
            let (origin, fields) = canonical::object_with_origin(self.authority, owner, argument)?;
            let recipe = super::metadata_fields();
            let (slots, opaque_field) =
                select_fields(fields, [recipe.declarations, recipe.imports, recipe.exports]);
            (!opaque_field).then_some((origin, slots))
        });
        let Some((origin, fields)) = *fields else {
            self.complete = false;
            return leaves;
        };
        let value = match fields[slot as usize] {
            Ok(value) => value,
            Err(Refusal::MissingProof) => return leaves,
            Err(_) => {
                self.complete = false;
                return leaves;
            }
        };
        let mut pending = vec![(origin, value, None, true)];
        let mut active = BTreeSet::new();
        let mut done = BTreeSet::new();
        let mut complete = true;
        while let Some((origin, value, exit, array_required)) = pending.pop() {
            if let Some(id) = exit {
                active.remove(&(id, array_required));
                done.insert((id, array_required));
                continue;
            }
            match &value.value {
                ExpressionValue::Array(items) if proves_structure(self.authority, origin, value) => {
                    pending.extend(items.iter().map(|item| (origin, item, None, false)))
                }
                ExpressionValue::Spread(inner)
                    if !array_required && proves_structure(self.authority, origin, value) =>
                {
                    pending.push((origin, inner, None, true))
                }
                ExpressionValue::Reference(Resolution::Resolved(id))
                    if proves_reference(self.authority, origin, value, id) =>
                {
                    if self.facet(id).is_some_and(|facet| facet.initializer.is_some()) {
                        if done.contains(&(id, array_required)) {
                            continue;
                        }
                        let Some(initializer) = declared_initializer(self.authority, id) else {
                            complete = false;
                            continue;
                        };
                        if !active.insert((id, array_required)) {
                            complete = false;
                            continue;
                        }
                        pending.push((origin, value, Some(id), array_required));
                        pending.push((id, initializer, None, array_required));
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
