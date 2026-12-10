//! OmniGraffle keeps shape text and notes as RTF. Motif needs the plain
//! words, and writes plain words back as the smallest RTF OmniGraffle
//! accepts.

/// The plain text of an RTF string. Font and colour tables, pictures and
/// other destinations are skipped; `\par` and `\line` become new lines.
pub fn to_plain(rtf: &str) -> String {
    if !rtf.trim_start().starts_with("{\\rtf") {
        return rtf.to_string();
    }
    let mut out = String::new();
    // Per group: whether its text is skipped.
    let mut skip: Vec<bool> = vec![false];
    let mut uc_skip = 1usize;
    let mut pending_skip = 0usize;
    let mut chars = rtf.chars().peekable();
    let mut group_start = false;
    let mut high: Option<u32> = None;
    while let Some(c) = chars.next() {
        let skipping = *skip.last().unwrap_or(&false);
        match c {
            '{' => {
                skip.push(skipping);
                group_start = true;
                continue;
            }
            '}' => {
                skip.pop();
                if skip.is_empty() {
                    break;
                }
            }
            '\\' => {
                let Some(&n) = chars.peek() else { break };
                if !n.is_ascii_alphabetic() {
                    chars.next();
                    match n {
                        '\'' => {
                            let h: String = chars.by_ref().take(2).collect();
                            if pending_skip > 0 {
                                pending_skip -= 1;
                            } else if !skipping {
                                if let Ok(b) = u8::from_str_radix(&h, 16) {
                                    out.push(cp1252(b));
                                }
                            }
                        }
                        '*' => {
                            if let Some(s) = skip.last_mut() {
                                *s = true;
                            }
                        }
                        '\n' | '\r' if !skipping => out.push('\n'),
                        '~' if !skipping => out.push('\u{a0}'),
                        '-' | '_' => {}
                        other if !skipping => out.push(other),
                        _ => {}
                    }
                    group_start = false;
                    continue;
                }
                let mut word = String::new();
                while let Some(&a) = chars.peek() {
                    if a.is_ascii_alphabetic() {
                        word.push(a);
                        chars.next();
                    } else {
                        break;
                    }
                }
                let mut arg = String::new();
                if chars.peek() == Some(&'-') {
                    arg.push('-');
                    chars.next();
                }
                while let Some(&d) = chars.peek() {
                    if d.is_ascii_digit() {
                        arg.push(d);
                        chars.next();
                    } else {
                        break;
                    }
                }
                if chars.peek() == Some(&' ') {
                    chars.next();
                }
                let n: Option<i64> = arg.parse().ok();
                let destination = matches!(
                    word.as_str(),
                    "fonttbl"
                        | "colortbl"
                        | "expandedcolortbl"
                        | "stylesheet"
                        | "info"
                        | "pict"
                        | "listtable"
                        | "listoverridetable"
                        | "header"
                        | "footer"
                        | "NeXTGraphic"
                );
                if destination && group_start {
                    if let Some(s) = skip.last_mut() {
                        *s = true;
                    }
                }
                group_start = false;
                if skipping || destination {
                    continue;
                }
                match word.as_str() {
                    "par" | "line" => out.push('\n'),
                    "tab" => out.push('\t'),
                    "uc" => uc_skip = n.unwrap_or(1).max(0) as usize,
                    "u" => {
                        if let Some(mut v) = n {
                            if v < 0 {
                                v += 65536;
                            }
                            let v = v as u32;
                            if (0xd800..0xdc00).contains(&v) {
                                high = Some(v);
                            } else if let (Some(h), true) =
                                (high.take(), (0xdc00..0xe000).contains(&v))
                            {
                                let ch = 0x10000 + ((h - 0xd800) << 10) + (v - 0xdc00);
                                out.extend(char::from_u32(ch));
                            } else if let Some(ch) = char::from_u32(v) {
                                out.push(ch);
                            }
                            pending_skip = uc_skip;
                        }
                    }
                    "emdash" => out.push('\u{2014}'),
                    "endash" => out.push('\u{2013}'),
                    "lquote" => out.push('\u{2018}'),
                    "rquote" => out.push('\u{2019}'),
                    "ldblquote" => out.push('\u{201c}'),
                    "rdblquote" => out.push('\u{201d}'),
                    "bullet" => out.push('\u{2022}'),
                    _ => {}
                }
                continue;
            }
            '\n' | '\r' => {}
            other => {
                group_start = false;
                if skipping {
                    continue;
                }
                if pending_skip > 0 {
                    pending_skip -= 1;
                    continue;
                }
                out.push(other);
            }
        }
    }
    out.trim_matches(|c: char| c == '\n' || c == ' ')
        .to_string()
}

/// Windows-1252, the code page OmniGraffle's `\'xx` escapes use.
fn cp1252(b: u8) -> char {
    const HIGH: [char; 32] = [
        '\u{20ac}', '\u{81}', '\u{201a}', '\u{192}', '\u{201e}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{2c6}', '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{8d}', '\u{17d}',
        '\u{8f}', '\u{90}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}',
        '\u{2014}', '\u{2dc}', '\u{2122}', '\u{161}', '\u{203a}', '\u{153}', '\u{9d}', '\u{17e}',
        '\u{178}',
    ];
    match b {
        0x80..=0x9f => HIGH[(b - 0x80) as usize],
        _ => b as char,
    }
}

/// How text sits in a shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Centre,
    Right,
}

/// Plain text as RTF in OmniGraffle's own style: Helvetica, one colour.
pub fn from_plain(text: &str, size: f64, align: Align, rgb: (u8, u8, u8)) -> String {
    let mut body = String::new();
    for c in text.chars() {
        match c {
            '\\' => body.push_str("\\\\"),
            '{' => body.push_str("\\{"),
            '}' => body.push_str("\\}"),
            '\n' => body.push_str("\\\n"),
            '\t' => body.push_str("\\tab "),
            c if (c as u32) < 0x80 => body.push(c),
            c => {
                let mut units = [0u16; 2];
                for u in c.encode_utf16(&mut units) {
                    body.push_str(&format!("\\uc0\\u{} ", *u as i16));
                }
            }
        }
    }
    let q = match align {
        Align::Left => "ql",
        Align::Centre => "qc",
        Align::Right => "qr",
    };
    let size = (size * 2.0).round() as i64;
    format!(
        "{{\\rtf1\\ansi\\ansicpg1252\\cocoartf2580\n\\cocoatextscaling0\\cocoaplatform0{{\\fonttbl\\f0\\fswiss\\fcharset0 Helvetica;}}\n{{\\colortbl;\\red255\\green255\\blue255;\\red{}\\green{}\\blue{};}}\n\\pard\\tx560\\tx1120\\tx1680\\tx2240\\tx2800\\tx3360\\tx3920\\tx4480\\tx5040\\tx5600\\tx6160\\tx6720\\pardirnatural\\{q}\\partightenfactor0\n\n\\f0\\fs{size} \\cf2 {body}}}",
        rgb.0, rgb.1, rgb.2
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_omnigraffle_text() {
        let rtf = "{\\rtf1\\ansi\\ansicpg1252\\cocoartf1038\\cocoasubrtf360\n{\\fonttbl\\f0\\fswiss\\fcharset0 Helvetica;}\n{\\colortbl;\\red255\\green255\\blue255;}\n\\pard\\tx560\\qc\\pardirnatural\n\n\\f0\\fs24 \\cf0 Customer\\\nPortal \\'96 web\\uc0\\u8217 s}";
        assert_eq!(to_plain(rtf), "Customer\nPortal \u{2013} web\u{2019}s");
    }

    #[test]
    fn writes_text_that_reads_back() {
        for t in [
            "Plain",
            "Two\nlines",
            "Braces {x} \\ and caf\u{e9} \u{1f600}",
        ] {
            let rtf = from_plain(t, 12.0, Align::Centre, (0, 0, 0));
            assert_eq!(to_plain(&rtf), t, "{rtf}");
        }
    }

    #[test]
    fn plain_text_passes_through() {
        assert_eq!(to_plain("Just words"), "Just words");
    }
}
