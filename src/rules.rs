//! The static rules over one parsed page (BR2–BR5, BR8). Every walk uses an
//! explicit stack or a parent loop, never recursion over DOM depth (NFR5.5).
use crate::report::{Catalogue, Diagnostic, Finding, Outcome, Report, Rule, Severity};
use crate::tree::{self, Data, Node};
use html5ever::{Attribute, QualName};
use std::collections::HashMap;
use std::fmt::Write;

const HTML_NS: &str = "http://www.w3.org/1999/xhtml";
const NO_ROOT: &str = "document has no html root element";

/// The catalogue rules this library evaluates, resolved once.
pub struct Rules<'a> {
    html_lang: &'a Rule,
    page_title: &'a Rule,
    img_alt: &'a Rule,
    img_meaning: &'a Rule,
    control: &'a Rule,
    control_weak: &'a Rule,
    name: &'a Rule,
    name_weak: &'a Rule,
    duplicate: &'a Rule,
    review: &'a Rule,
}

impl<'a> Rules<'a> {
    pub fn resolve(catalogue: &'a Catalogue) -> Result<Rules<'a>, String> {
        let rule = |id: &str| {
            catalogue
                .rule(id)
                .ok_or_else(|| format!("rule catalogue lacks {id}"))
        };
        Ok(Rules {
            html_lang: rule("html-lang")?,
            page_title: rule("page-title")?,
            img_alt: rule("img-alt")?,
            img_meaning: rule("img-alt-meaning")?,
            control: rule("control-label")?,
            control_weak: rule("control-label-weak-name")?,
            name: rule("link-button-name")?,
            name_weak: rule("name-weak-title")?,
            duplicate: rule("name-ref-duplicate-id")?,
            review: rule("manual-review")?,
        })
    }
}

/// One supplied page, as the guest needs it.
pub struct Page {
    pub page_id: String,
    pub url: String,
    pub html: String,
}

/// Checks every page in url order, then appends the site checklist and limits.
/// Each page's tree is dropped before the next page is parsed.
pub fn check_site(
    catalogue: &Catalogue,
    input_identity: &str,
    mut pages: Vec<Page>,
) -> Result<Report, String> {
    let rules = Rules::resolve(catalogue)?;
    pages.sort_unstable_by(|a, b| a.url.cmp(&b.url));
    let mut findings = Vec::new();
    for page in pages {
        findings.extend(check_page(&rules, &page.page_id, &page.html));
    }
    findings.extend(catalogue.manual_checklist.iter().map(|item| {
        Finding::new(rules.review, Outcome::Manual, "", item.reason.clone()).on(&item.criterion)
    }));
    let diagnostics = diagnostics(&findings);
    Ok(Report {
        input_identity: input_identity.into(),
        catalogue_version: catalogue.version.clone(),
        findings,
        limits: catalogue.limits.clone(),
        diagnostics,
    })
}

/// One diagnostic per error or warning finding; manual and not-evaluated
/// findings never become failing diagnostics (BR4.1). Messages use catalogue
/// rule ids and criteria only, never evidence.
fn diagnostics(findings: &[Finding]) -> Vec<Diagnostic> {
    findings
        .iter()
        .filter(|f| matches!(f.severity, Severity::Error | Severity::Warning))
        .map(|f| Diagnostic {
            code: format!("accessibility_{}", f.rule.replace('-', "_")),
            severity: f.severity,
            phase: "check".into(),
            message: format!("{} failed (WCAG 2.2 criterion {})", f.rule, f.criterion),
            hint: Some(format!("page_id: {}", f.page_id)),
        })
        .collect()
}

/// Findings for one page: page rules, element findings in document order
/// (rule id order per element), then one pass per definite element rule
/// that had no failure (BR4.3).
pub fn check_page(rules: &Rules, page_id: &str, html: &str) -> Vec<Finding> {
    let parsed = tree::parse(html);
    if !parsed.authored_html_root {
        return not_evaluated(rules, page_id);
    }
    let Some(doc) = Doc::new(&parsed.nodes) else {
        return not_evaluated(rules, page_id);
    };
    let mut findings = vec![
        doc.html_lang(rules, page_id),
        doc.page_title(rules, page_id),
    ];
    let mut tally = [
        (rules.img_alt, 0, false),
        (rules.control, 0, false),
        (rules.name, 0, false),
    ];
    for &id in &doc.order {
        if doc.hidden[id] {
            continue;
        }
        let mut here = doc.element_findings(rules, id, &mut tally);
        here.sort_by(|a, b| a.rule.cmp(&b.rule));
        findings.extend(here.into_iter().map(|f| f.located(page_id)));
    }
    findings.extend(
        tally
            .iter()
            .filter(|(_, _, failed)| !failed)
            .map(|(rule, count, _)| {
                Finding::new(
                    rule,
                    Outcome::Pass,
                    page_id,
                    format!("{count} applicable elements, none failed"),
                )
            }),
    );
    findings
}

fn not_evaluated(rules: &Rules, page_id: &str) -> Vec<Finding> {
    [
        rules.html_lang,
        rules.page_title,
        rules.img_alt,
        rules.control,
        rules.name,
    ]
    .into_iter()
    .map(|rule| Finding::new(rule, Outcome::NotEvaluated, page_id, NO_ROOT.into()))
    .collect()
}

/// Name sources found for an element.
enum Name {
    Named,
    Weak,
    Missing,
}

struct Doc<'t> {
    nodes: &'t [Node],
    root: usize,
    /// Elements in document order, template contents excluded.
    order: Vec<usize>,
    /// Indexed by node; true inside hidden, aria-hidden=true or inert subtrees.
    hidden: Vec<bool>,
    ids: HashMap<&'t str, Vec<usize>>,
    labels: HashMap<&'t str, Vec<usize>>,
}

impl<'t> Doc<'t> {
    fn new(nodes: &'t [Node]) -> Option<Doc<'t>> {
        let mut doc = Doc {
            nodes,
            root: 0,
            order: vec![],
            hidden: vec![false; nodes.len()],
            ids: HashMap::new(),
            labels: HashMap::new(),
        };
        let mut work: Vec<(usize, bool)> = vec![(0, false)];
        while let Some((id, hidden)) = work.pop() {
            let mut hidden = hidden;
            if let Some((name, _)) = doc.element(id) {
                hidden |= doc.attr(id, "hidden").is_some()
                    || doc.attr(id, "inert").is_some()
                    || doc
                        .attr(id, "aria-hidden")
                        .is_some_and(|v| v.trim().eq_ignore_ascii_case("true"));
                doc.hidden[id] = hidden;
                doc.order.push(id);
                if let Some(value) = doc.attr(id, "id") {
                    doc.ids.entry(value).or_default().push(id);
                }
                if doc.is(id, "label")
                    && let Some(target) = doc.attr(id, "for")
                {
                    doc.labels.entry(target).or_default().push(id);
                }
                if doc.root == 0 && nodes[id].parent == Some(0) && is_html(name, "html") {
                    doc.root = id;
                }
            }
            work.extend(nodes[id].children.iter().rev().map(|c| (*c, hidden)));
        }
        (doc.root != 0).then_some(doc)
    }

    fn element(&self, id: usize) -> Option<(&'t QualName, &'t [Attribute])> {
        match &self.nodes[id].data {
            Data::Element {
                name, attributes, ..
            } => Some((name, attributes)),
            _ => None,
        }
    }
    fn attr(&self, id: usize, local: &str) -> Option<&'t str> {
        self.element(id)?
            .1
            .iter()
            .find(|a| a.name.ns.is_empty() && a.name.local.as_ref() == local)
            .map(|a| a.value.as_ref())
    }
    fn filled(&self, id: usize, local: &str) -> bool {
        self.attr(id, local).is_some_and(nonblank)
    }
    fn is(&self, id: usize, local: &str) -> bool {
        self.element(id)
            .is_some_and(|(name, _)| is_html(name, local))
    }
    fn role(&self, id: usize) -> Option<String> {
        let role = self.attr(id, "role")?.split_ascii_whitespace().next()?;
        Some(role.to_ascii_lowercase())
    }
    fn input_type(&self, id: usize) -> Option<String> {
        self.is(id, "input").then(|| {
            self.attr(id, "type")
                .map_or_else(|| "text".into(), |t| t.trim().to_ascii_lowercase())
        })
    }

    /// Text content; hidden descendants are skipped unless `include_hidden`.
    fn text(&self, root: usize, include_hidden: bool) -> String {
        let mut text = String::new();
        let mut work = vec![root];
        while let Some(id) = work.pop() {
            match &self.nodes[id].data {
                Data::Text(value) => text.push_str(value),
                Data::Element { .. } if id != root && !include_hidden && self.hidden[id] => {
                    continue;
                }
                _ => {}
            }
            work.extend(self.nodes[id].children.iter().rev().copied());
        }
        text
    }
    /// Text content of `root`, skipping the subtree rooted at `exclude`.
    fn text_excluding(&self, root: usize, exclude: usize) -> String {
        let mut text = String::new();
        let mut work = vec![root];
        while let Some(id) = work.pop() {
            if id == exclude {
                continue;
            }
            match &self.nodes[id].data {
                Data::Text(value) => text.push_str(value),
                Data::Element { .. } if id != root && self.hidden[id] => {
                    continue;
                }
                _ => {}
            }
            work.extend(self.nodes[id].children.iter().rev().copied());
        }
        text
    }
    fn descendants(&self, root: usize) -> impl Iterator<Item = usize> + '_ {
        let mut work: Vec<usize> = self.nodes[root].children.clone();
        std::iter::from_fn(move || {
            let id = work.pop()?;
            work.extend(self.nodes[id].children.iter().copied());
            Some(id)
        })
    }

    /// The first element for each aria-labelledby id; `None` without targets.
    fn labelledby(&self, id: usize) -> Option<String> {
        let mut text = String::new();
        let mut found = false;
        for token in self.attr(id, "aria-labelledby")?.split_ascii_whitespace() {
            if let Some(&target) = self.ids.get(token).and_then(|all| all.first()) {
                found = true;
                text.push_str(&self.text(target, true));
                text.push(' ');
            }
        }
        found.then_some(text)
    }
    fn aria_name(&self, id: usize) -> bool {
        self.filled(id, "aria-label") || self.labelledby(id).is_some_and(|t| nonblank(&t))
    }
    fn duplicate_reference(&self, id: usize) -> bool {
        let duplicated = |value: &str| self.ids.get(value).is_some_and(|all| all.len() > 1);
        (self.is(id, "label") && self.attr(id, "for").is_some_and(duplicated))
            || self
                .attr(id, "aria-labelledby")
                .is_some_and(|v| v.split_ascii_whitespace().any(duplicated))
    }

    fn control_name(&self, id: usize) -> Name {
        if self.aria_name(id) {
            return Name::Named;
        }
        let explicit = self.attr(id, "id").is_some_and(|value| {
            // A label for a duplicated id labels only the first element.
            self.ids.get(value).and_then(|all| all.first()) == Some(&id)
                && self.labels.get(value).is_some_and(|labels| {
                    labels
                        .iter()
                        .any(|&label| nonblank(&self.text_excluding(label, id)))
                })
        });
        // Wrapping label text excludes the control's own subtree (e.g. select
        // options, textarea content) so that control-only text does not count
        // as meaningful labeling text.
        let wrapping = std::iter::successors(self.nodes[id].parent, |&p| self.nodes[p].parent)
            .any(|p| self.is(p, "label") && nonblank(&self.text_excluding(p, id)));
        if explicit || wrapping {
            Name::Named
        } else if self.filled(id, "title") || self.filled(id, "placeholder") {
            Name::Weak
        } else {
            Name::Missing
        }
    }

    fn link_name(&self, id: usize) -> Name {
        let input = self.input_type(id);
        // Browsers give submit and reset inputs a default label.
        let default = matches!(input.as_deref(), Some("submit" | "reset"));
        let content = input.is_none()
            && (nonblank(&self.text(id, false))
                || self.descendants(id).any(|d| {
                    !self.hidden[d]
                        && (self.filled(d, "aria-label")
                            || (self.is(d, "img") && self.filled(d, "alt")))
                }));
        if self.aria_name(id) || default || self.filled(id, "value") || content {
            Name::Named
        } else if self.filled(id, "title") {
            Name::Weak
        } else {
            Name::Missing
        }
    }

    /// `Some(true)` for a nonempty text alternative, `Some(false)` for a
    /// decorative `img alt=""`, `None` when the alternative is missing.
    fn image_alternative(&self, id: usize) -> Option<bool> {
        if self.aria_name(id) {
            return Some(true);
        }
        match self.attr(id, "alt") {
            Some(alt) if nonblank(alt) => Some(true),
            Some(_) if self.is(id, "img") => Some(false),
            _ => None,
        }
    }

    fn element_findings(
        &self,
        rules: &Rules,
        id: usize,
        tally: &mut [(&Rule, usize, bool); 3],
    ) -> Vec<Finding> {
        let mut out = Vec::new();
        let input = self.input_type(id);
        let role = self.role(id);
        let image = self.is(id, "img")
            || input.as_deref() == Some("image")
            || (self.is(id, "area") && self.attr(id, "href").is_some())
            || role.as_deref() == Some("img");
        if image {
            tally[0].1 += 1;
            match self.image_alternative(id) {
                Some(true) => out.push(self.found(rules.img_meaning, Outcome::Manual, id)),
                Some(false) => {}
                None => {
                    tally[0].2 = true;
                    out.push(self.found(rules.img_alt, Outcome::Fail, id));
                }
            }
        }
        let control = matches!(input.as_deref(), Some(t) if !matches!(t, "hidden" | "submit" | "reset" | "button" | "image"))
            || self.is(id, "select")
            || self.is(id, "textarea");
        if control {
            tally[1].1 += 1;
            self.named(
                &mut out,
                &mut tally[1].2,
                self.control_name(id),
                (rules.control, rules.control_weak, "1.3.1"),
                id,
            );
        }
        let link = (self.is(id, "a") && self.attr(id, "href").is_some())
            || role.as_deref() == Some("link");
        let named = link
            || self.is(id, "button")
            || matches!(input.as_deref(), Some("submit" | "reset" | "button"))
            || role.as_deref() == Some("button");
        if named {
            tally[2].1 += 1;
            let criterion = if link { "2.4.4" } else { "4.1.2" };
            self.named(
                &mut out,
                &mut tally[2].2,
                self.link_name(id),
                (rules.name, rules.name_weak, criterion),
                id,
            );
        }
        if self.duplicate_reference(id) {
            out.push(self.found(rules.duplicate, Outcome::Fail, id));
        }
        out
    }

    /// Records a definite failure or a heuristic weak-name failure.
    fn named(
        &self,
        out: &mut Vec<Finding>,
        failed: &mut bool,
        name: Name,
        (definite, weak, criterion): (&Rule, &Rule, &str),
        id: usize,
    ) {
        match name {
            Name::Named => {}
            Name::Weak => out.push(self.found(weak, Outcome::Fail, id)),
            Name::Missing => {
                *failed = true;
                out.push(self.found(definite, Outcome::Fail, id).on(criterion));
            }
        }
    }

    /// An element finding; the page id is filled in by `located`.
    fn found(&self, rule: &Rule, outcome: Outcome, id: usize) -> Finding {
        Finding::new(rule, outcome, "", self.start_tag(id)).at(self.selector(id))
    }

    fn html_lang(&self, rules: &Rules, page_id: &str) -> Finding {
        let valid = self
            .attr(self.root, "lang")
            .is_some_and(|lang| language_tag(lang.trim()));
        let outcome = if valid { Outcome::Pass } else { Outcome::Fail };
        Finding::new(rules.html_lang, outcome, page_id, self.start_tag(self.root))
    }
    fn page_title(&self, rules: &Rules, page_id: &str) -> Finding {
        match self.order.iter().find(|&&id| self.is(id, "title")) {
            Some(&id) if nonblank(&self.text(id, true)) => {
                Finding::new(rules.page_title, Outcome::Pass, page_id, self.start_tag(id))
            }
            Some(&id) => Finding::new(rules.page_title, Outcome::Fail, page_id, self.start_tag(id)),
            None => Finding::new(
                rules.page_title,
                Outcome::Fail,
                page_id,
                "no title element".into(),
            ),
        }
    }

    /// BR8.1 evidence: the start tag re-serialized with html5ever's attribute
    /// escaping, plus control characters as character references so no
    /// terminal control sequence leaves the guest.
    fn start_tag(&self, id: usize) -> String {
        let Some((name, attributes)) = self.element(id) else {
            return String::new();
        };
        let mut tag = String::from("<");
        escape(&mut tag, &name.local, false);
        for attribute in attributes {
            tag.push(' ');
            if let Some(prefix) = &attribute.name.prefix {
                escape(&mut tag, prefix, false);
                tag.push(':');
            }
            escape(&mut tag, &attribute.name.local, false);
            tag.push_str("=\"");
            escape(&mut tag, &attribute.value, true);
            tag.push('"');
        }
        tag.push('>');
        tag
    }

    /// Element path from html with nth-of-type steps.
    fn selector(&self, id: usize) -> String {
        let mut steps = Vec::new();
        let mut at = id;
        while let Some((name, _)) = self.element(at) {
            let mut step = String::new();
            escape(&mut step, &name.local, false);
            match self.nodes[at].parent.filter(|p| self.element(*p).is_some()) {
                Some(parent) => {
                    let nth = self.nodes[parent]
                        .children
                        .iter()
                        .take_while(|c| **c != at)
                        .filter(|c| self.element(**c).is_some_and(|(n, _)| n == name))
                        .count()
                        + 1;
                    let _ = write!(step, ":nth-of-type({nth})");
                    steps.push(step);
                    at = parent;
                }
                None => {
                    steps.push(step);
                    break;
                }
            }
        }
        steps.reverse();
        steps.join(" > ")
    }
}

impl Finding {
    fn located(mut self, page_id: &str) -> Finding {
        self.page_id = page_id.into();
        self
    }
}

fn is_html(name: &QualName, local: &str) -> bool {
    name.ns.as_ref() == HTML_NS && name.local.as_ref() == local
}
fn nonblank(value: &str) -> bool {
    !value.trim().is_empty()
}

/// Well-formed BCP 47 shape: a 2–8 letter primary subtag (or `x`/`i` with
/// further subtags), then 1–8 alphanumeric subtags.
fn language_tag(tag: &str) -> bool {
    let mut parts = tag.split('-');
    let first = parts.next().unwrap_or_default();
    let private = first.eq_ignore_ascii_case("x") || first.eq_ignore_ascii_case("i");
    let primary = (2..=8).contains(&first.len()) && first.bytes().all(|b| b.is_ascii_alphabetic());
    let mut rest = parts.peekable();
    let has_rest = rest.peek().is_some();
    (primary || (private && has_rest))
        && rest.all(|p| (1..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()))
}

fn escape(out: &mut String, text: &str, attribute: bool) {
    for c in text.chars() {
        match c {
            '&' if attribute => out.push_str("&amp;"),
            '"' if attribute => out.push_str("&quot;"),
            '\u{a0}' if attribute => out.push_str("&nbsp;"),
            c if c.is_control() && c != '\t' => {
                let _ = write!(out, "&#x{:X};", u32::from(c));
            }
            c => out.push(c),
        }
    }
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;
