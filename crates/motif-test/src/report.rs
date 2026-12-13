//! Reports as text for people and JUnit XML for CI.

use crate::{Layer, Report, Severity};
use std::fmt::Write;

/// A plain-text report: a summary line, then findings by layer.
pub fn text(report: &Report) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{} error(s), {} gap(s), {} warning(s), {} note(s); {} of {} rules passed",
        report.count(Severity::Error),
        report.count(Severity::Gap),
        report.count(Severity::Warning),
        report.count(Severity::Note),
        report.passed(),
        report.rules.len()
    );
    for layer in Layer::ALL {
        let found: Vec<_> = report
            .findings
            .iter()
            .filter(|f| f.layer == layer)
            .collect();
        let ran = report.rules.iter().filter(|r| r.layer == layer).count();
        if ran == 0 {
            continue;
        }
        let _ = writeln!(
            out,
            "\n{} ({} rules, {} findings)",
            layer.label(),
            ran,
            found.len()
        );
        for f in found {
            let _ = writeln!(out, "  {:<7} {}", f.severity.label(), f.title);
            if !f.fix.is_empty() {
                let _ = writeln!(out, "          fix: {}  ({})", f.fix, f.rule);
            } else {
                let _ = writeln!(out, "          ({})", f.rule);
            }
        }
    }
    out
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// JUnit XML: one test suite per layer, one test case per rule. Findings at
/// or above `fail` fail their rule's case; the rest are written as the
/// case's output so CI still shows them.
pub fn junit(report: &Report, model_name: &str, fail: Severity) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let failures = report
        .rules
        .iter()
        .filter(|r| report.of_rule(&r.id).any(|f| f.severity <= fail))
        .count();
    let _ = writeln!(
        out,
        "<testsuites name=\"motif test {}\" tests=\"{}\" failures=\"{failures}\">",
        xml(model_name),
        report.rules.len()
    );
    for layer in Layer::ALL {
        let rules: Vec<_> = report.rules.iter().filter(|r| r.layer == layer).collect();
        if rules.is_empty() {
            continue;
        }
        let failed = rules
            .iter()
            .filter(|r| report.of_rule(&r.id).any(|f| f.severity <= fail))
            .count();
        let _ = writeln!(
            out,
            "  <testsuite name=\"{}\" tests=\"{}\" failures=\"{failed}\">",
            layer.label(),
            rules.len()
        );
        for r in rules {
            let _ = write!(
                out,
                "    <testcase classname=\"{}\" name=\"{}: {}\"",
                xml(&r.source),
                xml(&r.id),
                xml(&r.title)
            );
            let found: Vec<_> = report.of_rule(&r.id).collect();
            if found.is_empty() {
                out.push_str("/>\n");
                continue;
            }
            out.push_str(">\n");
            let lines: Vec<String> = found
                .iter()
                .map(|f| format!("{}: {}", f.severity.label(), f.title))
                .collect();
            if found.iter().any(|f| f.severity <= fail) {
                let _ = writeln!(
                    out,
                    "      <failure message=\"{} finding(s)\">{}</failure>",
                    found.len(),
                    xml(&lines.join("\n"))
                );
            } else {
                let _ = writeln!(
                    out,
                    "      <system-out>{}</system-out>",
                    xml(&lines.join("\n"))
                );
            }
            out.push_str("    </testcase>\n");
        }
        out.push_str("  </testsuite>\n");
    }
    out.push_str("</testsuites>\n");
    out
}
