//! Decode and validate the enrolled Java compiler and build receipts.
use super::super::reload;
use super::{
    Capture, DependencyReceipt, Enrollment, Member, MethodOwner, Occurrence, TypeOwner,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};

#[cfg(feature = "csharp")]
#[path = "shadow_java_deployment.rs"]
pub(super) mod deployment;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Pin {
    pub(super) path: std::path::PathBuf,
    pub(super) sha256: [u8; 32],
}

#[cfg(feature = "csharp")]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Deployment {
    schema: u32,
    pub(super) service: String,
    target: String,
    compiler_capture_sha256: String,
    pub(super) registrations: Vec<super::http::JvmRegistration>,
    pub(super) inventory: Option<deployment::ServiceInventory>,
    #[serde(default)]
    pub(super) runtime_witnesses: Vec<crate::layers::meta::semantic::SemanticDependency>,
    #[serde(skip)]
    pub(super) by_method: HashMap<(usize, crate::layers::meta::http::Method), Vec<usize>>,
    #[serde(skip)]
    pub(super) witness: Option<crate::layers::meta::semantic::SemanticDependency>,
}

#[cfg(feature = "csharp")]
impl Deployment {
    pub(super) fn is_current(&self) -> bool {
        use crate::layers::meta::semantic::SemanticDependency;
        let Some(witness) = &self.witness else {
            return false;
        };
        SemanticDependency::revisions_current(
            std::iter::once(witness)
                .chain(&self.runtime_witnesses)
                .chain(self.registrations.iter().flat_map(|row| [&row.image, &row.runtime_configuration]))
                .map(|input| (input.file_path.as_str(), input.source_hash.as_deref())),
        )
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EvaluatedTarget {
    pub(super) identity: String,
    pub(super) sources: Vec<crate::layers::meta::semantic::SemanticDependency>,
    #[serde(skip)]
    pub(super) membership_revision: String,
}

impl EvaluatedTarget {
    fn matches(&self, capture: &Capture) -> bool {
        let mut expected: HashMap<_, _> = std::iter::once(&capture.source)
            .chain(
                capture
                    .inputs
                    .iter()
                    .filter(|input| !capture.archives.contains_key(&input.file_path)),
            )
            .map(|input| (input.file_path.as_str(), input.source_hash.as_deref()))
            .collect();
        !self.identity.trim().is_empty()
            && self.sources.iter().all(|input| {
                std::path::Path::new(&input.file_path).is_absolute()
                    && input.source_hash.as_deref().is_some_and(hash_valid)
                    && expected.remove(
                        crate::dictionary::path::canonical_identity_key(&input.file_path).as_str(),
                    ) == Some(input.source_hash.as_deref())
            })
            && expected.is_empty()
    }
}

pub(super) fn decode_text(field: &str) -> Option<String> {
    String::from_utf8(STANDARD.decode(field).ok()?).ok()
}

fn hash_valid(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn descriptor_field(input: &str) -> Option<&str> {
    let field = input.trim_start_matches('[');
    let tail = field.get(1..)?;
    match field.as_bytes()[0] {
        b'B' | b'C' | b'D' | b'F' | b'I' | b'J' | b'S' | b'Z' => Some(tail),
        b'L' => {
            let (name, remaining) = tail.split_once(';')?;
            (!name.contains(['.', '[', '(', ')']) && name.split('/').all(|part| !part.is_empty()))
                .then_some(remaining)
        }
        _ => None,
    }
}

fn descriptor_parameter_matches(mut field: &str, mut erased: &str) -> bool {
    while let Some(element) = field.strip_prefix('[') {
        let Some(erased_element) = erased.strip_suffix("[]") else {
            return false;
        };
        field = element;
        erased = erased_element;
    }
    match field {
        "B" => erased == "byte",
        "C" => erased == "char",
        "D" => erased == "double",
        "F" => erased == "float",
        "I" => erased == "int",
        "J" => erased == "long",
        "S" => erased == "short",
        "Z" => erased == "boolean",
        _ => field
            .strip_prefix('L')
            .and_then(|name| name.strip_suffix(';'))
            .is_some_and(|binary| {
                binary.len() == erased.len()
                    && binary.bytes().zip(erased.bytes()).all(|(left, right)| {
                        left == right || (matches!(left, b'/' | b'$') && right == b'.')
                    })
            }),
    }
}

fn descriptor_valid(descriptor: &str, erased_parameters: &[String]) -> bool {
    let Some((mut parameters, result)) = descriptor
        .strip_prefix('(')
        .and_then(|text| text.split_once(')'))
    else {
        return false;
    };
    for erased in erased_parameters {
        let Some(remaining) = descriptor_field(parameters) else {
            return false;
        };
        if !descriptor_parameter_matches(&parameters[..parameters.len() - remaining.len()], erased) {
            return false;
        }
        parameters = remaining;
    }
    parameters.is_empty() && (result == "V" || descriptor_field(result) == Some(""))
}

fn witness(path: &str, hash: &str) -> Option<crate::layers::meta::semantic::SemanticDependency> {
    let path = decode_text(path)?;
    if !std::path::Path::new(&path).is_absolute() || !hash_valid(hash) {
        return None;
    }
    Some(crate::layers::meta::semantic::SemanticDependency {
        file_path: path,
        source_hash: Some(hash.to_owned()),
    })
}

impl Capture {
    pub(in crate::semantic_intelligence::catalog::shadow) fn owner(&self) -> &str {
        &self.source.file_path
    }

    fn demand_witness_matches(
        &self,
        input: &crate::layers::meta::semantic::SemanticDependency,
    ) -> bool {
        input.source_hash.as_deref() == Some(self.demand_hash.as_str())
            && reload::read_approval_bytes(std::path::Path::new(&input.file_path)).is_some_and(
                |bytes| {
                    if crate::cache::content_hash(&bytes) != self.demand_hash {
                        return false;
                    }
                    let Ok(text) = std::str::from_utf8(&bytes) else {
                        return false;
                    };
                    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
                    let mut names = HashSet::new();
                    normalized
                        .lines()
                        .all(|name| self.demands.contains(name) && names.insert(name))
                        && names.len() == self.demands.len()
                },
            )
    }

    pub(in crate::semantic_intelligence::catalog::shadow) fn load(
        enrolled: Enrollment,
    ) -> Option<Self> {
        let bytes = reload::read_approval_bytes(&enrolled.path)?;
        let digest = Sha256::digest(&bytes);
        if digest[..] != enrolled.sha256 {
            return None;
        }
        let mut capture = Self::decode(std::str::from_utf8(&bytes).ok()?)?;
        let revision = format!("{digest:x}");
        if let Some(pin) = enrolled.resolved_dependencies {
            capture.load_dependencies(pin, &revision);
        }
        #[cfg(feature = "csharp")]
        if let Some(pin) = enrolled.deployment {
            capture.load_deployment(pin, &revision);
        }
        capture
            .inputs
            .push(crate::layers::meta::semantic::SemanticDependency {
                file_path: enrolled.path.to_str()?.to_owned(),
                source_hash: Some(revision),
            });
        Some(capture)
    }

    #[cfg(feature = "csharp")]
    pub(super) fn load_deployment(&mut self, pin: Pin, capture_revision: &str) {
        let Some(bytes) = reload::read_approval_bytes(&pin.path) else {
            return;
        };
        let digest = Sha256::digest(&bytes);
        if digest[..] != pin.sha256 {
            return;
        }
        let Ok(mut deployment) = serde_json::from_slice::<Deployment>(&bytes) else {
            return;
        };
        if deployment.schema != 1
            || deployment.service.trim().is_empty()
            || deployment.compiler_capture_sha256 != capture_revision
            || self.evaluated_target.as_ref().map(|target| target.identity.as_str())
                != Some(deployment.target.as_str())
            || (deployment.registrations.is_empty() && deployment.inventory.is_none())
            || !deployment::matches_capture(self, &deployment.registrations) || !deployment::valid_runtime_witnesses(&deployment.runtime_witnesses)
            || deployment.registrations.iter().any(|registration| {
                [&registration.image, &registration.runtime_configuration]
                    .into_iter()
                    .any(|input| {
                        !std::path::Path::new(&input.file_path).is_absolute()
                            || !input.source_hash.as_deref().is_some_and(hash_valid)
                    })
            })
        {
            return;
        }
        let Some(path) = pin.path.to_str() else {
            return;
        };
        deployment.witness = Some(crate::layers::meta::semantic::SemanticDependency {
            file_path: path.to_owned(),
            source_hash: Some(format!("{digest:x}")),
        });
        for (index, row) in deployment.registrations.iter().enumerate() {
            deployment.by_method.entry((row.declaration.start, row.method)).or_default().push(index);
        }
        self.deployment = Some(deployment);
    }

    pub(super) fn load_dependencies(&mut self, pin: Pin, capture_revision: &str) {
        let Some(bytes) = reload::read_approval_bytes(&pin.path) else {
            return;
        };
        let digest = Sha256::digest(&bytes);
        if digest[..] != pin.sha256 {
            return;
        }
        let Ok(receipt) = serde_json::from_slice::<DependencyReceipt>(&bytes) else {
            return;
        };
        if receipt.schema != 2 || receipt.compiler_capture_sha256 != capture_revision {
            return;
        }
        if receipt.inputs.iter().any(|input| {
            !std::path::Path::new(&input.file_path).is_absolute()
                || !input.source_hash.as_deref().is_some_and(hash_valid)
        }) {
            return;
        }
        let project_file = crate::dictionary::path::canonical_identity_key(&receipt.project_file);
        let project = std::path::Path::new(&project_file);
        let Some(project_root) = project.parent().filter(|_| project.is_absolute()) else {
            return;
        };
        if !receipt.inputs.iter().any(|input| {
            crate::dictionary::path::canonical_identity_key(&input.file_path) == project_file
        }) || !std::path::Path::new(&self.source.file_path).starts_with(project_root)
            || self.inputs.iter().any(|input| {
                !self.archives.contains_key(&input.file_path)
                    && !std::path::Path::new(&input.file_path).starts_with(project_root)
            })
        {
            return;
        }
        let Some(path) = pin.path.to_str() else {
            return;
        };
        let mut indexed = HashMap::new();
        for dependency in receipt.dependencies {
            if dependency.artifact.trim().is_empty()
                || dependency.version.trim().is_empty()
                || self.archives.get(&dependency.archive) != Some(&dependency.sha256)
                || indexed
                    .insert(dependency.archive.clone(), dependency)
                    .is_some()
            {
                return;
            }
        }
        if indexed.len() != self.archives.len() {
            return;
        }
        if !receipt.inputs.iter().any(|input| self.demand_witness_matches(input)) {
            return;
        }
        if let Some(mut target) = receipt.evaluated_target {
            if !target.matches(self) {
                return;
            }
            for source in &mut target.sources {
                source.file_path = crate::dictionary::path::canonical_identity_key(&source.file_path);
            }
            target.sources.sort_unstable_by(|a, b| a.file_path.cmp(&b.file_path));
            let Ok(bytes) = serde_json::to_vec(&target.sources) else { return };
            target.membership_revision = crate::cache::content_hash(&bytes);
            self.evaluated_target = Some(target);
        }
        self.artifacts = indexed;
        self.project_file = Some(project.to_owned());
        self.dependency_witnesses = receipt.inputs;
        self.dependency_witnesses
            .push(crate::layers::meta::semantic::SemanticDependency {
                file_path: path.into(),
                source_hash: Some(format!("{digest:x}")),
            });
    }

    pub(super) fn decode(contents: &str) -> Option<Self> {
        let mut rows = contents
            .lines()
            .map(|line| line.split('\t').collect::<Vec<_>>());
        let header = rows.next()?;
        let [
            "schema",
            schema @ ("5" | "6"),
            compiler,
            release,
            demand_hash,
        ] = header.as_slice()
        else {
            return None;
        };
        let release = release.parse::<u16>().ok()?;
        if decode_text(compiler)?.is_empty() || release == 0 || !hash_valid(demand_hash) {
            return None;
        }
        let source = rows.next()?;
        let ["source", source_path, source_hash] = source.as_slice() else {
            return None;
        };
        let mut source = witness(source_path, source_hash)?;
        source.file_path = crate::dictionary::path::canonical_identity_key(&source.file_path);
        let mut inputs = Vec::new();
        let mut source_paths = HashSet::from([source.file_path.clone()]);
        let mut archives = HashMap::new();
        let mut spans = HashSet::new();
        let mut demands = HashSet::new();
        let mut methods = HashMap::new();
        let mut occurrences = Vec::new();
        for row in rows {
            match row.as_slice() {
                ["demand", name] => {
                    let name = decode_text(name)?;
                    if name.trim().is_empty() || !demands.insert(name) {
                        return None;
                    }
                }
                [kind @ ("peer" | "classpath"), path, hash] => {
                    let mut dependency = witness(path, hash)?;
                    if *kind == "classpath" {
                        if archives
                            .insert(dependency.file_path.clone(), (*hash).to_owned())
                            .is_some()
                        {
                            return None;
                        }
                    } else {
                        dependency.file_path =
                            crate::dictionary::path::canonical_identity_key(&dependency.file_path);
                        if !source_paths.insert(dependency.file_path.clone()) {
                            return None;
                        }
                    }
                    inputs.push(dependency);
                }
                [
                    "annotation",
                    start,
                    end,
                    name,
                    archive,
                    digest,
                    class_digest,
                ] => {
                    let start = start.parse().ok()?;
                    let end = end.parse().ok()?;
                    let name = decode_text(name)?;
                    let archive = decode_text(archive)?;
                    if start >= end
                        || !demands.contains(&name)
                        || !hash_valid(class_digest)
                        || archives.get(&archive).map(String::as_str) != Some(*digest)
                        || !spans.insert(start)
                    {
                        return None;
                    }
                    occurrences.push(Occurrence {
                        span: (start, end),
                        name,
                        archive,
                        class_digest: (*class_digest).to_owned(),
                        type_owner: None,
                        members: HashMap::new(),
                    });
                }
                [
                    "method",
                    annotation_start,
                    start,
                    end,
                    owner,
                    name,
                    hierarchy,
                    parameters @ ..,
                ] => {
                    let annotation_start: usize = annotation_start.parse().ok()?;
                    let start: usize = start.parse().ok()?;
                    let end: usize = end.parse().ok()?;
                    let name = decode_text(name)?;
                    let binary_type = decode_text(owner)?;
                    let direct_type = match *hierarchy {
                        "direct" => true,
                        "inherited" => false,
                        _ => return None,
                    };
                    let parameters = parameters
                        .iter()
                        .map(|item| decode_text(item))
                        .collect::<Option<Vec<_>>>()?;
                    if start > annotation_start
                        || !occurrences.last().is_some_and(|occurrence| {
                            occurrence.span.0 == annotation_start
                                && occurrence.span.1 <= end
                                && occurrence.type_owner.is_none()
                        })
                        || binary_type.is_empty()
                        || name.is_empty()
                        || parameters.iter().any(String::is_empty)
                        || methods
                            .insert(
                                annotation_start,
                                MethodOwner {
                                    start,
                                    end,
                                    binary_type,
                                    name,
                                    direct_type,
                                    parameters,
                                    descriptor: None,
                                },
                            )
                            .is_some()
                    {
                        return None;
                    }
                }
                ["operation", annotation_start, encoded] => {
                    let start = annotation_start.parse().ok()?;
                    let descriptor = decode_text(encoded)?;
                    let method = methods.get_mut(&start)?;
                    if occurrences.last()?.span.0 != start
                        || !descriptor_valid(&descriptor, &method.parameters)
                        || method.descriptor.replace(descriptor).is_some()
                    {
                        return None;
                    }
                }
                ["type", annotation_start, start, end, owner] => {
                    let annotation_start: usize = annotation_start.parse().ok()?;
                    let start: usize = start.parse().ok()?;
                    let end: usize = end.parse().ok()?;
                    let binary_type = decode_text(owner)?;
                    let occurrence = occurrences.last_mut()?;
                    if occurrence.span.0 != annotation_start
                        || start > annotation_start
                        || occurrence.span.1 > end
                        || binary_type.is_empty()
                        || methods.contains_key(&annotation_start)
                        || occurrence
                            .type_owner
                            .replace(TypeOwner {
                                start,
                                end,
                                binary_type,
                            })
                            .is_some()
                    {
                        return None;
                    }
                }
                [
                    "member",
                    annotation_start,
                    name,
                    origin,
                    cardinality,
                    values @ ..,
                ] => {
                    let annotation_start: usize = annotation_start.parse().ok()?;
                    let occurrence = occurrences.last_mut()?;
                    let name = decode_text(name)?;
                    if occurrence.span.0 != annotation_start || name.is_empty() {
                        return None;
                    }
                    let explicit = match *origin {
                        "explicit" => true,
                        "default" => false,
                        _ => return None,
                    };
                    match *cardinality {
                        "scalar" if values.len() == 1 => {}
                        "array" => {}
                        "unprojected" if explicit && values.is_empty() => {}
                        _ => return None,
                    }
                    let values = values
                        .iter()
                        .map(|value| decode_text(value))
                        .collect::<Option<_>>()?;
                    if occurrence
                        .members
                        .insert(name, Member { explicit, values })
                        .is_some()
                    {
                        return None;
                    }
                }
                _ => return None,
            }
        }
        let mut annotation_origins = HashMap::new();
        for occurrence in &occurrences {
            let origin = (
                occurrence.archive.as_str(),
                occurrence.class_digest.as_str(),
            );
            if *annotation_origins
                .entry(occurrence.name.as_str())
                .or_insert(origin)
                != origin
            {
                return None;
            }
        }
        let mut methods_by_span = HashMap::new();
        let mut methods_by_signature = HashMap::new();
        for method in methods.values() {
            if *schema == "6" && method.descriptor.is_none() {
                return None;
            }
            let span = (method.start, method.end);
            let signature = (
                method.binary_type.as_str(),
                method.name.as_str(),
                method.parameters.as_slice(),
            );
            // Several annotations can belong to one Java method. All must
            // agree on its compiler identity and written declaration.
            if *methods_by_span.entry(span).or_insert(method) != method
                || *methods_by_signature.entry(signature).or_insert(span) != span
            {
                return None;
            }
        }
        (!archives.is_empty() && !demands.is_empty()).then_some(Self {
            #[cfg(feature = "csharp")]
            release,
            source,
            demand_hash: (*demand_hash).to_owned(),
            inputs,
            occurrences,
            archives,
            demands,
            methods,
            artifacts: HashMap::new(),
            dependency_witnesses: Vec::new(),
            evaluated_target: None,
            #[cfg(feature = "csharp")]
            deployment: None,
            project_file: None,
        })
    }
}
