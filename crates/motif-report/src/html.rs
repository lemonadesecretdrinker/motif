//! The report as one web page: no other files, opens in any browser,
//! prints to PDF (one section per page, matrices kept whole where they fit).

use crate::{Family, Grid, Report, ViewPart};
use motif_model::ObjectId;
use std::fmt::Write;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub const STYLE: &str = r#"
:root{--ink:#1d1d1f;--soft:#6e6e73;--line:#d2d2d7;--wash:#f5f5f7;--accent:#0a66c2;--warn:#b25000}
*{box-sizing:border-box}
body{font:15px/1.55 -apple-system,BlinkMacSystemFont,"Helvetica Neue",Helvetica,Arial,sans-serif;color:var(--ink);margin:0;display:grid;grid-template-columns:17rem 1fr}
nav{position:sticky;top:0;height:100vh;overflow:auto;border-right:1px solid var(--line);padding:1.2rem 1rem;background:#fbfbfd;font-size:13px}
nav a{color:var(--ink);text-decoration:none;display:block;padding:.12rem 0}
nav a:hover{color:var(--accent)}
nav .n1{font-weight:600;margin-top:.7rem}
nav .n2{padding-left:.8rem;color:#424245}
nav .n3{padding-left:1.6rem;color:var(--soft);font-size:12px}
main{padding:1.5rem 2.5rem 4rem;min-width:0}
.prose{max-width:50rem}
h1{font-size:2rem;margin:.2rem 0 .3rem}
h2{font-size:1.45rem;margin:2.6rem 0 .6rem;padding-top:.6rem;border-top:2px solid var(--ink)}
h3{font-size:1.15rem;margin:2.2rem 0 .3rem}
.meta{color:var(--soft);font-size:13px}
.chip{display:inline-block;border:1px solid var(--line);border-radius:999px;padding:0 .55rem;font-size:12px;color:#424245;margin-right:.3rem;background:#fff}
blockquote{margin:.8rem 0;padding:.5rem .9rem;border-left:3px solid var(--accent);background:var(--wash)}
blockquote .who{display:block;font-size:12px;color:var(--soft)}
table.plain{border-collapse:collapse;margin:.6rem 0}
table.plain td,table.plain th{border:1px solid var(--line);padding:.3rem .6rem;text-align:left;vertical-align:top}
table.plain th{background:var(--wash)}
figure{margin:1rem 0;border:1px solid var(--line);border-radius:8px;overflow:auto;max-height:85vh;background:#fff}
figure svg{display:block;max-width:100%;height:auto;margin:0 auto}
figure.wide svg{max-width:none}
figcaption{font-size:12px;color:var(--soft);padding:.3rem .7rem;border-top:1px solid var(--line);position:sticky;left:0}
details{margin:.4rem 0}
summary{cursor:pointer;color:var(--accent)}
ul.says{margin:.3rem 0;padding-left:1.2rem}
ul.says li{margin:.1rem 0}
.find{color:var(--warn)}
.tools{display:flex;gap:.6rem;align-items:center;margin:.4rem 0;font-size:13px;flex-wrap:wrap}
.tools input[type=search]{padding:.2rem .45rem;border:1px solid var(--line);border-radius:6px;min-width:14rem}
.tools button{border:1px solid var(--line);background:#fff;border-radius:6px;padding:.2rem .6rem;cursor:pointer}
.mx-wrap{overflow:auto;max-height:80vh;border:1px solid var(--line);border-radius:8px;margin:.4rem 0;background:#fff}
table.mx{border-collapse:separate;border-spacing:0;font-size:12px}
table.mx th,table.mx td{border-right:1px solid #ececf0;border-bottom:1px solid #ececf0}
table.mx thead th{position:sticky;top:0;background:var(--wash);z-index:2;vertical-align:bottom;padding:.3rem .15rem}
table.mx thead th.corner{left:0;z-index:3;text-align:left;padding:.4rem .6rem;min-width:12rem;font-weight:400;color:var(--soft)}
table.mx thead th .v{writing-mode:vertical-rl;transform:rotate(180deg);white-space:nowrap;max-height:13rem;overflow:hidden;text-overflow:ellipsis;display:inline-block;font-weight:500}
table.mx tbody th{position:sticky;left:0;background:#fff;text-align:left;font-weight:500;padding:.15rem .6rem;white-space:nowrap;max-width:22rem;overflow:hidden;text-overflow:ellipsis;z-index:1}
table.mx tbody th small{color:var(--soft);font-weight:400;margin-left:.35rem}
table.mx td{text-align:center;min-width:1.7rem;height:1.6rem;padding:0 .2rem}
table.mx td.m{background:#e8f1fb;color:#0b3d75;font-weight:600}
table.mx tr.group th,table.mx tr.group td{border-top:2px solid var(--line)}
table.mx tbody tr:hover th,table.mx tbody tr:hover td{background:#fff8e1}
table.mx a{color:inherit;text-decoration:none}
.legend{font-size:12px;color:var(--soft)}
.legend b{color:var(--ink);display:inline-block;min-width:1.4rem;text-align:center;background:#e8f1fb;border-radius:3px;margin-right:.2rem}
.cat td:first-child{font-weight:500}
@media print{
 body{display:block}nav,.tools{display:none}
 main{padding:0}
 h2{break-before:page}
 .view,.matrix{break-inside:avoid-page}
 figure,.mx-wrap{max-height:none;overflow:visible;border:none}
 details{display:block}details>*{display:block}
 table.mx thead th,table.mx tbody th{position:static}
}
"#;

const SCRIPT: &str = r#"
function mxFilter(id){const box=document.getElementById(id);const q=box.querySelector('input[type=search]').value.toLowerCase();const hide=box.querySelector('input[type=checkbox]').checked;
box.querySelectorAll('tbody tr').forEach(tr=>{const name=tr.querySelector('th').textContent.toLowerCase();const marked=tr.querySelector('td.m')!==null;tr.style.display=(name.includes(q)&&(!hide||marked))?'':'none';});}
function mxCsv(id,name){const t=document.querySelector('#'+id+' table');const rows=[];
const cell=s=>'"'+s.replace(/"/g,'""').trim()+'"';
const head=[...t.querySelectorAll('thead th')].map(th=>cell(th.dataset.name||th.textContent));rows.push(head.join(','));
t.querySelectorAll('tbody tr').forEach(tr=>{rows.push([...tr.children].map(c=>cell(c.dataset.name||c.textContent)).join(','));});
const a=document.createElement('a');a.href=URL.createObjectURL(new Blob([rows.join('\n')],{type:'text/csv'}));a.download=name+'.csv';a.click();}
"#;

impl Report {
    /// The report as one page. `figure` draws a view as SVG (the app passes
    /// the view as it shows it, with pictures); `stamp` says when and from
    /// what the report was made.
    pub fn to_html(&self, figure: &dyn Fn(&ObjectId) -> Option<String>, stamp: &str) -> String {
        let mut o = String::new();
        let _ = write!(
            o,
            "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{t}</title><style>{STYLE}</style><script>{SCRIPT}</script></head><body>\n",
            t = esc(&self.title)
        );
        self.nav(&mut o);
        o.push_str("<main>\n<div class=\"prose\">\n");
        let _ = writeln!(o, "<h1 id=\"top\">{}</h1>", esc(&self.title));
        if !stamp.is_empty() {
            let _ = writeln!(o, "<p class=\"meta\">{}</p>", esc(stamp));
        }
        if !self.purpose.is_empty() {
            let _ = writeln!(
                o,
                "<blockquote><span class=\"who\">The model's purpose</span>{}</blockquote>",
                paras(&self.purpose)
            );
        }

        // About.
        o.push_str("<h2 id=\"about\">About this report</h2>\n");
        o.push_str("<p>Motif made this report from the model. Each view comes with words that say what it shows. The words come from the view's viewpoint, the elements and relationships it holds, and what the model knows that the view does not draw. Where the author wrote a description of a view, it comes first.</p>\n");
        o.push_str("<p>The matrices show the same model with no lines. Each one has a title, words that say how to read it, and a list of findings. Hover over a mark to read the full statement. Use the search box to find a row, and the CSV button to take a matrix to a spreadsheet.</p>\n");

        // Glance.
        o.push_str("<h2 id=\"glance\">The model at a glance</h2>\n");
        for s in &self.summary {
            let _ = writeln!(o, "<p>{}</p>", esc(s));
        }
        o.push_str("<div style=\"display:flex;gap:2rem;flex-wrap:wrap;align-items:flex-start\">");
        o.push_str("<table class=\"plain\"><tr><th>Layer</th><th>Elements</th></tr>");
        for (l, n) in &self.layers {
            let _ = write!(o, "<tr><td>{}</td><td>{n}</td></tr>", esc(l));
        }
        o.push_str("</table><table class=\"plain\"><tr><th>Relationship</th><th>Number</th></tr>");
        for (k, n) in &self.kinds {
            let _ = write!(o, "<tr><td>{}</td><td>{n}</td></tr>", esc(k));
        }
        o.push_str("</table></div>\n</div>\n");

        // Views.
        let _ = writeln!(o, "<h2 id=\"views\">Views ({})</h2>", self.views.len());
        let mut folder = None;
        for (i, v) in self.views.iter().enumerate() {
            if folder != Some(&v.folder) && !v.folder.is_empty() {
                let _ = writeln!(o, "<p class=\"meta\">{}</p>", esc(&v.folder));
            }
            folder = Some(&v.folder);
            view(&mut o, v, i, figure);
        }

        // Matrices.
        if !self.matrices.is_empty() {
            let _ = writeln!(
                o,
                "<h2 id=\"matrices\">Matrices ({})</h2>",
                self.matrices.len()
            );
            o.push_str("<div class=\"prose\"><p>The table lists every matrix the model gives. Each family has its own purpose.</p>\n<table class=\"plain\"><tr><th>Family</th><th>Matrix</th><th>Size</th><th>Marks</th><th>Findings</th></tr>\n");
            for m in &self.matrices {
                let _ = writeln!(
                    o,
                    "<tr><td>{}</td><td><a href=\"#{}\">{}</a></td><td>{} × {}</td><td>{}</td><td>{}</td></tr>",
                    m.family.name(),
                    m.anchor,
                    esc(&m.title),
                    m.rows.len(),
                    m.cols.len(),
                    m.cells.len(),
                    m.findings.len()
                );
            }
            o.push_str("</table></div>\n");
            let mut fam = None;
            for m in &self.matrices {
                if fam != Some(m.family) {
                    let _ = writeln!(
                        o,
                        "<h3 id=\"fam-{f:?}\" style=\"margin-top:2.6rem\">{}</h3><p class=\"prose\">{}</p>",
                        m.family.name(),
                        esc(m.family.about()),
                        f = m.family
                    );
                    fam = Some(m.family);
                }
                matrix(&mut o, m);
            }
        }

        // Catalogue.
        let _ = writeln!(
            o,
            "<h2 id=\"catalogue\">Element catalogue ({})</h2>\n<p class=\"prose\">Every element in the model, by layer and type, with its description, the views it appears in and its relationships.</p>",
            self.catalogue.len()
        );
        o.push_str("<table class=\"plain cat\"><tr><th>Element</th><th>Type</th><th>Layer</th><th>Description</th><th>Views</th></tr>\n");
        for e in &self.catalogue {
            let views: Vec<String> = e
                .views
                .iter()
                .map(|(a, n)| format!("<a href=\"#{a}\">{}</a>", esc(n)))
                .collect();
            let rels = if e.relations.is_empty() {
                String::new()
            } else {
                format!(
                    "<details><summary>{} relationship{}</summary><ul class=\"says\">{}</ul></details>",
                    e.relations.len(),
                    if e.relations.len() == 1 { "" } else { "s" },
                    e.relations
                        .iter()
                        .map(|r| format!("<li>{}</li>", esc(r)))
                        .collect::<String>()
                )
            };
            let _ = writeln!(
                o,
                "<tr id=\"{}\"><td>{}</td><td>{}</td><td>{}</td><td>{}{}</td><td>{}</td></tr>",
                e.anchor,
                esc(&e.name),
                esc(&e.kind),
                esc(&e.layer),
                if e.description.is_empty() {
                    "<span class=\"find\">No description.</span>".to_string()
                } else {
                    esc(&e.description)
                },
                rels,
                if views.is_empty() {
                    "<span class=\"find\">None</span>".to_string()
                } else {
                    views.join(", ")
                }
            );
        }
        o.push_str("</table>\n");

        // Gaps.
        if !self.gaps.is_empty() {
            o.push_str("<h2 id=\"open\">What is still open</h2>\n<div class=\"prose\"><ul>\n");
            for g in &self.gaps {
                let _ = writeln!(o, "<li>{}</li>", esc(g));
            }
            o.push_str("</ul></div>\n");
        }
        o.push_str("</main></body></html>\n");
        o
    }

    fn nav(&self, o: &mut String) {
        o.push_str("<nav>\n<a class=\"n1\" href=\"#top\">Contents</a>\n");
        o.push_str("<a class=\"n2\" href=\"#about\">About this report</a>\n<a class=\"n2\" href=\"#glance\">The model at a glance</a>\n");
        let _ = writeln!(
            o,
            "<a class=\"n1\" href=\"#views\">Views ({})</a>",
            self.views.len()
        );
        for v in &self.views {
            let _ = writeln!(
                o,
                "<a class=\"n2\" href=\"#{}\">{}</a>",
                v.anchor,
                esc(&v.name)
            );
        }
        if !self.matrices.is_empty() {
            let _ = writeln!(
                o,
                "<a class=\"n1\" href=\"#matrices\">Matrices ({})</a>",
                self.matrices.len()
            );
            let mut fam: Option<Family> = None;
            for m in &self.matrices {
                if fam != Some(m.family) {
                    let _ = writeln!(
                        o,
                        "<a class=\"n2\" href=\"#fam-{:?}\">{}</a>",
                        m.family,
                        m.family.name()
                    );
                    fam = Some(m.family);
                }
                let _ = writeln!(
                    o,
                    "<a class=\"n3\" href=\"#{}\">{}</a>",
                    m.anchor,
                    esc(&m.title)
                );
            }
        }
        o.push_str("<a class=\"n1\" href=\"#catalogue\">Element catalogue</a>\n");
        if !self.gaps.is_empty() {
            o.push_str("<a class=\"n1\" href=\"#open\">What is still open</a>\n");
        }
        o.push_str("</nav>\n");
    }
}

fn paras(s: &str) -> String {
    s.split("\n\n")
        .filter(|p| !p.trim().is_empty())
        .map(|p| {
            format!(
                "<p style=\"margin:.2rem 0\">{}</p>",
                esc(p.trim()).replace('\n', "<br>")
            )
        })
        .collect()
}

fn view(o: &mut String, v: &ViewPart, i: usize, figure: &dyn Fn(&ObjectId) -> Option<String>) {
    let _ = writeln!(o, "<section class=\"view\" id=\"{}\">", v.anchor);
    let _ = writeln!(o, "<h3>{}</h3>", esc(&v.name));
    o.push_str("<div class=\"prose\">");
    if let Some(vp) = &v.viewpoint {
        let _ = write!(o, "<span class=\"chip\">{} viewpoint</span>", esc(vp));
    }
    let _ = writeln!(
        o,
        "<span class=\"chip\">{} elements</span>",
        v.elements.len()
    );
    if !v.note.is_empty() {
        let _ = writeln!(
            o,
            "<blockquote><span class=\"who\">The author's description</span>{}</blockquote>",
            paras(&v.note)
        );
    }
    for p in &v.about {
        let _ = writeln!(o, "<p>{}</p>", esc(p));
    }
    if !v.answers.is_empty() {
        o.push_str("<p>It helps to answer:</p><ul>");
        for a in &v.answers {
            let _ = write!(o, "<li>{}</li>", esc(a));
        }
        o.push_str("</ul>\n");
    }
    o.push_str("</div>\n");
    if let Some(svg) = figure(&v.id) {
        let svg = crate::scoped_svg(&svg, &format!("v{i}"));
        let wide = svg_width(&svg).is_some_and(|w| w > 1400.0);
        let _ = writeln!(
            o,
            "<figure{}>{}<figcaption>Figure {}. {}</figcaption></figure>",
            if wide { " class=\"wide\"" } else { "" },
            svg,
            i + 1,
            esc(&v.name)
        );
    }
    o.push_str("<div class=\"prose\">");
    if !v.matrices.is_empty() {
        let links: Vec<String> = v
            .matrices
            .iter()
            .map(|(a, t)| format!("<a href=\"#{a}\">{}</a>", esc(t)))
            .collect();
        let _ = writeln!(
            o,
            "<p class=\"meta\">The same relationships as matrices: {}.</p>",
            links.join("; ")
        );
    }
    if !v.says.is_empty() {
        let _ = writeln!(
            o,
            "<details><summary>What the view says ({} statements)</summary><ul class=\"says\">{}</ul></details>",
            v.says.len(),
            v.says.iter().map(|s| format!("<li>{}</li>", esc(s))).collect::<String>()
        );
    }
    if !v.not_drawn.is_empty() {
        let _ = writeln!(
            o,
            "<details><summary>In the model but not drawn here ({})</summary><ul class=\"says\">{}</ul></details>",
            v.not_drawn.len(),
            v.not_drawn.iter().map(|s| format!("<li>{}</li>", esc(s))).collect::<String>()
        );
    }
    o.push_str("</div></section>\n");
}

fn svg_width(svg: &str) -> Option<f64> {
    let head = &svg[..svg.find('>')?];
    let at = head.find(" width=\"")? + 8;
    head[at..].split('"').next()?.parse().ok()
}

fn matrix(o: &mut String, m: &Grid) {
    let _ = writeln!(o, "<section class=\"matrix\" id=\"{}\">", m.anchor);
    let _ = writeln!(o, "<h3>{}</h3><div class=\"prose\">", esc(&m.title));
    for p in &m.about {
        let _ = writeln!(o, "<p>{}</p>", esc(p));
    }
    if !m.findings.is_empty() {
        o.push_str("<ul>");
        for f in &m.findings {
            let _ = write!(o, "<li class=\"find\">{}</li>", esc(f));
        }
        o.push_str("</ul>");
    }
    o.push_str("</div>\n");
    let box_id = format!("{}-box", m.anchor);
    let _ = writeln!(
        o,
        "<div id=\"{b}\"><div class=\"tools\"><input type=\"search\" placeholder=\"Find a row\" oninput=\"mxFilter('{b}')\"><label><input type=\"checkbox\" onchange=\"mxFilter('{b}')\"> Only rows with a mark</label><button onclick=\"mxCsv('{b}','{n}')\">Download CSV</button></div>",
        b = box_id,
        n = esc(&m.anchor)
    );
    o.push_str("<div class=\"mx-wrap\"><table class=\"mx\"><thead><tr>");
    let _ = write!(
        o,
        "<th class=\"corner\" data-name=\"{r} \\ {c}\">{r} ↓ &nbsp; {c} →</th>",
        r = esc(&m.row_label),
        c = esc(&m.col_label)
    );
    for c in &m.cols {
        let name = esc(&c.name);
        let inner = match &c.link {
            Some(a) => format!("<a href=\"#{a}\">{name}</a>"),
            None => name.clone(),
        };
        let _ = write!(
            o,
            "<th data-name=\"{name}\" title=\"{name} ({})\"><span class=\"v\">{inner}</span></th>",
            esc(&c.kind)
        );
    }
    o.push_str("</tr></thead><tbody>\n");
    let mut last_kind = None;
    for (x, r) in m.rows.iter().enumerate() {
        let group = last_kind.is_some() && last_kind != Some(&r.kind);
        last_kind = Some(&r.kind);
        let name = esc(&r.name);
        let inner = match &r.link {
            Some(a) => format!("<a href=\"#{a}\">{name}</a>"),
            None => name.clone(),
        };
        let _ = write!(
            o,
            "<tr{}><th data-name=\"{name}\" title=\"{name} ({k})\">{inner}<small>{k}</small></th>",
            if group { " class=\"group\"" } else { "" },
            k = esc(&r.kind)
        );
        for y in 0..m.cols.len() {
            match m.cells.get(&(x, y)) {
                Some(c) => {
                    let _ = write!(
                        o,
                        "<td class=\"m\" title=\"{}\">{}</td>",
                        esc(&c.note),
                        esc(&c.mark)
                    );
                }
                None => o.push_str("<td></td>"),
            }
        }
        o.push_str("</tr>\n");
    }
    o.push_str("</tbody></table></div></div>\n");
    let legend: Vec<String> = m
        .legend
        .iter()
        .map(|(k, v)| format!("<b>{}</b>{}", esc(k), esc(v)))
        .collect();
    if !legend.is_empty() {
        let _ = writeln!(o, "<p class=\"legend\">{}</p>", legend.join(" &nbsp; "));
    }
    o.push_str("</section>\n");
}
