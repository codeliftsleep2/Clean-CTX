//! Operation-local written annotations shared by Spring marker and edge projection.
use super::{
    Annotation, AnnotationKind, FieldAnnotations, collect_annotations, collect_field_annotations,
    decode_verb_mappings, parse_request_mappings, find_class_body_open, visit_method_annotations, written_class_head,
};
use crate::layers::meta::http::{EndpointRecipe, Method};
use crate::spring_meta::markers::RequestMappingMapping;
use std::cell::OnceCell;

#[derive(Default)]
struct MethodAnnotations<'a> {
    beans: Vec<(&'a str, JvmRoleRecipe)>,
    mappings: Vec<MethodMapping<'a>>,
}

struct MethodMapping<'a> {
    method: Option<Method>,
    endpoint: Option<&'static EndpointRecipe>,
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
                match mapping.method {
                    Some(method) => decode_verb_mappings(method, mapping.arguments, mapping.endpoint),
                    None => parse_request_mappings(mapping.arguments),
                }
            })
        })
    }
}

pub(crate) struct Capture<'a> {
    source: &'a str,
    name: Option<&'a str>,
    pub(crate) class: ClassAnnotations<'a>,
    body: OnceCell<Option<(usize, &'a str)>>,
    source_regions: Option<(&'a crate::meta_util::LexicalRegions, usize)>,
    local_regions: Option<crate::meta_util::LexicalRegions>,
    methods: OnceCell<MethodAnnotations<'a>>,
    fields: OnceCell<FieldAnnotations<'a>>,
}

#[derive(Default)]
pub(crate) struct ClassAnnotations<'a> {
    pub(crate) mapping_kind: Option<AnnotationKind>,
    pub(crate) configuration: bool,
    pub(crate) configuration_properties: bool,
    pub(super) markers: Vec<AnnotationKind>,
    beans: Vec<(&'a str, JvmRoleRecipe)>,
    mappings: Vec<Annotation<'a>>,
}

impl<'a> ClassAnnotations<'a> {
    pub(crate) fn controller_role(&self) -> Option<AnnotationKind> {
        self.mapping_kind.filter(|role| matches!(role, AnnotationKind::Controller | AnnotationKind::RestController))
    }

    fn collect(head: &'a str, is_non_code: impl Fn(usize) -> bool) -> Self {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|counts| {
            counts.spring_class_annotation_scans += 1;
        });
        let mut class = Self::default();
        for annotation in collect_annotations(head, is_non_code) {
            match annotation.recipe.role {
                AnnotationKind::RestController | AnnotationKind::Controller => {
                    class.mapping_kind = Some(annotation.recipe.role);
                    class.mappings.push(annotation);
                }
                AnnotationKind::RequestMapping => {
                    class.mapping_kind.get_or_insert(annotation.recipe.role);
                    class.mappings.push(annotation);
                }
                AnnotationKind::Verb(_) => class.mappings.push(annotation),
                AnnotationKind::Configuration => {
                    class.configuration = true;
                    class.markers.push(annotation.recipe.role);
                }
                AnnotationKind::Service | AnnotationKind::Repository => {
                    class.markers.push(annotation.recipe.role);
                }
                AnnotationKind::Bean if annotation.recipe.projects_bean() => {
                    class.beans.push((annotation.arg, annotation.recipe));
                }
                AnnotationKind::ConfigurationProperties => {
                    class.configuration_properties = annotation.recipe.projects_configuration_properties();
                }
                _ => {}
            }
        }
        class
    }

    pub(crate) fn bean_names(&self) -> impl Iterator<Item = &str> {
        self.beans.iter().map(|(name, _)| name.trim())
    }

    pub(crate) fn mappings(
        &self,
        include_written_verbs: bool,
    ) -> impl Iterator<Item = &RequestMappingMapping> {
        self.mappings
            .iter()
            .filter(move |annotation| {
                include_written_verbs || !matches!(annotation.recipe.role, AnnotationKind::Verb(_))
            })
            .flat_map(Annotation::request_mappings)
    }
}

impl<'a> Capture<'a> {
    pub(crate) fn new(source: &'a str) -> Option<Self> {
        Self::with_source_regions(source, None)
    }

    pub(crate) fn with_source_regions(
        source: &'a str,
        source_regions: Option<(&'a crate::meta_util::LexicalRegions, usize)>,
    ) -> Option<Self> {
        let local_regions = source_regions.is_none().then(|| crate::meta_util::LexicalRegions::new(source));
        let is_non_code = |offset| contains_non_code(source_regions, local_regions.as_ref(), offset);
        let (head, name) = written_class_head(source, &is_non_code)?;
        let class = ClassAnnotations::collect(head, is_non_code);
        Some(Self {
            source,
            name,
            class,
            body: OnceCell::new(),
            source_regions,
            local_regions,
            methods: OnceCell::new(),
            fields: OnceCell::new(),
        })
    }

    pub(crate) fn class_name(&self) -> Option<&str> {
        self.name
    }

    fn body(&self) -> Option<(usize, &'a str)> {
        *self.body.get_or_init(|| written_class_body(self.source, |offset| self.is_non_code(offset)))
    }

    fn is_non_code(&self, offset: usize) -> bool {
        contains_non_code(self.source_regions, self.local_regions.as_ref(), offset)
    }

    fn methods(&self) -> &MethodAnnotations<'a> {
        self.methods.get_or_init(|| {
            let mut methods = MethodAnnotations::default();
            if let Some((start, body)) = self.body() {
                visit_method_annotations(body, |offset| self.is_non_code(start + offset), |name, recipe, endpoint, arguments| match recipe.role {
                    _ if recipe.projects_bean() => methods.beans.push((name, recipe)),
                    AnnotationKind::Verb(method) => methods.mappings.push(MethodMapping {
                        method: Some(method),
                        endpoint,
                        arguments,
                        decoded: OnceCell::new(),
                    }),
                    AnnotationKind::RequestMapping => methods.mappings.push(MethodMapping {
                        method: None,
                        endpoint: None,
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
            .flat_map(|methods| methods.beans.iter().map(|(name, _)| *name))
    }

    pub(crate) fn projected_beans(&self) -> impl Iterator<Item = &str> {
        self.class.configuration.then(|| self.methods()).into_iter().flat_map(|methods| {
            methods.beans.iter().chain(&self.class.beans).filter_map(|(name, recipe)| {
                recipe.bean_owner_role().filter(|role| *role == AnnotationKind::Configuration)
                    .map(|_| name.trim())
            })
        })
    }

    pub(crate) fn projected_autowired_types(&self) -> impl Iterator<Item = &str> {
        self.class.controller_role()
            .into_iter()
            .flat_map(|role| self.fields().autowired.iter().filter_map(move |field| {
                field.recipe.field_owner_matches(role).then_some(field.type_name)
            }))
    }

    pub(crate) fn fields(&self) -> &FieldAnnotations<'a> {
        self.fields.get_or_init(|| {
            self.body()
                .map_or_else(FieldAnnotations::default, |(start, body)| collect_field_annotations(body, |offset| self.is_non_code(start + offset)))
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

fn contains_non_code(
    source_regions: Option<(&crate::meta_util::LexicalRegions, usize)>,
    local_regions: Option<&crate::meta_util::LexicalRegions>,
    offset: usize,
) -> bool {
    let (regions, start) = source_regions.or_else(|| local_regions.map(|regions| (regions, 0)))
        .expect("Spring capture has source or local lexical regions");
    regions.contains(start + offset)
}

pub(super) fn written_class_body(source: &str, is_non_code: impl Fn(usize) -> bool) -> Option<(usize, &str)> {
    let start = find_class_body_open(source, &is_non_code)?;
    let body = &source[start..];
    let mut depth = 0;
    for (offset, byte) in body.bytes().enumerate() {
        if matches!(byte, b'{' | b'}') && !is_non_code(start + offset) {
            if byte == b'{' {
                depth += 1;
            } else {
                depth -= 1;
                if depth == 0 {
                    return Some((start, &body[..=offset]));
                }
            }
        }
    }
    None
}
