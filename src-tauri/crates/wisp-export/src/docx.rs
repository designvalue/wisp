//! DOCX through docx-rs. Word, Pages and LibreOffice shape complex scripts
//! themselves, so text is written as-is.

use crate::doc::{Block, Doc};
use crate::{ExportError, Result};
use docx_rs::{
    AlignmentType, Docx, Footer, LineSpacing, Paragraph, Run, Shading, ShdType, SpecialIndentType, Table, TableCell,
    TableRow, WidthType,
};

const GREY: &str = "6B6B6B";

fn para(text: &str) -> Paragraph {
    Paragraph::new().add_run(Run::new().add_text(text)).line_spacing(LineSpacing::new().after(120))
}

fn heading(text: &str, size: usize) -> Paragraph {
    Paragraph::new()
        .add_run(Run::new().add_text(text).bold().size(size))
        .line_spacing(LineSpacing::new().before(240).after(100))
        .keep_next(true)
}

fn bullet(text: &str) -> Paragraph {
    Paragraph::new()
        .add_run(Run::new().add_text(format!("•\t{text}")))
        .indent(Some(360), Some(SpecialIndentType::Hanging(360)), None, None)
        .line_spacing(LineSpacing::new().after(60))
}

fn cell(text: &str, header: bool, width: usize) -> TableCell {
    let run = Run::new().add_text(text).size(18);
    let c = TableCell::new()
        .add_paragraph(Paragraph::new().add_run(if header { run.bold() } else { run }))
        .width(width, WidthType::Dxa);
    if header {
        c.shading(Shading::new().shd_type(ShdType::Clear).fill("EFEFEF"))
    } else {
        c
    }
}

pub fn render(doc: &Doc) -> Result<Vec<u8>> {
    // A4 text width with 2 cm margins ≈ 9638 twips.
    const TEXT_WIDTH: f32 = 9638.0;
    let mut d = Docx::new()
        .default_size(21)
        .footer(Footer::new().add_paragraph(
            Paragraph::new().add_run(Run::new().add_text(&doc.footer).size(15).color(GREY)).align(AlignmentType::Left),
        ));
    d = d.add_paragraph(Paragraph::new().add_run(Run::new().add_text(&doc.title).bold().size(36)).line_spacing(LineSpacing::new().after(80)));
    if !doc.subtitle.is_empty() {
        d = d.add_paragraph(Paragraph::new().add_run(Run::new().add_text(&doc.subtitle).size(19).color(GREY)).line_spacing(LineSpacing::new().after(240)));
    }
    for s in &doc.sections {
        if let Some(h) = &s.heading {
            d = d.add_paragraph(heading(h, 26));
        }
        for b in &s.blocks {
            match b {
                Block::Para { text } => d = d.add_paragraph(para(text)),
                Block::Note { text } => {
                    d = d.add_paragraph(Paragraph::new().add_run(Run::new().add_text(text).size(17).color(GREY)).line_spacing(LineSpacing::new().after(120)))
                }
                Block::Bullets { items } => {
                    for i in items {
                        d = d.add_paragraph(bullet(i));
                    }
                }
                Block::Table { header, rows, widths } => {
                    let total: f32 = widths.iter().sum::<f32>().max(1.0);
                    let w: Vec<usize> = widths.iter().map(|x| (x / total * TEXT_WIDTH) as usize).collect();
                    let mut trs = vec![TableRow::new(header.iter().zip(&w).map(|(h, w)| cell(h, true, *w)).collect())];
                    for r in rows {
                        trs.push(TableRow::new(r.iter().zip(&w).map(|(c, w)| cell(c, false, *w)).collect()));
                    }
                    d = d.add_table(Table::new(trs).set_grid(w.clone()).width(TEXT_WIDTH as usize, WidthType::Dxa));
                    d = d.add_paragraph(Paragraph::new());
                }
                Block::Lines { lines } => {
                    for l in lines {
                        let mut p = Paragraph::new().line_spacing(LineSpacing::new().after(80));
                        if let Some(t) = &l.time {
                            p = p.add_run(Run::new().add_text(format!("{t}  ")).size(17).color(GREY));
                        }
                        if let Some(s) = &l.speaker {
                            p = p.add_run(Run::new().add_text(format!("{s}: ")).bold());
                        }
                        d = d.add_paragraph(p.add_run(Run::new().add_text(&l.text)));
                    }
                }
            }
        }
    }
    let mut out = std::io::Cursor::new(Vec::new());
    d.build().pack(&mut out).map_err(|e| ExportError::Other(format!("DOCX: {e}")))?;
    Ok(out.into_inner())
}
