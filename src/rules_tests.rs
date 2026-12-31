use super::*;
use crate::report::{Catalogue, Finding, Outcome, Severity};

fn check(html: &str) -> Vec<Finding> {
    let catalogue = Catalogue::load().expect("load should succeed");
    let rules = Rules::resolve(&catalogue).expect("resolve should succeed");
    check_page(&rules, "p", html)
}
fn page(body: &str) -> String {
    format!(
        "<!doctype html><html lang=\"en\"><head><title>Guide</title></head><body>{body}</body></html>"
    )
}
fn of<'a>(findings: &'a [Finding], rule: &str) -> Vec<&'a Finding> {
    findings.iter().filter(|f| f.rule == rule).collect()
}
fn outcomes(findings: &[Finding], rule: &str) -> Vec<Outcome> {
    of(findings, rule).iter().map(|f| f.outcome).collect()
}
fn fails(findings: &[Finding]) -> Vec<&Finding> {
    findings
        .iter()
        .filter(|f| f.outcome == Outcome::Fail)
        .collect()
}

#[test]
fn html_lang_passes_for_well_formed_language_tags() {
    for lang in ["en", "en-GB", "zh-Hant-TW", "x-private"] {
        let findings = check(&format!(
            "<html lang=\"{lang}\"><head><title>T</title></head><body></body></html>"
        ));
        let lang_findings = of(&findings, "html-lang");
        assert_eq!(lang_findings.len(), 1, "{lang}");
        assert_eq!(lang_findings[0].outcome, Outcome::Pass, "{lang}");
        assert_eq!(lang_findings[0].evidence, format!("<html lang=\"{lang}\">"));
        assert_eq!(lang_findings[0].selector, None);
    }
}

#[test]
fn html_lang_fails_when_missing_blank_or_malformed() {
    for html in [
        "<html><head><title>T</title></head></html>",
        "<html lang=\"\"><head><title>T</title></head></html>",
        "<html lang=\"  \"><head><title>T</title></head></html>",
        "<html lang=\"english_us\"><head><title>T</title></head></html>",
        "<html lang=\"e\"><head><title>T</title></head></html>",
    ] {
        let findings = check(html);
        let lang = of(&findings, "html-lang");
        assert_eq!(outcomes(&findings, "html-lang"), [Outcome::Fail], "{html}");
        assert_eq!(lang[0].severity, Severity::Error);
        assert_eq!(lang[0].criterion, "3.1.1");
    }
}

#[test]
fn page_title_passes_with_text_and_fails_when_missing_or_blank() {
    assert_eq!(outcomes(&check(&page("")), "page-title"), [Outcome::Pass]);
    for html in [
        "<html lang=\"en\"><head></head><body></body></html>",
        "<html lang=\"en\"><head><title> \n </title></head></html>",
    ] {
        let findings = check(html);
        assert_eq!(outcomes(&findings, "page-title"), [Outcome::Fail]);
        assert_eq!(of(&findings, "page-title")[0].criterion, "2.4.2");
    }
}

#[test]
fn img_alt_fails_without_alt_with_selector_and_start_tag() {
    let findings = check(&page("<main><p>x</p><img src=\"a.png\"></main>"));
    let img = of(&findings, "img-alt");
    assert_eq!(img.len(), 1);
    assert_eq!(img[0].outcome, Outcome::Fail);
    assert_eq!(img[0].severity, Severity::Error);
    assert_eq!(
        img[0].selector.as_deref(),
        Some("html > body:nth-of-type(1) > main:nth-of-type(1) > img:nth-of-type(1)")
    );
    assert_eq!(img[0].evidence, "<img src=\"a.png\">");
}

#[test]
fn img_alt_empty_on_img_is_a_decorative_pass_without_manual_item() {
    let findings = check(&page("<img src=\"rule.png\" alt=\"\">"));
    assert_eq!(outcomes(&findings, "img-alt"), [Outcome::Pass]);
    assert!(of(&findings, "img-alt-meaning").is_empty());
}

#[test]
fn img_alt_nonempty_passes_and_adds_a_manual_meaning_item() {
    let findings = check(&page("<img src=\"logo.png\" alt=\"Satz logo\">"));
    assert_eq!(outcomes(&findings, "img-alt"), [Outcome::Pass]);
    let manual = of(&findings, "img-alt-meaning");
    assert_eq!(manual.len(), 1);
    assert_eq!(manual[0].outcome, Outcome::Manual);
    assert_eq!(manual[0].severity, Severity::Information);
    assert_eq!(
        manual[0].selector.as_deref(),
        Some("html > body:nth-of-type(1) > img:nth-of-type(1)")
    );
}

#[test]
fn img_alt_covers_input_image_area_and_role_img() {
    let findings = check(&page(
        "<input type=\"image\" src=\"go.png\"><input type=\"image\" src=\"go.png\" alt=\"\">\
         <map name=\"m\"><area href=\"/a\"><area href=\"/b\" alt=\"Go\"><area alt=\"\"></map>\
         <div role=\"img\"></div><div role=\"img\" aria-label=\"Chart\"></div>",
    ));
    let failed: Vec<_> = of(&findings, "img-alt")
        .into_iter()
        .filter(|f| f.outcome == Outcome::Fail)
        .map(|f| f.evidence.as_str())
        .collect();
    assert_eq!(
        failed,
        [
            "<input type=\"image\" src=\"go.png\">",
            "<input type=\"image\" src=\"go.png\" alt=\"\">",
            "<area href=\"/a\">",
            "<div role=\"img\">",
        ]
    );
    assert_eq!(of(&findings, "img-alt-meaning").len(), 2);
}

#[test]
fn control_label_passes_for_label_for_wrapping_aria_label_and_labelledby() {
    let findings = check(&page(
        "<label for=\"q\">Query</label><input id=\"q\">\
         <label>Name <input name=\"n\"></label>\
         <select aria-label=\"Size\"></select>\
         <span id=\"t\">Notes</span><textarea aria-labelledby=\"t\"></textarea>",
    ));
    assert_eq!(outcomes(&findings, "control-label"), [Outcome::Pass]);
    assert!(of(&findings, "control-label-weak-name").is_empty());
}

#[test]
fn control_label_fails_unnamed_controls_and_skips_excluded_types() {
    let findings = check(&page(
        "<input><select></select><textarea></textarea><input aria-labelledby=\"missing\">\
         <label for=\"other\">Other</label><input id=\"x\">\
         <input type=\"hidden\"><input type=\"submit\"><input type=\"reset\">\
         <input type=\"button\" value=\"B\"><input type=\"image\" alt=\"I\">",
    ));
    let failed: Vec<_> = of(&findings, "control-label")
        .into_iter()
        .map(|f| (f.outcome, f.evidence.as_str()))
        .collect();
    assert_eq!(
        failed,
        [
            (Outcome::Fail, "<input>"),
            (Outcome::Fail, "<select>"),
            (Outcome::Fail, "<textarea>"),
            (Outcome::Fail, "<input aria-labelledby=\"missing\">"),
            (Outcome::Fail, "<input id=\"x\">"),
        ]
    );
    assert_eq!(of(&findings, "control-label")[0].criterion, "1.3.1");
}

#[test]
fn control_label_weak_name_for_placeholder_or_title_only() {
    let findings = check(&page(
        "<input placeholder=\"Search\"><textarea title=\"Message\"></textarea>",
    ));
    assert_eq!(outcomes(&findings, "control-label"), [Outcome::Pass]);
    let weak = of(&findings, "control-label-weak-name");
    assert_eq!(weak.len(), 2);
    assert!(
        weak.iter()
            .all(|f| f.outcome == Outcome::Fail && f.severity == Severity::Warning)
    );
}

#[test]
fn link_button_name_passes_for_text_aria_value_and_image_alt() {
    let findings = check(&page(
        "<a href=\"/\">Home</a><button aria-label=\"Close\"></button>\
         <input type=\"button\" value=\"Go\"><a href=\"/me\"><img src=\"i.png\" alt=\"Profile\"></a>\
         <input type=\"submit\"><span role=\"link\" aria-labelledby=\"l\"></span><b id=\"l\">Next</b>\
         <a name=\"anchor\"></a>",
    ));
    assert_eq!(outcomes(&findings, "link-button-name"), [Outcome::Pass]);
    assert!(of(&findings, "name-weak-title").is_empty());
}

#[test]
fn link_button_name_fails_unnamed_with_the_link_criterion_for_links() {
    let findings = check(&page(
        "<a href=\"/\"></a><button> </button><span role=\"button\"></span><input type=\"button\">",
    ));
    let failed: Vec<_> = of(&findings, "link-button-name")
        .into_iter()
        .map(|f| (f.outcome, f.criterion.as_str(), f.evidence.as_str()))
        .collect();
    assert_eq!(
        failed,
        [
            (Outcome::Fail, "2.4.4", "<a href=\"/\">"),
            (Outcome::Fail, "4.1.2", "<button>"),
            (Outcome::Fail, "4.1.2", "<span role=\"button\">"),
            (Outcome::Fail, "4.1.2", "<input type=\"button\">"),
        ]
    );
}

#[test]
fn name_weak_title_for_links_and_buttons_named_only_by_title() {
    let findings = check(&page(
        "<a href=\"/\" title=\"Home\"></a><button title=\"Close\"></button>",
    ));
    assert_eq!(outcomes(&findings, "link-button-name"), [Outcome::Pass]);
    assert_eq!(
        outcomes(&findings, "name-weak-title"),
        [Outcome::Fail, Outcome::Fail]
    );
    assert_eq!(
        of(&findings, "name-weak-title")[0].severity,
        Severity::Warning
    );
}

#[test]
fn duplicate_id_reference_is_heuristic_and_uses_the_first_element() {
    let findings = check(&page(
        "<label for=\"q\">Query</label><input id=\"q\" name=\"one\"><p id=\"q\">dup</p>\
         <span id=\"d\">Delete</span><span id=\"d\"></span><button aria-labelledby=\"d\"></button>",
    ));
    assert_eq!(outcomes(&findings, "control-label"), [Outcome::Pass]);
    assert_eq!(outcomes(&findings, "link-button-name"), [Outcome::Pass]);
    let duplicate: Vec<_> = of(&findings, "name-ref-duplicate-id")
        .into_iter()
        .map(|f| (f.outcome, f.severity, f.evidence.as_str()))
        .collect();
    assert_eq!(
        duplicate,
        [
            (Outcome::Fail, Severity::Warning, "<label for=\"q\">"),
            (
                Outcome::Fail,
                Severity::Warning,
                "<button aria-labelledby=\"d\">"
            ),
        ]
    );
}

#[test]
fn duplicate_ids_and_parse_errors_alone_produce_no_failure_or_4_1_1() {
    let findings = check(&page(
        "<div id=\"a\"></div><div id=\"a\"></div><p><b>unclosed <i>mis</b>nested</p></td>",
    ));
    assert!(fails(&findings).is_empty(), "{findings:?}");
    assert!(findings.iter().all(|f| f.criterion != "4.1.1"));
}

#[test]
fn hidden_aria_hidden_inert_and_template_subtrees_are_skipped() {
    let findings = check(&page(
        "<div hidden><img src=\"a.png\"></div><div aria-hidden=\"true\"><button></button></div>\
         <section inert><input></section><template><img src=\"b.png\"><a href=\"/\"></a></template>\
         <input type=\"hidden\">",
    ));
    assert!(fails(&findings).is_empty(), "{findings:?}");
    for rule in ["img-alt", "control-label", "link-button-name"] {
        assert_eq!(outcomes(&findings, rule), [Outcome::Pass], "{rule}");
    }
    let visible = check(&page(
        "<div aria-hidden=\"false\"><img src=\"a.png\"></div>",
    ));
    assert_eq!(outcomes(&visible, "img-alt"), [Outcome::Fail]);
}

#[test]
fn page_without_an_html_root_is_not_evaluated() {
    for html in ["<p>fragment <img src=\"a.png\"><a href=\"/\"></a></p>", ""] {
        let findings = check(html);
        let rules: Vec<_> = findings.iter().map(|f| f.rule.as_str()).collect();
        assert_eq!(
            rules,
            [
                "html-lang",
                "page-title",
                "img-alt",
                "control-label",
                "link-button-name"
            ]
        );
        assert!(findings.iter().all(|f| f.outcome == Outcome::NotEvaluated
            && f.severity == Severity::Information
            && f.selector.is_none()));
    }
}

#[test]
fn html_start_tag_inside_comment_or_raw_text_does_not_count_as_root() {
    // A `<html` inside a comment, script or other raw-text element is character
    // data, not a start tag token, so the page stays not-evaluated.
    for html in [
        "<!-- <html> --><p>fragment</p>",
        "<script>var x = \"<html>\";</script><p>fragment</p>",
        "<style>a::before { content: \"<html>\" }</style><p>fragment</p>",
        "<textarea><html></textarea><p>fragment</p>",
        "<title><html></title><p>fragment</p>",
        "<xmp><html></xmp><p>fragment</p>",
    ] {
        let findings = check(html);
        assert!(
            findings.iter().all(|f| f.outcome == Outcome::NotEvaluated),
            "{html}"
        );
    }
}

#[test]
fn html_start_tag_is_still_found_after_a_raw_text_element_closes() {
    // The raw-text state must not swallow the rest of the document.
    let findings = check("<script>var x = 1;</script><html><body><p>ok</p></body></html>");
    assert!(
        findings.iter().any(|f| f.outcome != Outcome::NotEvaluated),
        "a real html start tag after </script> must be decidable"
    );
}

#[test]
fn wrapping_label_with_only_control_text_is_not_meaningful() {
    // Text contributed only by the control (select options, textarea content)
    // is not meaningful labeling text for the wrapping label.
    let findings = check(&page(
        "<label><select><option>Option A</option></select></label>\
         <label><textarea>Default</textarea></label>",
    ));
    let failed: Vec<_> = of(&findings, "control-label")
        .into_iter()
        .map(|f| (f.outcome, f.evidence.as_str()))
        .collect();
    assert_eq!(
        failed,
        [(Outcome::Fail, "<select>"), (Outcome::Fail, "<textarea>"),]
    );
}

#[test]
fn explicit_wrapping_label_cannot_name_a_control_from_its_own_text() {
    let findings = check(&page(
        "<label for=\"choice\"><select id=\"choice\"><option>Option A</option></select></label>\
         <label for=\"notes\"><textarea id=\"notes\">Default</textarea></label>",
    ));
    let failed: Vec<_> = of(&findings, "control-label")
        .into_iter()
        .map(|finding| (finding.outcome, finding.evidence.as_str()))
        .collect();
    assert_eq!(
        failed,
        [
            (Outcome::Fail, "<select id=\"choice\">"),
            (Outcome::Fail, "<textarea id=\"notes\">"),
        ]
    );
}

#[test]
fn explicit_wrapping_label_preserves_meaningful_text_outside_the_control() {
    let findings = check(&page(
        "<label for=\"choice\"><span>Choose an option</span><select id=\"choice\">\
         <option>Option A</option></select></label>\
         <label for=\"notes\">Notes<textarea id=\"notes\">Default</textarea></label>",
    ));
    assert_eq!(outcomes(&findings, "control-label"), [Outcome::Pass]);
    assert!(of(&findings, "control-label-weak-name").is_empty());
}

#[test]
fn explicit_wrapping_label_with_only_control_text_keeps_weak_name_fallback() {
    let findings = check(&page(
        "<label for=\"choice\"><select id=\"choice\" title=\"Choose\">\
         <option>Option A</option></select></label>\
         <label for=\"notes\"><textarea id=\"notes\" placeholder=\"Notes\">\
         Default</textarea></label>",
    ));
    assert_eq!(outcomes(&findings, "control-label"), [Outcome::Pass]);
    assert_eq!(
        outcomes(&findings, "control-label-weak-name"),
        [Outcome::Fail, Outcome::Fail]
    );
}

#[test]
fn noscript_text_does_not_author_a_document_root() {
    for html in [
        "<noscript><html lang=\"en\"></noscript><p>fragment</p>",
        "<body><noscript><html lang=\"en\"></noscript><p>fragment</p></body>",
    ] {
        let findings = check(html);
        assert!(
            findings
                .iter()
                .all(|finding| finding.outcome == Outcome::NotEvaluated),
            "noscript text must not make page rules decidable: {html}: {findings:?}"
        );
    }
}

#[test]
fn self_closing_foreign_script_does_not_hide_a_later_html_root() {
    let findings = check(
        "<svg><script/></svg><html lang=\"en\"><head><title>Guide</title></head>\
         <body><p>Content</p></body></html>",
    );
    assert_eq!(outcomes(&findings, "html-lang"), [Outcome::Pass]);
    assert_eq!(outcomes(&findings, "page-title"), [Outcome::Pass]);
}

#[test]
fn ignored_foreign_template_and_cdata_tokens_do_not_author_a_document_root() {
    for html in [
        "<svg><html lang=\"en\"></html></svg>",
        "<math><html lang=\"en\"></html></math>",
        "<template><html lang=\"en\"><title>Fake</title></html></template>",
        "<svg><![CDATA[x> </svg> <html lang=\"en\"> ]]></svg>",
    ] {
        let findings = check(html);
        assert!(
            findings
                .iter()
                .all(|finding| finding.outcome == Outcome::NotEvaluated),
            "only a token applied to the HTML document root may author it: {html}: {findings:?}"
        );
    }
}

#[test]
fn a_real_html_root_after_ignored_template_content_is_still_decidable() {
    let findings = check(
        "<template><html lang=\"fr\"><title>Fake</title></html></template>\
         <html lang=\"en\"><head><title>Guide</title></head><body></body></html>",
    );
    assert_eq!(outcomes(&findings, "html-lang"), [Outcome::Pass]);
    assert_eq!(of(&findings, "html-lang")[0].evidence, "<html lang=\"en\">");
    assert_eq!(outcomes(&findings, "page-title"), [Outcome::Pass]);
}

#[test]
fn passes_once_per_page_and_rule_failures_once_per_element() {
    let findings = check(&page(
        "<img src=\"a.png\"><img src=\"b.png\"><a href=\"/1\">One</a><a href=\"/2\">Two</a><a href=\"/3\">Three</a>",
    ));
    assert_eq!(
        outcomes(&findings, "img-alt"),
        [Outcome::Fail, Outcome::Fail]
    );
    assert_eq!(outcomes(&findings, "link-button-name"), [Outcome::Pass]);
    assert_eq!(outcomes(&findings, "control-label"), [Outcome::Pass]);
}

#[test]
fn evidence_is_the_escaped_start_tag_only() {
    let findings = check(&page(
        "<p>SECRET-BODY <img src=\"a&amp;b&quot;c\" data-x=\"1 < 2\" data-c=\"\u{1}\">SECRET-TAIL</p>",
    ));
    let img = of(&findings, "img-alt");
    assert_eq!(
        img[0].evidence,
        "<img src=\"a&amp;b&quot;c\" data-x=\"1 < 2\" data-c=\"&#x1;\">"
    );
    assert!(findings.iter().all(|f| !f.evidence.contains("SECRET")));
}

#[test]
fn findings_follow_document_order_then_rule_id() {
    let findings = check(&page(
        "<a href=\"/\" title=\"t\"></a><img src=\"x.png\"><input placeholder=\"p\">",
    ));
    let order: Vec<_> = findings
        .iter()
        .map(|f| (f.rule.as_str(), f.outcome))
        .collect();
    assert_eq!(
        order,
        [
            ("html-lang", Outcome::Pass),
            ("page-title", Outcome::Pass),
            ("name-weak-title", Outcome::Fail),
            ("img-alt", Outcome::Fail),
            ("control-label-weak-name", Outcome::Fail),
            ("control-label", Outcome::Pass),
            ("link-button-name", Outcome::Pass),
        ]
    );
}

fn site_page(id: &str, url: &str, body: &str) -> Page {
    Page {
        page_id: id.into(),
        url: url.into(),
        html: page(body),
    }
}

#[test]
fn site_report_orders_pages_by_url_and_appends_checklist_and_limits() {
    let catalogue = Catalogue::load().expect("load should succeed");
    let identity = "b".repeat(64);
    let report = check_site(
        &catalogue,
        &identity,
        vec![
            site_page("second", "/b/", ""),
            site_page("first", "/a/", "<img src=\"x.png\">"),
        ],
    )
    .expect("check_site should succeed");
    assert_eq!(report.input_identity, identity);
    assert_eq!(report.catalogue_version, "1.0.0");
    assert_eq!(report.limits, catalogue.limits);
    // One diagnostic per error or warning finding. The empty page is
    // not-evaluated and the checklist is manual, so neither raises one.
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].code, "accessibility_img_alt");
    assert_eq!(report.diagnostics[0].severity, Severity::Error);
    assert_eq!(report.findings[0].page_id, "first");
    let checklist = &report.findings[report.findings.len() - catalogue.manual_checklist.len()..];
    for (finding, item) in checklist.iter().zip(&catalogue.manual_checklist) {
        assert_eq!(finding.rule, "manual-review");
        assert_eq!(finding.page_id, "");
        assert_eq!(finding.outcome, Outcome::Manual);
        assert_eq!(finding.criterion, item.criterion);
        assert_eq!(finding.evidence, item.reason);
    }
    let pages: Vec<_> = report.findings.iter().map(|f| f.page_id.as_str()).collect();
    let first_second = pages
        .iter()
        .position(|p| *p == "second")
        .expect("matching item exists");
    assert!(pages[..first_second].iter().all(|p| *p == "first"));
}

#[test]
fn site_report_is_identical_for_shuffled_page_order() {
    let catalogue = Catalogue::load().expect("load should succeed");
    let pages = || {
        vec![
            site_page("a", "/a/", "<img src=\"x.png\">"),
            site_page("b", "/b/", "<a href=\"/\"></a>"),
            site_page("c", "/c/", "<input>"),
        ]
    };
    let first = check_site(&catalogue, "c", pages()).expect("check_site should succeed");
    let mut shuffled = pages();
    shuffled.rotate_left(1);
    shuffled.swap(0, 1);
    let second = check_site(&catalogue, "c", shuffled).expect("check_site should succeed");
    assert_eq!(
        serde_json::to_vec(&first).expect("serialize JSON"),
        serde_json::to_vec(&second).expect("serialize JSON")
    );
}

#[test]
fn ten_thousand_level_nesting_checks_successfully() {
    let depth = 10_000;
    let html = page(&format!(
        "{}<img src=\"deep.png\">{}",
        "<div>".repeat(depth),
        "</div>".repeat(depth)
    ));
    let findings = check(&html);
    let img = of(&findings, "img-alt");
    assert_eq!(img.len(), 1);
    assert_eq!(img[0].outcome, Outcome::Fail);
    let selector = img[0].selector.as_deref().expect("expected selector");
    assert_eq!(selector.matches("div:nth-of-type(1)").count(), depth);
    assert!(selector.ends_with("> img:nth-of-type(1)"));
}
