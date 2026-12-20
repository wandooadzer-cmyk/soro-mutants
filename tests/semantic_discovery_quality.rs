#[path = "support/discovery.rs"]
mod discovery;

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Corpus {
    schema_version: u32,
    scope: Vec<Scope>,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scope {
    family: String,
    operator: String,
    unsupported: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    family: String,
    positive: bool,
    pattern: String,
    source: String,
    rationale: String,
}

#[derive(Default)]
struct Counts {
    true_positives: usize,
    false_positives: usize,
    false_negatives: usize,
    true_negatives: usize,
}

impl Counts {
    fn observe(
        &mut self,
        positive: bool,
        expected_span: (usize, usize),
        predictions: &BTreeSet<(usize, usize)>,
    ) {
        match (positive, predictions.contains(&expected_span)) {
            (true, true) => self.true_positives += 1,
            (true, false) => self.false_negatives += 1,
            (false, true) => self.false_positives += 1,
            (false, false) => self.true_negatives += 1,
        }
        // Extra locations are false positives even if the labeled location was found.
        self.false_positives += predictions
            .iter()
            .filter(|span| **span != expected_span)
            .count();
    }

    fn precision(&self) -> Option<f64> {
        ratio(
            self.true_positives,
            self.true_positives + self.false_positives,
        )
    }

    fn recall(&self) -> Option<f64> {
        ratio(
            self.true_positives,
            self.true_positives + self.false_negatives,
        )
    }
}

fn ratio(numerator: usize, denominator: usize) -> Option<f64> {
    if denominator == 0 {
        None
    } else {
        Some(numerator as f64 / denominator as f64)
    }
}

fn display_ratio(value: Option<f64>) -> String {
    value.map_or_else(|| "n/a".into(), |value| format!("{value:.3}"))
}

#[test]
fn independently_labeled_patterns_report_per_family_precision_and_recall() {
    let corpus: Corpus =
        serde_json::from_str(include_str!("../fixtures/discovery-quality/corpus.json")).unwrap();
    assert_eq!(corpus.schema_version, 1);
    let scopes: BTreeMap<_, _> = corpus
        .scope
        .iter()
        .map(|scope| (scope.family.as_str(), scope))
        .collect();
    assert_eq!(scopes.len(), corpus.scope.len(), "duplicate family");
    let mut counts: BTreeMap<&str, Counts> = BTreeMap::new();
    for scope in &corpus.scope {
        assert!(
            !scope.unsupported.is_empty(),
            "scope limits must be documented"
        );
        counts.insert(scope.family.as_str(), Counts::default());
    }
    let mut ids = BTreeSet::new();
    for case in &corpus.cases {
        assert!(ids.insert(&case.id), "duplicate case ID: {}", case.id);
        assert!(
            !case.rationale.is_empty(),
            "{} has no label rationale",
            case.id
        );
        assert!(!case.pattern.is_empty(), "{} has an empty pattern", case.id);
        let positions: Vec<_> = case.source.match_indices(case.pattern.as_str()).collect();
        assert_eq!(positions.len(), 1, "{} must label one unique span", case.id);
        let expected_span = (positions[0].0, positions[0].0 + case.pattern.len());
        let scope = scopes
            .get(case.family.as_str())
            .unwrap_or_else(|| panic!("{} has an unknown family", case.id));
        let predictions: BTreeSet<_> = discovery::discover_source(&case.source, &scope.operator)
            .iter()
            .map(|mutant| discovery::byte_range(&case.source, mutant))
            .collect();
        counts.get_mut(case.family.as_str()).unwrap().observe(
            case.positive,
            expected_span,
            &predictions,
        );
    }

    println!("family | operator | TP | FP | FN | TN | precision | recall");
    let mut report = BTreeMap::new();
    for (family, count) in &counts {
        let scope = scopes.get(*family).unwrap();
        println!(
            "{} | {} | {} | {} | {} | {} | {} | {}",
            family,
            scope.operator,
            count.true_positives,
            count.false_positives,
            count.false_negatives,
            count.true_negatives,
            display_ratio(count.precision()),
            display_ratio(count.recall())
        );
        report.insert(
            *family,
            json!({
                "operator": scope.operator,
                "true_positives": count.true_positives,
                "false_positives": count.false_positives,
                "false_negatives": count.false_negatives,
                "true_negatives": count.true_negatives,
                "precision": count.precision(),
                "recall": count.recall(),
                "unsupported": scope.unsupported,
            }),
        );
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "schema_version": corpus.schema_version,
            "case_count": corpus.cases.len(),
            "families": report,
        }))
        .unwrap()
    );
    // Report actual measurements before failing, so regressions retain useful evidence.
    for (family, count) in counts {
        assert_eq!(count.true_positives, 2, "{family}: positive corpus changed");
        assert_eq!(count.true_negatives, 2, "{family}: negative corpus changed");
        assert_eq!(count.false_positives, 0, "{family}: unexpected detection");
        assert_eq!(count.false_negatives, 0, "{family}: missed labeled pattern");
    }
}

#[test]
fn empty_denominators_are_undefined_instead_of_perfect_scores() {
    let counts = Counts::default();
    assert_eq!(counts.precision(), None);
    assert_eq!(counts.recall(), None);
    assert_eq!(
        serde_json::to_value(counts.precision()).unwrap(),
        json!(null)
    );
}

#[test]
fn scoring_counts_misses_false_positives_and_extra_locations() {
    let mut counts = Counts::default();
    let span = (4, 8);
    counts.observe(true, span, &BTreeSet::from([span]));
    counts.observe(true, span, &BTreeSet::new());
    counts.observe(false, span, &BTreeSet::from([span]));
    counts.observe(false, span, &BTreeSet::new());
    counts.observe(true, span, &BTreeSet::from([span, (12, 16)]));
    assert_eq!(counts.true_positives, 2);
    assert_eq!(counts.false_positives, 2);
    assert_eq!(counts.false_negatives, 1);
    assert_eq!(counts.true_negatives, 1);
    assert_eq!(counts.precision(), Some(0.5));
    assert_eq!(counts.recall(), Some(2.0 / 3.0));
}
