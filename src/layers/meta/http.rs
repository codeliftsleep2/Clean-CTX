//! Shared HTTP method vocabulary for source-owned consumer and endpoint facts.

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum WrittenMethod<'a> {
    Fixed(&'a str),
    Argument(usize),
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RecipeDefinition<'a> {
    #[serde(borrow)]
    method: WrittenMethod<'a>,
    path_argument: usize,
}

impl RecipeDefinition<'_> {
    pub(crate) fn compile(self) -> Option<RequestRecipe> {
        let method = match self.method {
            WrittenMethod::Fixed(token) => MethodSource::Fixed(Method::from_token(token)?),
            WrittenMethod::Argument(index) if index != self.path_argument => {
                MethodSource::Argument(index)
            }
            WrittenMethod::Argument(_) => return None,
        };
        Some(RequestRecipe {
            method,
            path_argument: self.path_argument,
        })
    }
}

#[cfg(any(feature = "typescript", feature = "csharp"))]
pub(crate) fn decode_request_recipe(claim: &str) -> Option<RequestRecipe> {
    serde_json::from_str::<RecipeDefinition<'_>>(claim)
        .ok()?
        .compile()
}

/// Endpoint claims may select versioned annotation members as independent
/// written route evidence. A bare method token carries no route selection.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct EndpointRecipe {
    pub(crate) method: Method,
    pub(crate) path_members: Vec<String>,
    #[serde(default)]
    pub(crate) target: EndpointRecipeTarget,
    #[serde(default)]
    pub(crate) empty_default_path: bool,
    #[serde(default)]
    pub(crate) allow_equal_path_aliases: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum EndpointRecipeTarget {
    #[default]
    Method,
    TypePrefix,
}

impl EndpointRecipe {
    #[cfg(all(feature = "csharp", feature = "angular"))]
    pub(crate) fn method_only(&self) -> Option<Method> {
        (self.target == EndpointRecipeTarget::Method
            && self.path_members.is_empty()
            && !self.empty_default_path
            && !self.allow_equal_path_aliases)
            .then_some(self.method)
    }

    pub(crate) fn decode(claim: &str) -> Option<Self> {
        if let Some(method) = Method::from_token(claim) {
            return Some(Self {
                method,
                path_members: Vec::new(),
                target: EndpointRecipeTarget::Method,
                empty_default_path: false,
                allow_equal_path_aliases: false,
            });
        }
        let mut recipe: Self = serde_json::from_str(claim).ok()?;
        // Aliases are an unordered set. Normalize the compiled operand
        // selector while retaining the original catalog claim for provenance.
        normalize_path_members(&mut recipe.path_members)?;
        Some(recipe)
    }
}

/// Normalize the unordered membership of named path operands.
pub(crate) fn normalize_path_members(members: &mut [String]) -> Option<()> {
    members.sort_unstable();
    (!members.is_empty()
        && !members.windows(2).any(|pair| pair[0] == pair[1])
        && members.iter().all(|member| !member.is_empty() && !member.chars().any(char::is_whitespace)))
        .then_some(())
}

/// Query the normalized path-member set used by compiled endpoint recipes.
pub(crate) fn is_path_member(members: &[String], name: &str) -> bool {
    members
        .binary_search_by(|member| member.as_str().cmp(name))
        .is_ok()
}

/// Select a written path claim under the recipe's alias policy. The adapter
/// supplies equivalence for its own evidence representation.
pub(crate) fn select_path_alias<T>(
    candidates: impl Iterator<Item = T>,
    allow_equal_aliases: bool,
    equivalent: impl Fn(&T, &T) -> bool,
) -> Result<T, crate::semantic_intelligence::Refusal> {
    if allow_equal_aliases {
        crate::semantic_intelligence::reconcile_equivalent_by(candidates, equivalent)
    } else {
        crate::semantic_intelligence::select_unique(candidates)
    }
}

#[derive(
    Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "UPPERCASE")]
pub(crate) enum Method {
    Get,
    Post,
    Put,
    Patch,
    Delete,
    Head,
    Options,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MethodSource {
    Fixed(Method),
    Argument(usize),
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct RequestRecipe {
    pub(crate) method: MethodSource,
    pub(crate) path_argument: usize,
}

#[cfg(feature = "angular")]
impl RequestRecipe {
    /// Qualify method and path independently. A missing or expanding argument
    /// cannot erase evidence established for an earlier position.
    pub(crate) fn project<'a, T>(
        &self,
        arguments: &'a [T],
        is_expanding: impl Fn(&T) -> bool,
        method_token: impl FnOnce(&T) -> Option<Method>,
    ) -> (Option<Method>, Option<&'a T>) {
        let mut positions =
            crate::ir::invocation_evidence::PositionalArguments::new(arguments, is_expanding);
        let method = self.project_method(|index| positions.get(index).and_then(method_token));
        (method, positions.get(self.path_argument))
    }

    pub(crate) fn project_method(
        &self,
        argument: impl FnOnce(usize) -> Option<Method>,
    ) -> Option<Method> {
        match self.method {
            MethodSource::Fixed(method) => Some(method),
            MethodSource::Argument(index) => argument(index),
        }
    }
}

impl Method {
    /// HTTP method tokens are case sensitive. Adapters translate their API
    /// conventions separately before passing a token to this boundary.
    pub(crate) fn from_token(token: &str) -> Option<Self> {
        match token {
            "GET" => Some(Self::Get),
            "POST" => Some(Self::Post),
            "PUT" => Some(Self::Put),
            "PATCH" => Some(Self::Patch),
            "DELETE" => Some(Self::Delete),
            "HEAD" => Some(Self::Head),
            "OPTIONS" => Some(Self::Options),
            _ => None,
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
            Self::Head => "HEAD",
            Self::Options => "OPTIONS",
        }
    }
}

impl std::fmt::Display for Method {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Written path evidence and its eligibility for bounded comparison.
/// Encoding, separator normalization and deployment rewriting need separate
/// evidence before they can participate.
#[cfg(any(feature = "angular", all(test, feature = "typescript")))]
#[derive(Clone, Debug)]
pub(crate) struct Path {
    written: String,
    fixed: bool,
}

#[cfg(any(feature = "angular", all(test, feature = "typescript")))]
impl Path {
    pub(crate) fn from_written(written: String) -> Self {
        let fixed =
            absolute_segments(&written).is_some_and(|mut segments| segments.all(plain_segment));
        Self { written, fixed }
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.written
    }

    pub(crate) fn segments(&self) -> Option<impl Iterator<Item = &str>> {
        self.fixed.then(|| self.written[1..].split_terminator('/'))
    }
}

#[cfg(any(feature = "csharp", all(test, feature = "typescript")))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Segment<'a> {
    Literal(&'a str),
    Parameter,
}

/// The written template remains separate from this bounded shape.
#[cfg(any(feature = "csharp", all(test, feature = "typescript")))]
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum RouteShape<'a> {
    Fixed(Vec<Segment<'a>>),
    Unqualified,
}

#[cfg(any(feature = "csharp", all(test, feature = "typescript")))]
impl<'a> RouteShape<'a> {
    pub(crate) fn from_written(written: &'a str) -> Self {
        let Some(segments) = absolute_segments(written) else {
            return Self::Unqualified;
        };
        Self::from_segments(segments)
    }

    #[cfg(all(feature = "angular", feature = "csharp"))]
    pub(crate) fn from_runtime_template(written: &'a str) -> Self {
        let relative = written.strip_prefix('/').unwrap_or(written);
        if relative.ends_with('/') {
            return Self::Unqualified;
        }
        Self::from_segments(relative.split_terminator('/'))
    }

    fn from_segments(segments: impl Iterator<Item = &'a str>) -> Self {
        let parts = segments
            .map(|segment| {
                if plain_segment(segment) {
                    return Some(Segment::Literal(segment));
                }
                let parameter = segment.strip_prefix('{')?.strip_suffix('}')?;
                (!parameter.is_empty()
                    && parameter
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_'))
                .then_some(Segment::Parameter)
            })
            .collect::<Option<Vec<_>>>();
        parts.map_or(Self::Unqualified, Self::Fixed)
    }

    pub(crate) fn arity(&self) -> Option<usize> {
        match self {
            Self::Fixed(parts) => Some(parts.len()),
            Self::Unqualified => None,
        }
    }

    #[cfg(all(feature = "angular", feature = "csharp", feature = "java"))]
    pub(crate) fn prefixed(&self, prefix: &Self) -> Self {
        match (prefix, self) {
            (Self::Fixed(prefix), Self::Fixed(suffix)) => {
                Self::Fixed(prefix.iter().chain(suffix).copied().collect())
            }
            _ => Self::Unqualified,
        }
    }

    #[cfg(any(feature = "angular", all(test, feature = "typescript")))]
    pub(crate) fn matches_fixed_path(&self, path: &[&str]) -> bool {
        self.matches_path_with(path, |expected, actual| expected == actual)
    }

    #[cfg(all(feature = "angular", feature = "csharp"))]
    pub(crate) fn may_match_runtime_path(&self, path: &[&str]) -> bool {
        self.matches_path_with(path, str::eq_ignore_ascii_case)
    }

    #[cfg(any(feature = "angular", all(test, feature = "typescript")))]
    fn matches_path_with(
        &self,
        path: &[&str],
        literal_matches: impl Fn(&str, &str) -> bool,
    ) -> bool {
        let Self::Fixed(parts) = self else {
            return false;
        };
        parts.len() == path.len()
            && parts
                .iter()
                .zip(path)
                .all(|(segment, value)| match segment {
                    Segment::Literal(expected) => literal_matches(expected, value),
                    Segment::Parameter => plain_segment(value),
                })
    }
}

fn absolute_segments(written: &str) -> Option<impl Iterator<Item = &str>> {
    let tail = written.strip_prefix('/')?;
    (!tail.ends_with('/')).then(|| tail.split_terminator('/'))
}

fn plain_segment(segment: &str) -> bool {
    !matches!(segment, "" | "." | "..")
        && segment
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~'))
}
