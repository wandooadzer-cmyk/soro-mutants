use cargo_soro_mutants::extension::v1::{
    discover, MutationCandidate, OperatorContext, SemanticOperator,
};

struct Example;

impl SemanticOperator for Example {
    fn id(&self) -> &'static str {
        "CUSTOM-001"
    }

    fn discover(
        &self,
        context: &OperatorContext<'_>,
        _: &syn::File,
    ) -> Result<Vec<MutationCandidate>, String> {
        let start = context
            .source()
            .find("true")
            .ok_or("fixture missing true")?;
        Ok(vec![MutationCandidate {
            start_byte: start,
            end_byte: start + 4,
            replacement: "false".into(),
            description: format!("flip boolean in {}", context.file().display()),
        }])
    }
}

struct Failing;

impl SemanticOperator for Failing {
    fn id(&self) -> &'static str {
        "CUSTOM-ERR"
    }

    fn discover(
        &self,
        _: &OperatorContext<'_>,
        _: &syn::File,
    ) -> Result<Vec<MutationCandidate>, String> {
        Err("operator failed intentionally".into())
    }
}

#[test]
fn validates_external_candidate() {
    let source = "fn enabled() -> bool { true }";
    let candidates = discover(&Example, source, "src/lib.rs").unwrap();
    assert_eq!(
        &source[candidates[0].start_byte..candidates[0].end_byte],
        "true"
    );
    assert_eq!(candidates[0].replacement, "false");
}

#[test]
fn extension_failure_cannot_modify_baseline_source() {
    let source = String::from("fn baseline() {}");
    let before = source.clone();
    assert!(discover(&Failing, &source, "src/lib.rs").is_err());
    assert_eq!(source, before);
}

#[test]
fn registry_rejects_duplicate_ids_and_does_not_replace_the_first_operator() {
    use cargo_soro_mutants::extension::v1::OperatorRegistry;

    let mut registry = OperatorRegistry::default();
    registry.register(Example).unwrap();
    assert!(registry.register(Example).is_err());
    let report = registry
        .discover("fn enabled() -> bool { true }", "src/lib.rs")
        .unwrap();
    assert_eq!(report.operators, vec!["CUSTOM-001"]);
    assert_eq!(report.mutants.len(), 1);
    assert_eq!(report.mutants[0].original, "true");
}

#[test]
fn registry_failure_returns_no_partial_report_or_source_changes() {
    use cargo_soro_mutants::extension::v1::OperatorRegistry;

    let mut registry = OperatorRegistry::default();
    registry.register(Example).unwrap();
    registry.register(Failing).unwrap();
    let source = "fn enabled() -> bool { true }";
    assert!(registry.discover(source, "src/lib.rs").is_err());
    assert_eq!(source, "fn enabled() -> bool { true }");
}

#[test]
fn registry_validates_source_even_without_registered_operators() {
    use cargo_soro_mutants::extension::v1::OperatorRegistry;

    let registry = OperatorRegistry::default();
    assert!(registry.discover("fn broken(", "src/lib.rs").is_err());
    assert!(registry
        .discover("fn valid() {}", "src/lib.rs")
        .unwrap()
        .mutants
        .is_empty());
}

struct Named(&'static str);

impl SemanticOperator for Named {
    fn id(&self) -> &'static str {
        self.0
    }

    fn discover(
        &self,
        context: &OperatorContext<'_>,
        syntax: &syn::File,
    ) -> Result<Vec<MutationCandidate>, String> {
        Example.discover(context, syntax)
    }
}

#[test]
fn registry_rejects_invalid_ids_before_discovery() {
    use cargo_soro_mutants::extension::v1::OperatorRegistry;

    let mut registry = OperatorRegistry::default();
    assert!(registry.register(Named("lowercase-id")).is_err());
    assert!(registry.register(Named("")).is_err());
    let report = registry.discover("fn valid() {}", "src/lib.rs").unwrap();
    assert!(report.operators.is_empty());
}

#[test]
fn registry_reporting_order_does_not_depend_on_registration_order() {
    use cargo_soro_mutants::extension::v1::OperatorRegistry;

    let source = "fn enabled() -> bool { true }";
    let mut first = OperatorRegistry::default();
    first.register(Named("CUSTOM-Z")).unwrap();
    first.register(Named("CUSTOM-A")).unwrap();
    let mut second = OperatorRegistry::default();
    second.register(Named("CUSTOM-A")).unwrap();
    second.register(Named("CUSTOM-Z")).unwrap();
    let a = first.discover(source, "src/lib.rs").unwrap();
    let b = second.discover(source, "src/lib.rs").unwrap();
    assert_eq!(a, b);
    assert_eq!(a.operators, vec!["CUSTOM-A", "CUSTOM-Z"]);
    assert_eq!(a.mutants[0].operator, "CUSTOM-A");
    assert_eq!(a.mutants[1].operator, "CUSTOM-Z");
    let json = serde_json::to_value(a).unwrap();
    assert_eq!(json["format_version"], 1);
    assert_eq!(json["mutants"][0]["original"], "true");
    assert_eq!(json["mutants"][0]["replacement"], "false");
}

struct InvalidRange;

impl SemanticOperator for InvalidRange {
    fn id(&self) -> &'static str {
        "CUSTOM-RANGE"
    }

    fn discover(
        &self,
        context: &OperatorContext<'_>,
        _: &syn::File,
    ) -> Result<Vec<MutationCandidate>, String> {
        Ok(vec![MutationCandidate {
            start_byte: 0,
            end_byte: context.source().len() + 1,
            replacement: "()".into(),
            description: "invalid extension range".into(),
        }])
    }
}

#[test]
fn registry_rejects_invalid_ranges_from_registered_operators() {
    use cargo_soro_mutants::extension::v1::OperatorRegistry;

    let mut registry = OperatorRegistry::default();
    registry.register(InvalidRange).unwrap();
    let error = registry
        .discover("fn valid() {}", "src/lib.rs")
        .unwrap_err();
    assert!(error.contains("invalid source range"));
}
