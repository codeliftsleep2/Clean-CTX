use super::{Authority, Capability, Catalog, Observation, evaluate};
use crate::cache::content_hash;
use crate::ir::{
    compiler::IRCompiler,
    csharp_resolution::{
        CSharpResolution, CSharpResolvedAttribute, CSharpTypeIdentityOrigin,
        resolve_compilation_units,
    },
    csharp_symbols::CSharpDeclarationPart,
    typescript_resolution::{
        DeclarationId, Resolution, TypeScriptAuthority, Witness,
        declaration_facets::DecoratorFacet,
    },
};
use rusqlite::{Connection, params};
use std::{fs, path::Path, time::Instant};

struct TypeScript<'a> {
    file: &'a Path,
    root: &'a Path,
    source: &'a str,
    acquisitions: usize,
}

struct TsProof {
    owner: DeclarationId,
    decorator: DecoratorFacet,
    package_witness: Option<Witness>,
    package_version: Option<String>,
}

impl Authority for TypeScript<'_> {
    type Proof = TsProof;

    fn scope(&self) -> &str { "typescript" }

    fn supports(&self, capability: Capability) -> bool {
        capability == Capability::ExactAttachedMetadata
    }

    fn acquire(&mut self) -> Result<Vec<Observation<TsProof>>, String> {
        self.acquisitions += 1;
        let authority = TypeScriptAuthority::capture(self.file, self.source, &[self.root.into()]);
        if !authority.capture_current || authority.disposition.is_some()
            || authority.source_hash != content_hash(self.source.as_bytes())
            || !authority.witnesses.iter().all(Witness::current)
        {
            return Err("TypeScript acquisition did not establish current evidence".into());
        }
        let mut observations = Vec::new();
        for owner in authority.declaration_facets.iter().filter(|facet| {
            facet.declaration.source == authority.source
                && facet.declaration.source_hash == authority.source_hash
        }) {
            for decorator in &owner.decorators {
                let mut proof = TsProof {
                    owner: owner.declaration.clone(), decorator: decorator.clone(),
                    package_witness: None, package_version: None,
                };
                let mut candidates = authority.package_exports.iter().filter_map(|package| {
                    use crate::ir::typescript_resolution::declaration_facets::ExpressionValue;
                    let ExpressionValue::Reference(Resolution::Resolved(endpoint)) = &decorator.callee.value
                    else { return None };
                    if &package.declaration != endpoint
                        || package.public_export != Resolution::Resolved(endpoint.clone())
                        || !package.version.as_ref().is_some_and(|version| !version.is_empty())
                    {
                        return None;
                    }
                    let witness = authority.witnesses.iter().find(|witness| matches!(
                        witness, Witness::Content { path, hash }
                            if path == &package.manifest && hash == &package.manifest_hash
                    ))?;
                    Some((format!("{}#{}", package.name, endpoint.name), witness, package.version.as_deref()?))
                });
                if let Some((selector, witness, version)) = candidates.next()
                    && candidates.all(|(other, proof, revision)|
                        other == selector && proof == witness && revision == version)
                {
                    // Reference-site and decorator-facet capture can contribute the same proof.
                    proof.package_witness = Some(witness.clone());
                    proof.package_version = Some(version.to_owned());
                    observations.push(Observation::Exact { selector, proof });
                } else {
                    observations.push(Observation::Unresolved(proof));
                }
            }
        }
        Ok(observations)
    }
}

struct CSharp<'a> {
    file: &'a str,
    source: &'a str,
    acquisitions: usize,
}

struct CsProof {
    owner: CSharpDeclarationPart,
    attribute: CSharpResolvedAttribute,
    revision: String,
}

impl Authority for CSharp<'_> {
    type Proof = CsProof;

    fn scope(&self) -> &str { "csharp" }

    fn supports(&self, capability: Capability) -> bool {
        capability == Capability::ExactAttachedMetadata
    }

    fn acquire(&mut self) -> Result<Vec<Observation<CsProof>>, String> {
        self.acquisitions += 1;
        let (language, query) = crate::compression::language::language_for_extension("cs")
            .ok_or("C# language is unavailable")?;
        let mut compiler = IRCompiler::new();
        compiler.add_language_layer(Box::new(crate::ir::layers::csharp::CSharpLayer::new()));
        compiler.compile_focused(
            self.source, "issue-192-csharp", Some(self.file), language, query,
            crate::compression::Fidelity::High, None, None,
        ).map_err(|error| format!("{error:?}"))?;
        let unit = compiler.csharp_compilation_unit.ok_or("missing C# compilation unit")?;
        let units = [unit];
        let parts: Vec<_> = units[0].declaration_parts().collect();
        let revision = content_hash(self.source.as_bytes());
        let mut observations = Vec::new();
        for class in resolve_compilation_units(&units, &[]) {
            for attribute in class.attributes {
                let mut owners = parts.iter().copied().filter(|part| {
                    part.key.name == class.owner && part.file == attribute.file
                        && part.span.start_byte <= attribute.span.start_byte
                        && attribute.span.start_byte < attribute.span.end_byte
                        && attribute.span.end_byte <= part.span.end_byte
                        && !part.is_partial
                });
                let Some(owner) = owners.next() else { continue };
                if owners.next().is_some() {
                    continue;
                }
                let selector = match &attribute.resolution {
                    CSharpResolution::Resolved { identity, evidence, .. }
                        if identity.origin == CSharpTypeIdentityOrigin::AdmittedSource
                            && identity.generic_arity == 0 && evidence.iter().any(|site|
                                site.file == attribute.file && site.span == attribute.span) =>
                    {
                        Some(identity.qualified_name.clone())
                    }
                    _ => None,
                };
                let proof = CsProof { owner: owner.clone(), attribute, revision: revision.clone() };
                if let Some(selector) = selector {
                    observations.push(Observation::Exact { selector, proof });
                } else {
                    observations.push(Observation::Unresolved(proof));
                }
            }
        }
        Ok(observations)
    }
}

pub(super) fn run() {
    const TS: &str = include_str!("typescript.json");
    const CS: &str = include_str!("csharp.json");
    let started = Instant::now();
    let database = Connection::open_in_memory().unwrap();
    database.execute_batch("CREATE TABLE definitions(id TEXT PRIMARY KEY, profile TEXT NOT NULL) STRICT;").unwrap();
    for (id, profile) in [("typescript", TS), ("csharp", CS)] {
        database.execute("INSERT INTO definitions VALUES (?1, ?2)", params![id, profile]).unwrap();
    }
    let started_loading = Instant::now();
    let ts_only = Catalog::load(&database, &[("typescript", TS)]).unwrap();
    let both = Catalog::load(&database, &[("typescript", TS), ("csharp", CS)]).unwrap();
    let load_us = started_loading.elapsed().as_micros();

    let temp = tempfile::tempdir().unwrap();
    crate::tests::angular_authority_fixture::install(temp.path());
    let file = temp.path().join("probe.ts");
    let source = "import {Component as Mark} from '@angular/core'; @Mark({}) export class Panel {}";
    fs::write(&file, source).unwrap();
    let mut ts = TypeScript { file: &file, root: temp.path(), source, acquisitions: 0 };
    let prefix = Instant::now();
    let ts_base = evaluate(&ts_only, &mut ts).unwrap();
    let ts_base_us = prefix.elapsed().as_micros();
    let prefix = Instant::now();
    let ts_extended = evaluate(&both, &mut ts).unwrap();
    let ts_extended_us = prefix.elapsed().as_micros();
    assert_eq!(ts.acquisitions, 2);
    assert_eq!(ts_base.claims.len(), 1, "TypeScript-only unresolved decorators: {:?}",
        ts_base.unresolved.iter().map(|proof| (&proof.owner.name, &proof.decorator.callee.value)).collect::<Vec<_>>());
    assert_eq!(ts_extended.claims.len(), 1);
    let baseline = &ts_base.claims[0].proof;
    let extended = &ts_extended.claims[0].proof;
    assert_eq!(baseline.owner, extended.owner);
    assert_eq!(baseline.package_witness, extended.package_witness);
    assert_eq!(baseline.package_version, extended.package_version);
    assert_eq!(
        (baseline.decorator.start, baseline.decorator.end, &baseline.decorator.callee),
        (extended.decorator.start, extended.decorator.end, &extended.decorator.callee),
    );
    for result in [ts_base, ts_extended] {
        let [claim] = result.claims.as_slice() else { panic!("expected one TypeScript claim") };
        assert_eq!((claim.classification, claim.rule, claim.revision),
            ("angular:Component", "angular.component", 1));
        assert_eq!(claim.proof.owner.name, "Panel");
        assert_eq!(claim.proof.owner.source_hash, content_hash(source.as_bytes()));
        assert!(source[claim.proof.decorator.start..claim.proof.decorator.end].contains("Mark"));
        assert!(claim.proof.package_witness.is_some());
        assert!(result.unsupported.is_empty());
    }
    let oracle = TypeScriptAuthority::capture(&file, source, &[temp.path().into()]);
    let owner = oracle.declaration_facets.iter().find(|facet| facet.declaration.name == "Panel").unwrap();
    assert!(matches!(
        crate::angular_meta::class_role_authority::declaration_role(&oracle, &owner.declaration),
        Some(crate::angular_meta::decorators::ClassKind::Component)
    ));

    let source = concat!(
        "namespace Enterprise { public class StartupAttribute : System.Attribute {} } ",
        "[Enterprise.StartupAttribute] public class Worker {} ",
        "[Missing] public class Unproved {}"
    );
    let mut cs = CSharp { file: "C:/issue-192/Probe.cs", source, acquisitions: 0 };
    assert!(evaluate(&ts_only, &mut cs).unwrap().claims.is_empty());
    assert_eq!(cs.acquisitions, 0);
    let prefix = Instant::now();
    let result = evaluate(&both, &mut cs).unwrap();
    let cs_us = prefix.elapsed().as_micros();
    assert_eq!(cs.acquisitions, 1);
    assert_eq!(result.unsupported, [Capability::ExactCallable]);
    let [claim] = result.claims.as_slice() else { panic!("expected one C# claim") };
    assert_eq!((claim.classification, claim.rule, claim.revision),
        ("enterprise:Startup", "enterprise.startup", 1));
    assert_eq!(claim.proof.owner.key.name, "Worker");
    assert_eq!(claim.proof.revision, content_hash(source.as_bytes()));
    assert!(matches!(&claim.proof.attribute.resolution, CSharpResolution::Resolved { .. }));
    assert!(result.unresolved.iter().any(|proof| proof.owner.key.name == "Unproved"));
    println!("catalog_load_us={load_us} ts_base_us={ts_base_us} ts_extended_us={ts_extended_us} csharp_us={cs_us} total_us={}", started.elapsed().as_micros());
}
