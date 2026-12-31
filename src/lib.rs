//! Static accessibility checker guest (operation `check_accessibility`). The
//! rule library (`tree`, `rules`, `report`) is target-independent and tested
//! natively.
use report::Catalogue;
type Settings = std::collections::BTreeMap<String, serde::de::IgnoredAny>;

pub mod report;
pub mod rules;
pub mod tree;

satz_wit::embed_manifest!();

/// The generated WIT export dispatches to this typed operation.
struct Accessibility;

impl Accessibility {
    fn execute(
        call: satz_wit::bindings::Operation,
    ) -> Result<satz_wit::bindings::Reply, satz_wit::PluginError> {
        use satz_wit::bindings::{Diagnostic, Input, Output, Reply, Report};
        let settings = satz_wit::settings(call.settings)?;
        let Input::Inspect(input) = call.input else {
            return Err("inspection required".into());
        };
        let pages = input
            .pages
            .into_iter()
            .map(|page| rules::Page {
                page_id: page.page_id,
                url: page.url,
                html: page.html,
            })
            .collect();
        let report = check(&call.request_id, &settings, pages)?;
        let diagnostics = report
            .diagnostics
            .into_iter()
            .map(|d| Diagnostic {
                code: d.code,
                message: d.message,
                phase: Some(d.phase),
                hint: d.hint,
                severity: match d.severity {
                    report::Severity::Error => "error",
                    report::Severity::Warning => "warning",
                    report::Severity::Information => "information",
                }
                .into(),
            })
            .collect();
        let details = satz_wit::metadata::encode(
            serde_json::json!({"catalogue_version":report.catalogue_version,"limits":report.limits,"findings":report.findings}),
        )?;
        Ok(Reply::new(Output::Checked(Report {
            diagnostics,
            input_identity: Some(report.input_identity),
            details,
        })))
    }
}
satz_wit::exports!(Accessibility);

/// Runs the check. The report's `input_identity` echoes the `request_id`,
/// which digests the exact payload, settings and asset arena; the host binds
/// it to its own complete identity. Errors never echo supplied content.
fn check(id: &str, settings: &Settings, pages: Vec<rules::Page>) -> Result<report::Report, String> {
    if id.len() != 64 || !id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return Err("request_id must be a lowercase SHA-256 digest".into());
    }
    let identity = id.to_owned();

    let catalogue = Catalogue::load()?;
    let declared = settings.keys().all(|key| catalogue.settings.contains(key));
    if !declared {
        return Err("settings must be an object of catalogue-declared keys".into());
    }
    rules::check_site(&catalogue, &identity, pages)
}

#[cfg(test)]
mod abi_tests;
