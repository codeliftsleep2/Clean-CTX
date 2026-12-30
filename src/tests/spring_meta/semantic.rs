// src/tests/spring_meta/semantic.rs
//
// Tests for Spring semantic edge extraction

use crate::compression::Fidelity;
use crate::layers::meta::MetaLayer;
use crate::layers::meta::SpringBootMetaLayer;
use crate::layers::meta::semantic::{EntityRef, SemanticEdge, SemanticRelation};

#[test]
fn issue_192_spring_written_named_routes_share_order_and_refusal() {
    let source = r#"
import org.springframework.web.bind.annotation.*;
@RestController
@RequestMapping(path = "/api")
class Orders {
    @GetMapping(path = {"/orders", "/archive"})
    void read() {}
    @org.springframework.web.bind.annotation.RequestMapping(value = "/generic", method = {RequestMethod.GET, RequestMethod.POST})
    void generic() {}
    @GetMapping(path = "/conflict", value = "/different")
    void conflicting() {}
    @GetMapping(path = dynamic)
    void unavailable() {}
    @GetMapping(path = "/same", value = "/same")
    void same() {}
    @PostMapping("/create")
    void create() {}
    @PutMapping("/replace")
    void replace() {}
    @org.springframework.web.bind.annotation.PatchMapping("/update")
    void update() {}
    @foreign.PatchMapping("/foreign")
    void foreign() {}
    @DeleteMapping("/remove")
    void remove() {}
}
"#;
    let (language, query) = crate::compression::language::language_for_extension("java").unwrap();
    let mut compiler = crate::ir::compiler::IRCompiler::new();
    compiler.compile_focused(
        source, "named", Some("Orders.java"), language, query,
        Fidelity::High, None, None,
    ).unwrap();
    let routes: Vec<_> = compiler.semantic_edges.iter()
        .filter(|edge| edge.layer == "spring" && edge.relation == SemanticRelation::EndpointMapsTo)
        .map(|edge| edge.object.name.as_str()).collect();
    assert_eq!(routes, ["/api", "GET /orders", "GET /archive",
        "GET /generic", "POST /generic", "GET /same", "POST /create",
        "PUT /replace", "PATCH /update", "DELETE /remove"]);
    let markers = crate::spring_meta::annotations::extract_annotations(source, Fidelity::High).unwrap().lines;
    assert!(markers.iter().any(|marker| marker.contains("map=[/api,GET /orders,GET /archive,GET /generic,POST /generic,GET /same,POST /create,PUT /replace,PATCH /update,DELETE /remove]")));
}

#[test]
fn issue_192_spring_semantic_members_are_scanned_once_for_combined_roles() {
    let source = r#"
@RestController
@Configuration
@RequestMapping({value: "/old", path: "/api", method: "POST", unrelated: "/ignore"})
// @RequestMapping("/phantom") class Phantom {
class Orders /* { */ {
    @Value("${orders.label}")
    String label;

    @Autowired
    @Value("${orders.service}")
    OrderService orders;

    @Autowired
    @Autowired
    @Value("${orders.duplicate}")
    DuplicateService competing;

    @Autowired
    void configure(@Autowired OrderService parameter) {
        @Autowired OrderService local;
        @Bean Object localBean;
    }

    @Unrelated(value = @Autowired) OrderService unrelated;

    @GetMapping({value: "/orders", method: "DELETE", path: "/orders,archive"})
    @Bean
    String read() { return ""; }

    @Bean
    /* commentSpelling() @GetMapping("/wrong") */
    @Description (value = @Bean)
    Object service() { return null; }

    @Bean
    Object formatter() { return null; }

    // @Bean Object commented() { return null; }
    // @Autowired OrderService commentedField;
    String example = "@Bean Object quoted() @Autowired OrderService quotedField;";
}
"#;
    let (language, query) = crate::compression::language::language_for_extension("java").unwrap();
    let mut compiler = crate::ir::compiler::IRCompiler::new();
    crate::compression::capture_pipeline::reset_parse_count();
    crate::work_observations_af_perf_002::reset();
    #[cfg(feature = "angular")]
    let compilation_lexical_scans = crate::meta_util::construction_count();
    let subscriber = tracing_subscriber::fmt()
        .with_env_filter("clean_ctx::semantic_spring_fields=trace")
        .with_writer(std::io::sink)
        .finish();
    tracing::subscriber::with_default(subscriber, || {
        compiler
            .compile_focused(
                source,
                "orders",
                Some("Orders.java"),
                language,
                query,
                Fidelity::High,
                None,
                None,
            )
            .unwrap();
    });
    assert!(!compiler.java_metadata.fields.is_empty());
    #[cfg(feature = "angular")]
    assert_eq!(crate::meta_util::construction_count() - compilation_lexical_scans, 1);
    assert_eq!(
        compiler
            .semantic_edges
            .iter()
            .filter(|edge| edge.layer == "spring")
            .map(|edge| (edge.subject.name.as_str(), edge.relation, edge.object.name.as_str()))
            .collect::<Vec<_>>(),
        [
            ("Orders", SemanticRelation::EndpointMapsTo, "POST /api"),
            ("Orders", SemanticRelation::EndpointMapsTo, "GET /orders"),
            ("Orders", SemanticRelation::EndpointMapsTo, "GET /orders,archive"),
            ("Orders", SemanticRelation::Autowired, "OrderService"),
            ("Orders", SemanticRelation::BeanProduces, "read"),
            ("Orders", SemanticRelation::BeanProduces, "service"),
            ("Orders", SemanticRelation::BeanProduces, "formatter"),
        ]
    );
    // Both projections consume the same captured method annotations.
    let observed = crate::work_observations_af_perf_002::snapshot();
    assert_eq!(crate::compression::capture_pipeline::parse_count(), 1);
    assert_eq!(observed.spring_detection_parses, 0);
    assert_eq!(observed.spring_class_annotation_scans, 1);
    assert_eq!(observed.spring_field_annotation_scans, 1);
    assert_eq!(observed.spring_member_annotation_scans, 1);
    assert_eq!(observed.spring_method_scan_calls, 1);
    assert_eq!(observed.spring_method_route_decodes, 1);
    assert_eq!(observed.spring_class_route_decodes, 2);

    let markers = [source.to_owned()];
    let paired = [
        ("Orders".to_owned(), source.to_owned()),
        ("Ordinary".to_owned(), "class Ordinary {}".to_owned()),
    ];
    crate::work_observations_af_perf_002::reset();
    let (block, edges) = crate::spring_meta::evaluate_captures(&markers, &paired, Fidelity::High, None, None);
    let observed = crate::work_observations_af_perf_002::snapshot();
    assert_eq!(observed.spring_method_scan_calls, 1);
    assert_eq!(observed.spring_method_route_decodes, 1);
    assert_eq!(observed.spring_class_route_decodes, 2);
    let rendered = block.render();
    assert!(rendered.contains(&crate::spring_meta::markers::build_autowired_line("orders")));
    assert!(rendered.contains(&crate::spring_meta::markers::build_value_line("orders")));
    assert!(rendered.contains(&crate::spring_meta::markers::build_value_line("competing")));
    assert!(!rendered.contains(&crate::spring_meta::markers::build_autowired_line("competing")));
    assert!(rendered.contains("Φrest:Orders map=[POST /api,GET /orders,GET /orders,archive]"));
    assert!(rendered.contains("Φmap:Orders map=[POST /api,GET /orders,GET /orders,archive]"));
    assert_eq!(
        Some(block),
        crate::spring_meta::run_meta_layer(source, &markers, Fidelity::High)
    );
    assert_eq!(
        crate::work_observations_af_perf_002::snapshot().spring_detection_parses,
        1
    );
    assert_eq!(
        edges
            .iter()
            .map(|edge| (edge.relation, edge.object.name.as_str()))
            .collect::<Vec<_>>(),
        [
            (SemanticRelation::EndpointMapsTo, "POST /api"),
            (SemanticRelation::EndpointMapsTo, "GET /orders"),
            (SemanticRelation::EndpointMapsTo, "GET /orders,archive"),
            (SemanticRelation::Autowired, "OrderService"),
            (SemanticRelation::BeanProduces, "read"),
            (SemanticRelation::BeanProduces, "service"),
            (SemanticRelation::BeanProduces, "formatter"),
        ]
    );

    #[cfg(feature = "angular")]
    let lexical_scans = crate::meta_util::construction_count();
    let capture = crate::spring_meta::annotations::Capture::new(source).unwrap();
    crate::work_observations_af_perf_002::reset();
    assert_eq!(capture.method_bean_names(false).count(), 0);
    assert_eq!(crate::work_observations_af_perf_002::snapshot().spring_method_scan_calls, 0);
    assert!(capture.method_bean_names(true).eq(["read", "service", "formatter"]));
    assert!(capture.projected_autowired_types().map(|(name, _)| name).eq(["OrderService"]));
    #[cfg(feature = "angular")]
    assert_eq!(crate::meta_util::construction_count() - lexical_scans, 1);
    assert!(capture.method_bean_names(true).eq(["read", "service", "formatter"]));
    assert_eq!(crate::work_observations_af_perf_002::snapshot().spring_method_scan_calls, 1);
}

// ── Controller → EndpointMapsTo ──────────────────────────────────────

#[test]
fn controller_endpoint_maps_to() {
    let source = r#"
import org.springframework.web.bind.annotation.*;

@RestController
@RequestMapping("/api/users")
public class UserController {

    @GetMapping
    public List<User> getAll() { return null; }

    @PostMapping
    public User create(@RequestBody User dto) { return null; }
}
"#;
    let class_captures = vec![source.to_string()];
    let layer = SpringBootMetaLayer::new();
    let edges = layer.extract_semantic_edges(source, &class_captures, Fidelity::Medium, None);

    let endpoints: Vec<&SemanticEdge> = edges
        .iter()
        .filter(|e| e.relation == SemanticRelation::EndpointMapsTo)
        .collect();
    assert!(!endpoints.is_empty(), "should have EndpointMapsTo edges");

    let has_get = endpoints
        .iter()
        .any(|e| e.subject == EntityRef::new("spring", "Controller", "UserController"));
    assert!(has_get, "UserController should have endpoint mappings");
}

// ── Configuration → BeanProduces ─────────────────────────────────────

#[test]
fn configuration_bean_produces() {
    let source = r#"
import org.springframework.context.annotation.*;

@Configuration
public class AppConfig {

    @Bean
    public DataSource dataSource() {
        return null;
    }
}
"#;
    let class_captures = vec![source.to_string()];
    let layer = SpringBootMetaLayer::new();
    let edges = layer.extract_semantic_edges(source, &class_captures, Fidelity::Low, None);

    let beans: Vec<&SemanticEdge> = edges
        .iter()
        .filter(|e| e.relation == SemanticRelation::BeanProduces)
        .collect();
    assert!(!beans.is_empty(), "should have BeanProduces edges");
}

// ── ConfigurationProperties ──────────────────────────────────────────

#[test]
fn configuration_properties_binding() {
    let source = r#"
import org.springframework.boot.context.properties.*;

@ConfigurationProperties(prefix = "app")
public class AppProperties {
    private String name;
}
"#;
    let class_captures = vec![source.to_string()];
    let layer = SpringBootMetaLayer::new();
    let edges = layer.extract_semantic_edges(source, &class_captures, Fidelity::Low, None);

    let has_config_props = edges
        .iter()
        .any(|e| e.relation == SemanticRelation::ConfigurationProperties);
    assert!(has_config_props, "should have ConfigurationProperties edge");
}

#[test]
fn autowired_field_maps_controller_to_the_injected_service_type() {
    let source = r#"
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.web.bind.annotation.RestController;

@RestController
public class UserController {
    @Autowired
    private UserService userService;
}
"#;
    let layer = SpringBootMetaLayer::new();
    let edges = layer.extract_semantic_edges(source, &[source.to_string()], Fidelity::High, None);

    assert!(
        edges.iter().any(|edge| {
            edge.relation == SemanticRelation::Autowired
                && edge.subject == EntityRef::new("spring", "Controller", "UserController")
                && edge.object == EntityRef::new("spring", "Service", "UserService")
        }),
        "the injected Java field type must be the Spring service identity: {edges:?}"
    );
}

// ── Class-level @RequestMapping path ─────────────────────────────────

#[test]
fn class_level_request_mapping_path() {
    let source = r#"
import org.springframework.web.bind.annotation.*;

@RestController
@RequestMapping("/api")
public class ApiController {

    @GetMapping("/items")
    public List<Item> getItems() { return null; }
}
"#;
    let class_captures = vec![source.to_string()];
    let layer = SpringBootMetaLayer::new();
    let regions = crate::meta_util::LexicalRegions::new(source);
    let annotation = crate::spring_meta::annotations::collect_annotations(source, |offset| regions.contains(offset))
        .into_iter()
        .find(|annotation| annotation.arg == "\"/api\"")
        .expect("class mapping arguments should be captured");
    let offset = source.find("\"/api\"").unwrap();
    assert!(std::ptr::eq(annotation.arg, &source[offset..offset + annotation.arg.len()]));
    let edges = layer.extract_semantic_edges(source, &class_captures, Fidelity::Medium, None);

    let endpoints: Vec<&SemanticEdge> = edges
        .iter()
        .filter(|e| e.relation == SemanticRelation::EndpointMapsTo)
        .collect();
    assert!(!endpoints.is_empty(), "should have EndpointMapsTo edges");

    // Class-level @RequestMapping("/api") produces an edge with path "/api"
    let has_class_mapping = endpoints.iter().any(|e| {
        e.subject == EntityRef::new("spring", "Controller", "ApiController")
            && e.object.name == "/api"
    });
    assert!(has_class_mapping, "should have class-level /api mapping");

    // Method-level @GetMapping("/items") produces an edge with "GET /items"
    let has_method_mapping = endpoints.iter().any(|e| {
        e.subject == EntityRef::new("spring", "Controller", "ApiController")
            && e.object.name == "GET /items"
    });
    assert!(
        has_method_mapping,
        "should have method-level GET /items mapping"
    );
}

// ── Method-level @GetMapping with explicit path ─────────────────────

#[test]
fn method_level_get_mapping_with_path() {
    let source = r#"
import org.springframework.web.bind.annotation.*;

@RestController
public class HealthController {

    @GetMapping("/health")
    public String health() { return "ok"; }

    @PostMapping("/report")
    public String report() { return "done"; }
}
"#;
    let class_captures = vec![source.to_string()];
    let layer = SpringBootMetaLayer::new();
    let edges = layer.extract_semantic_edges(source, &class_captures, Fidelity::Medium, None);

    let endpoints: Vec<&SemanticEdge> = edges
        .iter()
        .filter(|e| e.relation == SemanticRelation::EndpointMapsTo)
        .collect();
    assert!(!endpoints.is_empty(), "should have EndpointMapsTo edges");

    let has_health = endpoints.iter().any(|e| e.object.name == "GET /health");
    assert!(has_health, "should have GET /health endpoint");

    let has_report = endpoints.iter().any(|e| e.object.name == "POST /report");
    assert!(has_report, "should have POST /report endpoint");
}

// ── Class-level + method-level path composition ─────────────────────

#[test]
fn class_and_method_path_composition() {
    let source = r#"
import org.springframework.web.bind.annotation.*;

@RestController
@RequestMapping("/api/users")
public class UserController {

    @GetMapping("/list")
    public List<User> list() { return null; }

    @PostMapping("/create")
    public User create(@RequestBody User dto) { return null; }
}
"#;
    let class_captures = vec![source.to_string()];
    let layer = SpringBootMetaLayer::new();
    let edges = layer.extract_semantic_edges(source, &class_captures, Fidelity::Medium, None);

    let endpoints: Vec<&SemanticEdge> = edges
        .iter()
        .filter(|e| e.relation == SemanticRelation::EndpointMapsTo)
        .collect();
    assert!(!endpoints.is_empty(), "should have EndpointMapsTo edges");

    let controller = EntityRef::new("spring", "Controller", "UserController");

    // Class-level @RequestMapping("/api/users") produces an edge
    let has_class_mapping = endpoints
        .iter()
        .any(|e| e.subject == controller && e.object.name == "/api/users");
    assert!(
        has_class_mapping,
        "should have class-level /api/users mapping"
    );

    // Method-level @GetMapping("/list") produces an edge
    let has_list = endpoints
        .iter()
        .any(|e| e.subject == controller && e.object.name == "GET /list");
    assert!(has_list, "should have GET /list endpoint");

    // Method-level @PostMapping("/create") produces an edge
    let has_create = endpoints
        .iter()
        .any(|e| e.subject == controller && e.object.name == "POST /create");
    assert!(has_create, "should have POST /create endpoint");
}

// ── Φ Output Unchanged ───────────────────────────────────────────────

#[test]
fn semantic_extraction_does_not_alter_phi_output() {
    let source = r#"
import org.springframework.web.bind.annotation.*;

@RestController
public class HealthController {

    @GetMapping("/health")
    public String health() { return "ok"; }
}
"#;
    let class_captures = vec![source.to_string()];
    let layer = SpringBootMetaLayer::new();

    let _edges = layer.extract_semantic_edges(source, &class_captures, Fidelity::Medium, None);

    let output = layer.enrich(source, &class_captures, Fidelity::Medium, None);
    let rendered = output.map(|o| o.rendered).unwrap_or_default();

    assert!(
        rendered.contains("Φrest:"),
        "enrich() must still produce Φrest: markers after semantic extraction"
    );
}
