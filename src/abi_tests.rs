//! The generated WIT call boundary, driven the way the host drives it.
//!
//! These replace the legacy JSON-envelope tests. A call is a typed `Operation`
//! and a reply is a typed `Reply`, so the closed-record framing goes with the
//! envelope it belonged to: the echoed `interface` field, the stray-key
//! rejection and the missing-field rejections were assertions about the X03
//! record, not about the check. The domain assertions are kept and re-expressed
//! on the typed records — the report bound to the request id, the guest's own
//! diagnostics, the catalogue version, the finding counts, settings validation
//! that never echoes supplied content, and run-twice determinism.

use satz_wit::bindings::{
    Diagnostic, File, Input, Inspection, Operation, Output, Page, Reply, Report,
};
use serde_json::{Value, json};

use crate::Accessibility;

const HTML: &str =
    "<html lang=\"en\"><head><title>T</title></head><body><img src=\"x.png\"></body></html>";

fn page() -> Page {
    Page {
        page_id: "p1".into(),
        url: "/p1/".into(),
        title: "T".into(),
        html: HTML.into(),
        html_sha256: "0".repeat(64),
    }
}

fn operation(input: Input) -> Operation {
    Operation {
        request_id: "ab".repeat(32),
        // The check reads no resources, so the arena stays empty.
        resources: None,
        settings: Some(satz_wit::metadata::encode(json!({})).expect("encode should succeed")),
        input,
    }
}

fn inspect(pages: Vec<Page>) -> Operation {
    operation(Input::Inspect(Inspection {
        pages,
        assets: vec![File {
            path: "site.css".into(),
            media_type: "text/css".into(),
            digest: "e".repeat(64),
            bytes: vec![],
        }],
    }))
}

/// The generated records have no `PartialEq`, so equality is checked on the
/// JSON they serialize to.
fn json<T: serde::Serialize>(value: &T) -> Value {
    serde_json::to_value(value).expect("serialize JSON")
}

/// The checked report of one call, or a panic naming what came back.
fn checked(call: Operation) -> Report {
    let Reply { output, .. } = Accessibility::execute(call).expect("a checked reply");
    match output {
        Output::Checked(report) => report,
        other => panic!("expected a checked report, got {other:?}"),
    }
}

/// The `details` metadata decoded back to the JSON the guest encoded.
fn details(report: &Report) -> Value {
    satz_wit::metadata::decode(report.details.clone()).expect("decodable details")
}

#[test]
fn the_report_is_bound_to_the_request_id() {
    let report = checked(inspect(vec![page()]));
    let identity = "ab".repeat(32);
    assert_eq!(report.input_identity.as_deref(), Some(identity.as_str()));

    let details = details(&report);
    assert_eq!(details["catalogue_version"], "1.0.0");
    let findings = details["findings"].as_array().expect("expected array");
    assert!(
        findings
            .iter()
            .any(|f| f["rule"] == "img-alt" && f["outcome"] == "fail" && f["page_id"] == "p1")
    );
    assert_eq!(
        findings
            .iter()
            .filter(|f| f["rule"] == "manual-review")
            .count(),
        10
    );
}

/// The guest raises its own diagnostics: one per error or warning finding, and
/// the manual-review findings are information, so they raise none.
#[test]
fn the_guest_raises_one_diagnostic_per_error_finding() {
    let report = checked(inspect(vec![page()]));
    assert_eq!(
        json(&report.diagnostics),
        json(&[Diagnostic {
            code: "accessibility_img_alt".into(),
            severity: "error".into(),
            message: "img-alt failed (WCAG 2.2 criterion 1.1.1)".into(),
            hint: Some("page_id: p1".into()),
            phase: Some("check".into()),
        }])
    );
}

/// The request id is the digest the report is bound to, so a short or
/// upper-case one is refused rather than echoed into the identity.
#[test]
fn the_request_id_must_be_a_lowercase_sha256_digest() {
    let upper = "AB".repeat(32);
    let wide = "g".repeat(64);
    for id in ["short", upper.as_str(), wide.as_str()] {
        let mut call = inspect(vec![page()]);
        call.request_id = id.into();
        let error = Accessibility::execute(call).expect_err("invalid input must be rejected");
        assert!(
            error.to_string().contains("lowercase SHA-256 digest"),
            "{id}: {error}"
        );
    }
}

/// The typed input variant is what carries the pages, so a call without one is
/// refused before the check runs.
#[test]
fn an_inspection_is_required() {
    let mut call = inspect(vec![page()]);
    call.input = Input::Transform(satz_wit::bindings::Document {
        path: "page.md".into(),
        text: String::new(),
    });
    let error = Accessibility::execute(call).expect_err("invalid input must be rejected");
    assert!(error.to_string().contains("inspection required"), "{error}");
}

/// Settings must be an object of catalogue-declared keys, and the error never
/// echoes the supplied content.
#[test]
fn undeclared_or_non_object_settings_are_refused_without_echoing_them() {
    for settings in [json!({"SECRET-KEY": 1}), json!([]), json!("x")] {
        let mut call = inspect(vec![page()]);
        call.settings = Some(satz_wit::metadata::encode(settings).expect("encode should succeed"));
        let error = Accessibility::execute(call).expect_err("invalid input must be rejected");
        assert!(!error.to_string().contains("SECRET"), "{error}");
    }
}

/// Ruling dd0eed5f: the plugin's own tests prove run-twice determinism, because
/// the host no longer re-runs a check to confirm it.
#[test]
fn the_same_call_twice_returns_identical_replies() {
    let first = Accessibility::execute(inspect(vec![page()])).expect("execute should succeed");
    let second = Accessibility::execute(inspect(vec![page()])).expect("execute should succeed");
    assert_eq!(json(&first.output), json(&second.output));
    assert_eq!(first.used_resources, second.used_resources);
}
