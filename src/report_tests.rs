use super::*;
use serde_json::json;

fn catalogue() -> Catalogue {
    Catalogue::load().expect("shipped catalogue parses")
}

#[test]
fn shipped_catalogue_lists_every_v1_rule_with_its_kind() {
    let catalogue = catalogue();
    assert_eq!(catalogue.version, "1.0.0");
    let rules: Vec<_> = catalogue
        .rules
        .iter()
        .map(|r| (r.id.as_str(), r.kind))
        .collect();
    assert_eq!(
        rules,
        [
            ("html-lang", Kind::Definite),
            ("page-title", Kind::Definite),
            ("img-alt", Kind::Definite),
            ("img-alt-meaning", Kind::Manual),
            ("control-label", Kind::Definite),
            ("control-label-weak-name", Kind::Heuristic),
            ("link-button-name", Kind::Definite),
            ("name-weak-title", Kind::Heuristic),
            ("name-ref-duplicate-id", Kind::Heuristic),
            ("manual-review", Kind::Manual),
        ]
    );
    assert_eq!(
        catalogue.rule("img-alt").expect("rule succeeds").criteria,
        ["1.1.1"]
    );
    assert!(catalogue.rule("unknown").is_none());
    assert!(catalogue.settings.is_empty());
}

#[test]
fn no_rule_maps_removed_criterion_4_1_1() {
    for rule in &catalogue().rules {
        assert!(!rule.criteria.is_empty(), "{}", rule.id);
        assert!(!rule.criteria.iter().any(|c| c == "4.1.1"), "{}", rule.id);
    }
}

#[test]
fn manual_checklist_is_unique_and_mapped_by_manual_review() {
    let catalogue = catalogue();
    let review = catalogue
        .rule("manual-review")
        .expect("rule should succeed");
    let mut seen = std::collections::BTreeSet::new();
    for item in &catalogue.manual_checklist {
        assert!(seen.insert(item.criterion.as_str()), "{}", item.criterion);
        assert!(review.criteria.contains(&item.criterion));
        assert!(!item.reason.trim().is_empty());
    }
    for required in [
        "1.1.1", "1.4.3", "1.4.10", "1.4.11", "2.1.1", "2.4.2", "2.4.7", "2.4.11", "2.5.8", "4.1.2",
    ] {
        assert!(seen.contains(required), "{required}");
    }
}

#[test]
fn limits_state_css_visibility_and_no_conformance() {
    let limits = catalogue().limits.join("\n");
    assert!(limits.contains("CSS-dependent visibility is not evaluated"));
    assert!(limits.contains("not WCAG 2.2 conformance"));
    assert!(limits.contains("Browser, keyboard, assistive-technology and manual checks"));
}

#[test]
fn catalogue_with_unknown_field_or_kind_is_rejected() {
    let mut value: serde_json::Value = serde_json::from_slice(CATALOGUE_JSON).expect("decode JSON");
    value["extra"] = json!(true);
    assert!(Catalogue::parse(&serde_json::to_vec(&value).expect("serialize JSON")).is_err());
    let mut value: serde_json::Value = serde_json::from_slice(CATALOGUE_JSON).expect("decode JSON");
    value["rules"][0]["kind"] = json!("advisory");
    assert!(Catalogue::parse(&serde_json::to_vec(&value).expect("serialize JSON")).is_err());
}

#[test]
fn severity_is_derived_from_kind_and_outcome() {
    use Outcome::*;
    use Severity::*;
    for (kind, outcome, expected) in [
        (Kind::Definite, Fail, Error),
        (Kind::Heuristic, Fail, Warning),
        (Kind::Definite, Pass, Information),
        (Kind::Definite, NotEvaluated, Information),
        (Kind::Heuristic, NotEvaluated, Information),
        (Kind::Manual, Manual, Information),
    ] {
        assert_eq!(severity(kind, outcome), expected, "{kind:?} {outcome:?}");
    }
    let catalogue = catalogue();
    let weak = catalogue
        .rule("name-weak-title")
        .expect("rule should succeed");
    assert_eq!(
        Finding::new(weak, Fail, "p", "<a>".into()).severity,
        Warning
    );
}

#[test]
fn report_serializes_as_the_exact_c16_shape_with_empty_diagnostics() {
    let catalogue = catalogue();
    let rule = catalogue.rule("img-alt").expect("rule should succeed");
    let report = Report {
        input_identity: "a".repeat(64),
        catalogue_version: catalogue.version.clone(),
        findings: vec![
            Finding::new(rule, Outcome::Fail, "page-1", "<img src=\"x.png\">".into())
                .at("html > body:nth-of-type(1) > img:nth-of-type(1)".into()),
            Finding::new(rule, Outcome::NotEvaluated, "page-2", "no html root".into()),
        ],
        limits: catalogue.limits.clone(),
        diagnostics: vec![],
    };
    assert_eq!(
        serde_json::to_value(&report).expect("serialize JSON"),
        json!({
            "input_identity": "a".repeat(64),
            "catalogue_version": "1.0.0",
            "findings": [
                {"rule": "img-alt", "criterion": "1.1.1", "outcome": "fail", "severity": "error",
                 "page_id": "page-1", "selector": "html > body:nth-of-type(1) > img:nth-of-type(1)",
                 "evidence": "<img src=\"x.png\">"},
                {"rule": "img-alt", "criterion": "1.1.1", "outcome": "not_evaluated",
                 "severity": "information", "page_id": "page-2", "evidence": "no html root"}
            ],
            "limits": catalogue.limits,
            "diagnostics": []
        })
    );
}
