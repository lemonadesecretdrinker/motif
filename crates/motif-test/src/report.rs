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

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A page for people: the summary, then findings by layer with their fix,
/// then every rule that passed.
pub fn html(report: &Report, model_name: &str) -> String {
    let mut out = String::new();
    let _ = write!(
        out,
        "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Model tests: {name}</title>\
<style>body{{font:15px/1.5 -apple-system,system-ui,sans-serif;margin:0;color:#06222e;background:#fff}}\
header{{background:#dff1f7;padding:24px 32px}}h1{{font-size:26px;margin:0 0 6px}}main{{padding:8px 32px 40px;max-width:980px}}\
.sum span{{margin-right:18px;font-weight:600}}.e{{color:#c4123f}}.g{{color:#a15c00}}.w{{color:#5865c9}}.n{{color:#46616c}}.p{{color:#0f7a52}}\
h2{{font-size:18px;margin:26px 0 8px;border-bottom:1px solid #b9d6e0;padding-bottom:4px}}\
.f{{border:1px solid #b9d6e0;border-radius:8px;padding:8px 12px;margin:8px 0}}.f b{{display:inline-block;min-width:70px}}\
.f small{{color:#46616c;display:block}}ul.pass{{columns:2;color:#46616c;font-size:13px}}</style></head><body>\
<header><h1>Model tests: {name}</h1><div class=\"sum\"><span class=\"e\">{e} error(s)</span><span class=\"g\">{g} gap(s)</span>\
<span class=\"w\">{w} warning(s)</span><span class=\"n\">{n} note(s)</span><span class=\"p\">{p} of {r} rules passed</span></div></header><main>",
        name = esc(model_name),
        e = report.count(Severity::Error),
        g = report.count(Severity::Gap),
        w = report.count(Severity::Warning),
        n = report.count(Severity::Note),
        p = report.passed(),
        r = report.rules.len()
    );
    for layer in Layer::ALL {
        let found: Vec<_> = report
            .findings
            .iter()
            .filter(|f| f.layer == layer)
            .collect();
        if found.is_empty() {
            continue;
        }
        let _ = write!(out, "<h2>{} ({})</h2>", layer.label(), found.len());
        for f in found {
            let class = match f.severity {
                Severity::Error => "e",
                Severity::Gap => "g",
                Severity::Warning => "w",
                Severity::Note => "n",
            };
            let _ = write!(
                out,
                "<div class=\"f\"><b class=\"{class}\">{}</b>{}",
                f.severity.label(),
                esc(&f.title)
            );
            if !f.fix.is_empty() {
                let _ = write!(out, "<small>Fix: {}</small>", esc(&f.fix));
            }
            if !f.why.is_empty() {
                let _ = write!(out, "<small>{}</small>", esc(&f.why));
            }
            let _ = write!(out, "<small>{}</small></div>", esc(&f.rule));
        }
    }
    out.push_str("<h2>Passed</h2><ul class=\"pass\">");
    for r in report.rules.iter().filter(|r| r.findings == 0) {
        let _ = write!(
            out,
            "<li>{} <small>({})</small></li>",
            esc(&r.title),
            esc(&r.id)
        );
    }
    out.push_str("</ul></main></body></html>\n");
    out
}
