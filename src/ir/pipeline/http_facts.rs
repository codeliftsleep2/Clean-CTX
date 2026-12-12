//! Private source-owned HTTP facts transported with compilation artifacts.

#[derive(Debug, Default)]
pub(crate) struct ArtifactFacts {
    pub(crate) requests: Vec<crate::angular_meta::rx::RequestFact>,
    pub(crate) endpoints: Vec<crate::dotnet_meta::semantic::aspnet_http::EndpointFact<'static>>,
}
