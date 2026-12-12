//! Evaluated MSBuild source membership and reference metadata.
//! Reference-pack and package versions describe compile inputs.
use serde::Deserialize;
use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
};

#[cfg(test)]
#[path = "../../tests/ir/csharp_evaluated_references.rs"]
mod tests;

pub(crate) struct EvaluatedReferences {
    project: Option<PathBuf>,
    compilation_output: Option<PathBuf>,
    target_framework: String,
    configuration: Option<String>,
    runtime_identifier: Option<String>,
    sources: BTreeSet<String>,
    references: HashMap<String, Option<Reference>>,
}

pub(crate) struct Reference {
    pub(crate) assembly: PathBuf,
    pub(crate) owner: ReferenceOwner,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ReferenceOwner {
    Package {
        id: String,
        resolved_version: String,
    },
    FrameworkPack {
        framework: String,
        pack: String,
        pack_version: String,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Evaluation {
    properties: Properties,
    items: Items,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Properties {
    target_framework: String,
    #[serde(rename = "MSBuildProjectFullPath")]
    project: Option<PathBuf>,
    target_path: Option<PathBuf>,
    configuration: Option<String>,
    runtime_identifier: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Items {
    compile: Vec<Source>,
    reference_path: Vec<ReferenceItem>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Source {
    full_path: PathBuf,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ReferenceItem {
    full_path: PathBuf,
    #[serde(default)]
    framework_reference_name: String,
    #[serde(default)]
    framework_reference_version: String,
    #[serde(default)]
    nu_get_package_id: String,
    #[serde(default)]
    nu_get_package_version: String,
}

impl EvaluatedReferences {
    pub(crate) fn decode(bytes: &[u8]) -> Option<Self> {
        let Evaluation { properties, items } = serde_json::from_slice(bytes).ok()?;
        if properties.target_framework.trim().is_empty() {
            return None;
        }
        let project = match properties.project {
            Some(path) if path.is_absolute() => Some(PathBuf::from(
                crate::dictionary::path::canonical_identity_key(path.to_str()?),
            )),
            Some(_) => return None,
            None => None,
        };
        let compilation_output = match properties.target_path {
            Some(path) if path.is_absolute() => Some(path),
            Some(_) => return None,
            None => None,
        };
        let sources = items
            .compile
            .into_iter()
            .map(|item| {
                let path = item.full_path.to_str()?;
                item.full_path
                    .is_absolute()
                    .then(|| crate::dictionary::path::canonical_identity_key(path))
            })
            .collect::<Option<_>>()?;
        let mut references = HashMap::new();
        for item in items.reference_path {
            let assembly = item.full_path;
            if !assembly.is_absolute() {
                return None;
            }
            if assembly
                .extension()
                .and_then(|value| value.to_str())
                .is_none_or(|extension| !extension.eq_ignore_ascii_case("dll"))
            {
                continue;
            }
            let name = assembly.file_stem()?.to_str()?.to_ascii_lowercase();
            let owner = if item.framework_reference_name.is_empty() {
                (!item.nu_get_package_id.is_empty() && !item.nu_get_package_version.is_empty())
                    .then_some(ReferenceOwner::Package {
                        id: item.nu_get_package_id,
                        resolved_version: item.nu_get_package_version,
                    })
            } else {
                (!item.nu_get_package_id.is_empty()
                    && !item.framework_reference_version.is_empty()
                    && item.framework_reference_version == item.nu_get_package_version)
                    .then_some(ReferenceOwner::FrameworkPack {
                        framework: item.framework_reference_name,
                        pack: item.nu_get_package_id,
                        pack_version: item.framework_reference_version,
                    })
            };
            references
                .entry(name)
                .and_modify(|reference| *reference = None)
                .or_insert_with(|| owner.map(|owner| Reference { assembly, owner }));
        }
        Some(Self {
            project,
            compilation_output,
            target_framework: properties.target_framework,
            configuration: properties.configuration.filter(|value| !value.is_empty()),
            runtime_identifier: properties
                .runtime_identifier
                .filter(|value| !value.is_empty()),
            sources,
            references,
        })
    }

    pub(crate) fn compilation_output(&self) -> Option<&Path> {
        self.compilation_output.as_deref()
    }

    pub(crate) fn project_sources(
        &self,
        bound_project: &Path,
        destination: &str,
    ) -> Option<ProjectSources<'_>> {
        let project = self.project.as_deref()?;
        (project == bound_project && self.sources.contains(destination)).then_some(ProjectSources {
            project,
            target: EvaluatedTarget {
                framework: &self.target_framework,
                configuration: self.configuration.as_deref(),
                runtime_identifier: self.runtime_identifier.as_deref(),
            },
            sources: &self.sources,
        })
    }

    pub(crate) fn reference(
        &self,
        source_owner: &str,
        assembly_name: &str,
    ) -> Option<(&str, &Reference)> {
        if !self.sources.contains(source_owner) {
            return None;
        }
        let reference = self
            .references
            .get(&assembly_name.to_ascii_lowercase())?
            .as_ref()?;
        Some((&self.target_framework, reference))
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, serde::Serialize)]
pub(crate) struct EvaluatedTarget<'a> {
    pub(crate) framework: &'a str,
    pub(crate) configuration: Option<&'a str>,
    pub(crate) runtime_identifier: Option<&'a str>,
}

#[derive(Clone, Copy)]
pub(crate) struct ProjectSources<'a> {
    pub(crate) project: &'a Path,
    pub(crate) target: EvaluatedTarget<'a>,
    pub(crate) sources: &'a BTreeSet<String>,
}
