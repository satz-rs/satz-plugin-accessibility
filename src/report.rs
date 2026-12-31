//! Rule catalogue and report types. `catalogue.json` is the single source of
//! the catalogue. The verification tool packages that file with the guest.
use serde::{Deserialize, Serialize};

/// The shipped catalogue bytes.
pub const CATALOGUE_JSON: &[u8] = include_bytes!("../catalogue.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Definite,
    Heuristic,
    Manual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Pass,
    Fail,
    NotEvaluated,
    Manual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
    Information,
}

/// BR4.1: a definite failure is an error, a heuristic failure a warning, and
/// every pass, manual and not-evaluated outcome is information.
pub fn severity(kind: Kind, outcome: Outcome) -> Severity {
    match (kind, outcome) {
        (Kind::Definite, Outcome::Fail) => Severity::Error,
        (Kind::Heuristic, Outcome::Fail) => Severity::Warning,
        _ => Severity::Information,
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub id: String,
    pub version: String,
    pub kind: Kind,
    pub criteria: Vec<String>,
    pub applies_to: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManualCriterion {
    pub criterion: String,
    pub reason: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalogue {
    pub version: String,
    /// Settings keys the checker accepts; v1 declares none.
    pub settings: Vec<String>,
    pub rules: Vec<Rule>,
    pub manual_checklist: Vec<ManualCriterion>,
    pub limits: Vec<String>,
}

impl Catalogue {
    /// Parses catalogue JSON with closed records.
    pub fn parse(bytes: &[u8]) -> Result<Catalogue, String> {
        serde_json::from_slice(bytes).map_err(|_| "invalid rule catalogue".to_string())
    }
    /// The shipped catalogue.
    pub fn load() -> Result<Catalogue, String> {
        Self::parse(CATALOGUE_JSON)
    }
    pub fn rule(&self, id: &str) -> Option<&Rule> {
        self.rules.iter().find(|rule| rule.id == id)
    }
}

/// One `CheckFinding`. Severity is always derived from the rule kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    pub rule: String,
    pub criterion: String,
    pub outcome: Outcome,
    pub severity: Severity,
    pub page_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selector: Option<String>,
    pub evidence: String,
}

impl Finding {
    /// A page-scope finding on the rule's first criterion.
    pub fn new(rule: &Rule, outcome: Outcome, page_id: &str, evidence: String) -> Finding {
        Finding {
            rule: rule.id.clone(),
            criterion: rule.criteria.first().cloned().unwrap_or_default(),
            outcome,
            severity: severity(rule.kind, outcome),
            page_id: page_id.into(),
            selector: None,
            evidence,
        }
    }
    /// Locates the finding at an element.
    #[must_use]
    pub fn at(mut self, selector: String) -> Finding {
        self.selector = Some(selector);
        self
    }
    /// Uses another of the rule's mapped criteria.
    #[must_use]
    pub fn on(mut self, criterion: &str) -> Finding {
        self.criterion = criterion.into();
        self
    }
}

/// One diagnostic the guest raises about its own findings. The host stamps the
/// module and sanitizes the text; it does not invent diagnostics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Diagnostic {
    pub code: String,
    pub severity: Severity,
    pub phase: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

/// The guest's `CheckReport`. The guest derives its own diagnostics from its
/// own findings, because only it knows which rule produced each one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Report {
    pub input_identity: String,
    pub catalogue_version: String,
    pub findings: Vec<Finding>,
    pub limits: Vec<String>,
    pub diagnostics: Vec<Diagnostic>,
}

#[cfg(test)]
#[path = "report_tests.rs"]
mod tests;
