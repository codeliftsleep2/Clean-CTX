// src/tests/spring_meta/detect_tests.rs
// Tests for Spring Boot detection heuristic.

use crate::spring_meta::detect::is_spring_file;

#[test]
fn issue_192_spring_written_detection_vetoes_each_pattern_independently() {
    use crate::spring_meta::detect::string_based_spring_detect;

    for (source, expected) in [
        ("@Service class A {}\n// @Service", false),
        ("@Service class A {}\n// @Service\n@Repository class B {}", true),
        ("@Service class A {} // @Service", true),
        ("class A { String s = \"@Service\"; }", false),
        ("\"@Service\" @Repository class A {}", true),
        ("@Autowired class A {}", false),
        ("import org.springframework.beans.factory.annotation.Autowired;\n@Autowired class A {}", true),
    ] {
        crate::work_observations_af_perf_002::reset();
        assert_eq!(string_based_spring_detect(source, &mut None), expected, "{source}");
        assert_eq!(
            crate::work_observations_af_perf_002::snapshot().spring_detection_fallback_lines,
            source.lines().count()
        );
    }

    crate::work_observations_af_perf_002::reset();
    assert!(!string_based_spring_detect("@Zebra @Zoom class Unrelated {}", &mut None));
    assert_eq!(
        crate::work_observations_af_perf_002::snapshot().spring_detection_fallback_candidates,
        0,
    );
}

#[test]
fn test_rest_controller_detection() {
    let source = r#"
import org.springframework.web.bind.annotation.RestController;
import org.springframework.web.bind.annotation.GetMapping;

@RestController
@RequestMapping("/api")
public class UserController {
    @GetMapping("/users")
    public List<User> getUsers() {
        return userService.findAll();
    }
}
"#;
    assert!(is_spring_file(source));
}

#[test]
fn test_service_detection() {
    let source = r#"
import org.springframework.stereotype.Service;

@Service
public class UserService {
    public List<User> findAll() {
        return userRepository.findAll();
    }
}
"#;
    assert!(is_spring_file(source));
}

#[test]
fn test_repository_detection() {
    let source = r#"
import org.springframework.stereotype.Repository;

@Repository
public class UserRepository {
    // Repository methods
}
"#;
    assert!(is_spring_file(source));
}

#[test]
fn test_configuration_detection() {
    let source = r#"
import org.springframework.context.annotation.Configuration;

@Configuration
public class AppConfig {
    // Configuration methods
}
"#;
    assert!(is_spring_file(source));
}

#[test]
fn test_spring_boot_application_detection() {
    let source = r#"
import org.springframework.boot.autoconfigure.SpringBootApplication;

@SpringBootApplication
public class Application {
    public static void main(String[] args) {
        SpringApplication.run(Application.class, args);
    }
}
"#;
    assert!(is_spring_file(source));
}

#[test]
fn test_weak_signal_with_spring_import() {
    let source = r#"
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.stereotype.Component;

@Component
public class MyComponent {
    @Autowired
    private UserService userService;
}
"#;
    assert!(is_spring_file(source));
}

#[test]
fn test_non_spring_file() {
    let source = r#"
public class PlainJavaClass {
    private String name;
    
    public String getName() {
        return name;
    }
}
"#;
    assert!(!is_spring_file(source));
}

#[test]
fn test_plain_java_with_autowired_only() {
    // @Autowired alone without Spring import should not trigger
    let source = r#"
public class MyClass {
    // This is not a Spring file
    private String data;
}
"#;
    assert!(!is_spring_file(source));
}

#[test]
fn test_request_mapping_detection() {
    let source = r#"
import org.springframework.web.bind.annotation.RequestMapping;

@RequestMapping("/api")
public class ApiController {
    // Controller methods
}
"#;
    assert!(is_spring_file(source));
}

#[test]
fn test_all_mapping_annotations() {
    for annotation in &[
        "@GetMapping",
        "@PostMapping",
        "@PutMapping",
        "@DeleteMapping",
        "@PatchMapping",
    ] {
        let source = format!(
            r#"
import org.springframework.web.bind.annotation.RestController;
import org.springframework.web.bind.annotation.{0};

@RestController
public class TestController {{
    {0}("/test")
    public void test() {{}}
}}
"#,
            annotation
        );
        assert!(is_spring_file(&source), "Failed to detect {}", annotation);
    }
}

#[test]
fn rejects_comment_with_annotation_name() {
    // A-11: Comments should not trigger Spring detection
    let source = r#"
        // TODO: add @RestController when ready
        public class PlainJavaClass {
            private String name;
        }
    "#;
    assert!(
        !is_spring_file(source),
        "Comment with @RestController should not trigger detection"
    );
}

#[test]
fn rejects_string_literal_with_annotation_name() {
    // A-11: String literals should not trigger Spring detection
    let source = r#"
        public class PlainJavaClass {
            private String message = "Use @Service to define a service";
        }
    "#;
    assert!(
        !is_spring_file(source),
        "String literal with @Service should not trigger detection"
    );
}
#[test]
fn issue_192_spring_capture_detection_matches_source_only() {
    use crate::spring_meta::detect::is_spring_java_capture;

    let language = crate::compression::language::safe_java_language().unwrap();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).unwrap();
    let weak_only = r#"class Values {
        @Value("first") String first;
        @Value("second") String second;
    }"#;
    let tree = parser.parse(weak_only, None).unwrap();
    crate::work_observations_af_perf_002::reset();
    assert!(!is_spring_java_capture(weak_only, &language, &tree));
    assert_eq!(
        crate::work_observations_af_perf_002::snapshot().spring_detection_import_scans,
        1
    );
    for source in [
        "class Ordinary {}",
        "@RestController class Controller {}",
        "@Autowired class Weak {}",
        "import org.springframework.Bean; @Bean class Config {}",
        "import org.springframework.Value; class Values { @Value(\"x\") String value; }",
        "// @GetMapping\nclass Commented {}",
        r#"class Quoted { String text = "@PatchMapping"; }"#,
        "@RequestMapping( class Incomplete {",
    ] {
        let tree = parser.parse(source, None).unwrap();
        assert_eq!(
            is_spring_java_capture(source, &language, &tree),
            is_spring_file(source),
            "{source}"
        );
    }

    for source in [
        "@ServiceLike class Similar {}",
        "@ComponentScan class Scan {}",
    ] {
        assert!(is_spring_file(source));
        assert!(
            crate::spring_meta::annotations::extract_annotations(
                source,
                crate::compression::Fidelity::High,
            )
            .is_none(),
            "detection alone must not project metadata for {source}"
        );
    }
}
