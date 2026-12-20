use super::discovery::{byte_range, discover_source};

/// Verifies one expected edit and a set of named false-positive boundaries.
/// Other operator IDs are deliberately outside this family's contract.
pub fn assert_operator_conformance(
    operator: &str,
    positive_source: &str,
    expected_original: &str,
    expected_replacement: &str,
    negative_cases: &[(&str, &str)],
) -> serde_json::Value {
    let mutants = discover_source(positive_source, operator);
    assert_eq!(
        mutants.len(),
        1,
        "{operator}: expected exactly one positive candidate, got {mutants:#?}"
    );
    let mutant = mutants.into_iter().next().unwrap();
    assert_eq!(mutant["operator"], operator);
    assert_eq!(mutant["original"], expected_original);
    assert_eq!(mutant["replacement"], expected_replacement);
    let (start, end) = byte_range(positive_source, &mutant);
    let mutated = format!(
        "{}{}{}",
        &positive_source[..start],
        expected_replacement,
        &positive_source[end..]
    );
    syn::parse_file(&mutated).unwrap_or_else(|error| {
        panic!("{operator}: replacement is not valid Rust syntax: {error}")
    });
    assert!(mutated.starts_with(&positive_source[..start]));
    assert!(mutated.ends_with(&positive_source[end..]));

    for (name, source) in negative_cases {
        let unexpected = discover_source(source, operator);
        assert!(
            unexpected.is_empty(),
            "{operator}: negative case {name} produced candidates: {unexpected:#?}"
        );
    }
    mutant
}
