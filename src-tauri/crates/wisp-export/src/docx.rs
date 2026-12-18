//! DOCX (Office Open XML), written directly: a small WordprocessingML package
//! with the parts Word, Pages and LibreOffice need. Word and the others shape
//! complex scripts themselves, so text is written as-is. This replaced
//! docx-rs, whose zip 8 dependency had open security advisories.

use std::fmt::Write as _;
use std::io::Write;

use crate::doc::{Block, Doc};
use crate::Result;

const GREY: &str = "6B6B6B";
/// A4 with 2 cm margins, in twentieths of a point.
const PAGE_W: u32 = 11906;
const PAGE_H: u32 = 16838;
const MARGIN: u32 = 1134;
const TEXT_WIDTH: u32 = PAGE_W - 2 * MARGIN;

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;

/// Text safe inside XML: escaped, without characters XML 1.0 forbids.
fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) < 0x20 || c == '\u{FFFE}' || c == '\u{FFFF}' => {}
            c => out.push(c),
        }
    }
    out
}

#[derive(Default, Clone, Copy)]
struct Style {
    bold: bool,
    /// Half-points.
    size: Option<u32>,
    grey: bool,
}

/// One run: tabs and line breaks become their own elements.
fn run(out: &mut String, text: &str, st: Style) {
    out.push_str("<w:r>");
    if st.bold || st.size.is_some() || st.grey {
        out.push_str("<w:rPr>");
        if st.bold {
            out.push_str("<w:b/><w:bCs/>");
        }
        if st.grey {
            let _ = write!(out, r#"<w:color w:val="{GREY}"/>"#);
        }
        if let Some(sz) = st.size {
            let _ = write!(out, r#"<w:sz w:val="{sz}"/><w:szCs w:val="{sz}"/>"#);
        }
        out.push_str("</w:rPr>");
    }
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            out.push_str("<w:br/>");
        }
        for (j, part) in line.split('\t').enumerate() {
            if j > 0 {
                out.push_str("<w:tab/>");
            }
            if !part.is_empty() {
                let _ = write!(out, r#"<w:t xml:space="preserve">{}</w:t>"#, esc(part));
            }
        }
    }
    out.push_str("</w:r>");
}

#[derive(Default)]
struct Para {
    before: u32,
    after: u32,
    keep_next: bool,
    hanging: Option<u32>,
}

fn para(out: &mut String, p: &Para, runs: &[(&str, Style)]) {
    out.push_str("<w:p><w:pPr>");
    if p.keep_next {
        out.push_str("<w:keepNext/>");
    }
    let _ = write!(out, r#"<w:spacing w:before="{}" w:after="{}"/>"#, p.before, p.after);
    if let Some(h) = p.hanging {
        let _ = write!(out, r#"<w:ind w:left="{h}" w:hanging="{h}"/>"#);
    }
    out.push_str("</w:pPr>");
    for (text, st) in runs {
        run(out, text, *st);
    }
    out.push_str("</w:p>");
}

fn table(out: &mut String, header: &[String], rows: &[Vec<String>], widths: &[f32]) {
    let total: f32 = widths.iter().sum::<f32>().max(1.0);
    let w: Vec<u32> = widths.iter().map(|x| (x / total * TEXT_WIDTH as f32) as u32).collect();
    let _ = write!(
        out,
        r#"<w:tbl><w:tblPr><w:tblW w:w="{TEXT_WIDTH}" w:type="dxa"/><w:tblBorders>{b}</w:tblBorders><w:tblLayout w:type="fixed"/></w:tblPr><w:tblGrid>"#,
        b = ["top", "left", "bottom", "right", "insideH", "insideV"]
            .iter()
            .map(|e| format!(r#"<w:{e} w:val="single" w:sz="4" w:space="0" w:color="BFBFBF"/>"#))
            .collect::<String>()
    );
    for x in &w {
        let _ = write!(out, r#"<w:gridCol w:w="{x}"/>"#);
    }
    out.push_str("</w:tblGrid>");
    let mut row = |cells: &[String], head: bool| {
        out.push_str(if head { "<w:tr><w:trPr><w:tblHeader/></w:trPr>" } else { "<w:tr>" });
        for (i, width) in w.iter().enumerate() {
            let text = cells.get(i).map(String::as_str).unwrap_or("");
            let _ = write!(out, r#"<w:tc><w:tcPr><w:tcW w:w="{width}" w:type="dxa"/>"#);
            if head {
                out.push_str(r#"<w:shd w:val="clear" w:color="auto" w:fill="EFEFEF"/>"#);
            }
            out.push_str("</w:tcPr>");
            para(out, &Para::default(), &[(text, Style { bold: head, size: Some(18), grey: false })]);
            out.push_str("</w:tc>");
        }
        out.push_str("</w:tr>");
    };
    row(header, true);
    for r in rows {
        row(r, false);
    }
    out.push_str("</w:tbl>");
}

fn document(doc: &Doc) -> String {
    let mut b = String::new();
    let plain = Style::default();
    let grey = |size| Style { grey: true, size: Some(size), bold: false };
    para(&mut b, &Para { after: 80, ..Default::default() }, &[(&doc.title, Style { bold: true, size: Some(36), grey: false })]);
    if !doc.subtitle.is_empty() {
        para(&mut b, &Para { after: 240, ..Default::default() }, &[(&doc.subtitle, grey(19))]);
    }
    for s in &doc.sections {
        if let Some(h) = &s.heading {
            para(&mut b, &Para { before: 240, after: 100, keep_next: true, hanging: None }, &[(h, Style { bold: true, size: Some(26), grey: false })]);
        }
        for block in &s.blocks {
            match block {
                Block::Para { text } => para(&mut b, &Para { after: 120, ..Default::default() }, &[(text, plain)]),
                Block::Note { text } => para(&mut b, &Para { after: 120, ..Default::default() }, &[(text, grey(17))]),
                Block::Bullets { items } => {
                    for i in items {
                        para(&mut b, &Para { after: 60, hanging: Some(360), ..Default::default() }, &[(&format!("•\t{i}"), plain)]);
                    }
                }
                Block::Table { header, rows, widths } => {
                    table(&mut b, header, rows, widths);
                    para(&mut b, &Para::default(), &[]);
                }
                Block::Lines { lines } => {
                    for l in lines {
                        let time = l.time.as_ref().map(|t| format!("{t}  "));
                        let speaker = l.speaker.as_ref().map(|s| format!("{s}: "));
                        let mut runs: Vec<(&str, Style)> = Vec::new();
                        if let Some(t) = &time {
                            runs.push((t, grey(17)));
                        }
                        if let Some(s) = &speaker {
                            runs.push((s, Style { bold: true, ..plain }));
                        }
                        runs.push((&l.text, plain));
                        para(&mut b, &Para { after: 80, ..Default::default() }, &runs);
                    }
                }
            }
        }
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document {NS}><w:body>{b}<w:sectPr><w:footerReference w:type="default" r:id="rIdFooter"/><w:pgSz w:w="{PAGE_W}" w:h="{PAGE_H}"/><w:pgMar w:top="{MARGIN}" w:right="{MARGIN}" w:bottom="{MARGIN}" w:left="{MARGIN}" w:header="709" w:footer="709" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    )
}

fn footer(doc: &Doc) -> String {
    let mut f = String::new();
    para(&mut f, &Para::default(), &[(&doc.footer, Style { grey: true, size: Some(15), bold: false })]);
    format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:ftr {NS}>{f}</w:ftr>"#)
}

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/footer1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/></Types>"#;

const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;

const DOC_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdStyles" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rIdFooter" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/></Relationships>"#;

/// Default text: 10.5 pt.
const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:docDefaults><w:rPrDefault><w:rPr><w:sz w:val="21"/><w:szCs w:val="21"/></w:rPr></w:rPrDefault><w:pPrDefault/></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style></w:styles>"#;

pub fn render(doc: &Doc) -> Result<Vec<u8>> {
    use zip::write::SimpleFileOptions;
    use zip::CompressionMethod;
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let parts: [(&str, String); 6] = [
        ("[Content_Types].xml", CONTENT_TYPES.into()),
        ("_rels/.rels", ROOT_RELS.into()),
        ("word/_rels/document.xml.rels", DOC_RELS.into()),
        ("word/styles.xml", STYLES.into()),
        ("word/document.xml", document(doc)),
        ("word/footer1.xml", footer(doc)),
    ];
    for (name, body) in parts {
        zw.start_file(name, opts)?;
        zw.write_all(body.as_bytes())?;
    }
    Ok(zw.finish()?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_escaped_and_control_characters_dropped() {
        assert_eq!(esc("a<b & \"c\"\u{1}>"), "a&lt;b &amp; &quot;c&quot;&gt;");
        let mut out = String::new();
        run(&mut out, "•\tone\ntwo", Style::default());
        assert_eq!(out, r#"<w:r><w:t xml:space="preserve">•</w:t><w:tab/><w:t xml:space="preserve">one</w:t><w:br/><w:t xml:space="preserve">two</w:t></w:r>"#);
    }
}
