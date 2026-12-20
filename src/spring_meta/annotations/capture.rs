//! Operation-local written annotations shared by Spring marker and edge projection.
use super::{
    Annotation, AnnotationKind, FieldAnnotations, JvmProjection, collect_annotations, collect_field_annotations,
    decode_verb_mappings, find_class_body_open, visit_method_annotations, written_class_head,
};
use crate::layers::meta::http::Method;
use crate::spring_meta::markers::RequestMappingMapping;
use std::cell::OnceCell;

#[derive(Default)]
struct MethodAnnotations<'a> {
    beans: Vec<&'a str>,
    mappings: Vec<MethodMapping<'a>>,
}

struct MethodMapping<'a> {
    method: Method,
    arguments: &'a str,
    decoded: OnceCell<Vec<RequestMappingMapping>>,
}

impl MethodAnnotations<'_> {
    fn mappings(&self) -> impl Iterator<Item = &RequestMappingMapping> {
        self.mappings.iter().flat_map(|mapping| {
            mapping.decoded.get_or_init(|| {
                #[cfg(test)]
                crate::work_observations_af_perf_002::update(|counts| {
                    counts.spring_method_route_decodes += 1;
                });
                decode_verb_mappings(mapping.method, mapping.arguments)
            })
        })
    }
}

pub(crate) struct Capture<'a> {
    source: &'a str,
    name: Option<&'a str>,
    pub(crate) class: ClassAnnotations<'a>,
    body: OnceCell<Option<&'a str>>,
    methods: OnceCell<MethodAnnotations<'a>>,
    fields: OnceCell<FieldAnnotations<'a>>,
}

#[derive(Default)]
pub(crate) struct ClassAnnotations<'a> {
    pub(crate) mapping_kind: Option<AnnotationKind>,
    pub(crate) configuration: bool,
    pub(crate) configuration_properties: bool,
    pub(super) markers: Vec<AnnotationKind>,
    beans: Vec<&'a str>,
    mappings: Vec<Annotation<'a>>,
}

impl<'a> ClassAnnotations<'a> {
    fn collect(head: &'a str) -> Self {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|counts| {
            counts.spring_class_annotation_scans += 1;
        });
        let mut class = Self::default();
        for annotation in collect_annotations(head) {
            match annotation.kind {
                AnnotationKind::RestController | AnnotationKind::Controller => {
                    class.mapping_kind = Some(annotation.kind);
                    class.mappings.push(annotation);
                }
                AnnotationKind::RequestMapping => {
                    class.mapping_kind.get_or_insert(annotation.kind);
                    class.mappings.push(annotation);
                }
                AnnotationKind::Verb(_) => class.mappings.push(annotation),
                AnnotationKind::Configuration => {
                    class.configuration = true;
                    class.markers.push(annotation.kind);
                }
                AnnotationKind::Service | AnnotationKind::Repository => {
                    class.markers.push(annotation.kind);
                }
                AnnotationKind::Bean => class.beans.push(annotation.arg),
                AnnotationKind::ConfigurationProperties => {
                    class.configuration_properties = matches!(annotation.projection, Some(JvmProjection::SameDeclaration { relation: crate::layers::meta::semantic::SemanticRelation::ConfigurationProperties }));
                }
                _ => {}
            }
        }
        class
    }

    pub(crate) fn bean_names(&self) -> impl Iterator<Item = &str> {
        self.beans.iter().map(|name| name.trim())
    }

    pub(crate) fn mappings(
        &self,
        include_written_verbs: bool,
    ) -> impl Iterator<Item = &RequestMappingMapping> {
        self.mappings
            .iter()
            .filter(move |annotation| {
                include_written_verbs || !matches!(annotation.kind, AnnotationKind::Verb(_))
            })
            .flat_map(Annotation::request_mappings)
    }
}

impl<'a> Capture<'a> {
    pub(crate) fn new(source: &'a str) -> Option<Self> {
        let (head, name) = written_class_head(source)?;
        Some(Self {
            source,
            name,
            class: ClassAnnotations::collect(head),
            body: OnceCell::new(),
            methods: OnceCell::new(),
            fields: OnceCell::new(),
        })
    }

    pub(crate) fn class_name(&self) -> Option<&str> {
        self.name
    }

    fn body(&self) -> Option<&'a str> {
        *self.body.get_or_init(|| {
            let body = &self.source[find_class_body_open(self.source)?..];
            let end = crate::meta_util::find_matching_brace(body, '{')?;
            body.get(..=end)
        })
    }

    fn methods(&self) -> &MethodAnnotations<'a> {
        self.methods.get_or_init(|| {
            let mut methods = MethodAnnotations::default();
            if let Some(body) = self.body() {
                visit_method_annotations(body, |name, recipe, arguments| match recipe.role {
                    _ if recipe.projects_bean() => methods.beans.push(name),
                    AnnotationKind::Verb(method) => methods.mappings.push(MethodMapping {
                        method,
                        arguments,
                        decoded: OnceCell::new(),
                    }),
                    _ => {}
                });
            }
            methods
        })
    }

    /// The written method names in capture order. Disabled demands leave
    /// the method scan lazy, even if another projection needs class beans.
    pub(crate) fn method_bean_names(
        &self,
        include_methods: bool,
    ) -> impl Iterator<Item = &str> {
        include_methods
            .then(|| self.methods())
            .into_iter()
            .flat_map(|methods| methods.beans.iter().copied())
    }

    pub(crate) fn fields(&self) -> &FieldAnnotations<'a> {
        self.fields.get_or_init(|| {
            self.body()
                .map_or_else(FieldAnnotations::default, collect_field_annotations)
        })
    }

    pub(crate) fn mappings(
        &self,
        include_written_verbs: bool,
        include_methods: bool,
    ) -> impl Iterator<Item = &RequestMappingMapping> {
        self.class.mappings(include_written_verbs).chain(
            include_methods
                .then(|| self.methods())
                .into_iter()
                .flat_map(|methods| methods.mappings()),
        )
    }
}
