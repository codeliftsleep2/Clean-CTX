//! Operation-local written annotations shared by Spring marker and edge projection.
use super::{
    AnnotatedField, Annotation, AnnotationKind, annotation_kind_to_http_method,
    collect_annotations, collect_field_annotations, collect_method_annotations, extract_class_name,
    find_class_body_open, find_class_head_end, parse_mapping_paths,
};
use crate::spring_meta::markers::RequestMappingMapping;
use std::cell::OnceCell;

pub(crate) enum MethodAnnotation {
    Bean(String),
    Mapping {
        kind: AnnotationKind,
        arguments: String,
        decoded: OnceCell<Vec<RequestMappingMapping>>,
    },
}

impl MethodAnnotation {
    pub(crate) fn mappings(&self) -> &[RequestMappingMapping] {
        let Self::Mapping {
            kind,
            arguments,
            decoded,
        } = self
        else {
            return &[];
        };
        decoded.get_or_init(|| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|counts| {
                counts.spring_method_route_decodes += 1;
            });
            let method = annotation_kind_to_http_method(*kind);
            parse_mapping_paths(arguments)
                .into_iter()
                .map(|path| RequestMappingMapping {
                    method: Some(method.clone()),
                    path,
                })
                .collect()
        })
    }
}

pub(crate) struct Capture<'a> {
    source: &'a str,
    pub(super) name: Option<String>,
    pub(super) annotations: Vec<Annotation>,
    body: OnceCell<Option<&'a str>>,
    methods: OnceCell<Vec<MethodAnnotation>>,
    fields: OnceCell<Vec<AnnotatedField>>,
}

impl<'a> Capture<'a> {
    pub(crate) fn new(source: &'a str) -> Option<Self> {
        let head = &source[..find_class_head_end(source)?];
        Some(Self {
            source,
            name: extract_class_name(source),
            annotations: collect_annotations(head),
            body: OnceCell::new(),
            methods: OnceCell::new(),
            fields: OnceCell::new(),
        })
    }

    pub(crate) fn class_name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    pub(crate) fn annotations(&self) -> &[Annotation] {
        &self.annotations
    }

    fn body(&self) -> Option<&'a str> {
        *self.body.get_or_init(|| {
            let body = &self.source[find_class_body_open(self.source)?..];
            let end = crate::meta_util::find_matching_brace(body, '{')?;
            body.get(..=end)
        })
    }

    pub(crate) fn methods(&self) -> &[MethodAnnotation] {
        self.methods.get_or_init(|| {
            self.body()
                .into_iter()
                .flat_map(collect_method_annotations)
                .map(|(name, kind, arguments)| {
                    if kind == AnnotationKind::Bean {
                        return MethodAnnotation::Bean(name);
                    }
                    MethodAnnotation::Mapping {
                        kind,
                        arguments,
                        decoded: OnceCell::new(),
                    }
                })
                .collect()
        })
    }

    pub(crate) fn fields(&self) -> &[AnnotatedField] {
        self.fields
            .get_or_init(|| self.body().map_or_else(Vec::new, collect_field_annotations))
    }
}
