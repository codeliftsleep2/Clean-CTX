//! Written annotation eligibility within an existing class capture.

use super::{
    AnnotationKind, WrittenRecipe, classify_annotation, next_code_annotation, take_annotation_arguments,
};

#[derive(Default)]
struct MemberScope {
    observed: usize,
    braces: usize,
    parentheses: usize,
}

impl MemberScope {
    fn next_annotation<'a>(
        &mut self,
        body: &'a str,
        cursor: &mut usize,
        is_non_code: &impl Fn(usize) -> bool,
    ) -> Option<&'a str> {
        while let Some(name) = next_code_annotation(body, cursor, is_non_code) {
            let end = *cursor - name.len() - 1;
            for (offset, &byte) in body.as_bytes()[self.observed..end].iter().enumerate() {
                if !matches!(byte, b'{' | b'}' | b'(' | b')')
                    || is_non_code(self.observed + offset)
                {
                    continue;
                }
                match byte {
                    b'{' => self.braces += 1,
                    b'}' => self.braces = self.braces.saturating_sub(1),
                    b'(' => self.parentheses += 1,
                    b')' => self.parentheses = self.parentheses.saturating_sub(1),
                    _ => unreachable!(),
                }
            }
            self.observed = end;
            if self.braces == 1 && self.parentheses == 0 {
                return Some(name);
            }
        }
        None
    }
}

pub(super) struct MemberAnnotation<'a> {
    pub(super) start: usize,
    pub(super) boundary: Boundary<'a>,
    pub(super) recipe: WrittenRecipe,
    pub(super) arguments: &'a str,
}

#[derive(Clone, Copy)]
pub(super) enum Boundary<'a> {
    Annotation(usize),
    Field(&'a str),
    Method(&'a str),
    Other,
}

pub(super) fn collect<'a>(
    body: &'a str,
    is_non_code: impl Fn(usize) -> bool,
) -> Vec<MemberAnnotation<'a>> {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|counts| {
        counts.spring_member_annotation_scans += 1;
    });
    let mut annotations = Vec::new();
    let mut scope = MemberScope::default();
    let mut cursor = 0;
    let mut continuation = None;
    while let Some(name) = scope.next_annotation(body, &mut cursor, &is_non_code) {
        let start = cursor - name.len() - 1;
        let Some(arguments) = take_annotation_arguments(body, &mut cursor) else { break };
        let recipe = classify_annotation(name);
        if continuation.take() != Some(start)
            && !recipe.0.projects_bean()
            && !matches!(recipe.0.role, AnnotationKind::Autowired | AnnotationKind::Value | AnnotationKind::Verb(_) | AnnotationKind::RequestMapping)
        {
            continue;
        }
        let boundary = body.as_bytes()[cursor..].iter().copied().enumerate()
            .find(|&(offset, byte)| matches!(byte, b'@' | b';' | b'=' | b'(' | b'{' | b'}') && !is_non_code(cursor + offset));
        let boundary = match boundary {
            Some((offset, b'@')) => {
                let next = cursor + offset;
                continuation = Some(next);
                Boundary::Annotation(next)
            }
            Some((offset, b';' | b'=')) => Boundary::Field(body[cursor..cursor + offset].trim()),
            Some((offset, b'(')) => Boundary::Method(body[cursor..cursor + offset].trim_end()),
            _ => Boundary::Other,
        };
        annotations.push(MemberAnnotation { start, boundary, recipe, arguments });
    }
    annotations
}
