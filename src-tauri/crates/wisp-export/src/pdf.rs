//! PDF through Typst, used as a library. The document is handed to the
//! template as JSON (`/data.json`), so meeting text is always data and is
//! never parsed as Typst markup. Fonts come from the system (nothing is
//! bundled); Typst falls back across them, so Tamil, Devanagari, CJK and
//! Latin all render with proper shaping.

use crate::doc::Doc;
use crate::{ExportError, Result};
use std::sync::OnceLock;
use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst_layout::PagedDocument;
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_kit::fonts::FontStore;

const TEMPLATE: &str = r##"
#let d = json("/data.json")
#set document(title: d.title)
#set page(
  paper: "a4",
  margin: (x: 2cm, top: 2cm, bottom: 2.2cm),
  footer: context [
    #set text(size: 7.5pt, fill: luma(120))
    #d.footer
    #h(1fr)
    #counter(page).display("1 / 1", both: true)
  ],
)
#set text(
  font: ("Helvetica Neue", "Helvetica", "Arial", "Segoe UI", "Noto Sans", "DejaVu Sans", "Liberation Sans"),
  size: 10pt,
  lang: "en",
)
#set par(justify: false, leading: 0.62em)
#show heading: it => block(above: 1.3em, below: 0.6em, text(size: 12.5pt, weight: "bold", it.body))

// Tamil, Devanagari and other scripts reach below the baseline: size the
// title by the font's full ascender and descender so the date never overlaps.
#block(below: 0.6em, text(size: 18pt, weight: "bold", top-edge: "ascender", bottom-edge: "descender", d.title))
#if d.subtitle != "" { block(below: 1.2em, text(size: 9.5pt, fill: luma(100), d.subtitle)) }

#for s in d.sections {
  if s.heading != none { heading(level: 1, s.heading) }
  for b in s.blocks {
    if b.kind == "para" {
      par(b.text)
    } else if b.kind == "note" {
      block(above: 0.6em, below: 0.8em, text(size: 8.5pt, fill: luma(110), b.text))
    } else if b.kind == "bullets" {
      list(..b.items.map(i => [#i]))
    } else if b.kind == "table" {
      let total = b.widths.sum()
      table(
        columns: b.widths.map(w => w / total * 100%),
        inset: 5pt,
        stroke: 0.5pt + luma(200),
        fill: (_, y) => if y == 0 { luma(240) } else { none },
        ..b.header.map(h => text(weight: "bold", size: 9pt, h)),
        ..b.rows.flatten().map(c => text(size: 9pt, c)),
      )
    } else if b.kind == "lines" {
      for l in b.lines {
        block(above: 0.45em, below: 0.45em, breakable: true, grid(
          columns: (if l.time != none { 3.4em } else { 0em }, 1fr),
          column-gutter: if l.time != none { 0.8em } else { 0em },
          if l.time != none { text(size: 8.5pt, fill: luma(120), l.time) },
          [#if l.speaker != none { text(weight: "bold", l.speaker + ": ") }#l.text],
        ))
      }
    }
  }
}
"##;

struct Fonts {
    store: FontStore,
}

fn fonts() -> &'static Fonts {
    static FONTS: OnceLock<Fonts> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut store = FontStore::new();
        store.extend(typst_kit::fonts::system());
        Fonts { store }
    })
}

struct DocWorld {
    library: LazyHash<Library>,
    main: FileId,
    data: FileId,
    source: Source,
    json: Bytes,
}

impl World for DocWorld {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }
    fn book(&self) -> &LazyHash<FontBook> {
        fonts().store.book()
    }
    fn main(&self) -> FileId {
        self.main
    }
    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main {
            Ok(self.source.clone())
        } else {
            Err(FileError::AccessDenied)
        }
    }
    fn file(&self, id: FileId) -> FileResult<Bytes> {
        if id == self.data {
            Ok(self.json.clone())
        } else {
            Err(FileError::AccessDenied)
        }
    }
    fn font(&self, index: usize) -> Option<Font> {
        fonts().store.font(index)
    }
    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        None
    }
}

fn file_id(path: &str) -> Result<FileId> {
    let vpath = VirtualPath::new(path).map_err(|e| ExportError::Other(format!("{e:?}")))?;
    Ok(RootedPath::new(VirtualRoot::Project, vpath).intern())
}

pub fn render(doc: &Doc) -> Result<Vec<u8>> {
    if fonts().store.book().families().next().is_none() {
        return Err(ExportError::Other("No fonts were found on this computer, so a PDF can't be made.".into()));
    }
    let main = file_id("/main.typ")?;
    let world = DocWorld {
        library: LazyHash::new(Library::default()),
        main,
        data: file_id("/data.json")?,
        source: Source::new(main, TEMPLATE.to_string()),
        json: Bytes::new(serde_json::to_vec(doc)?),
    };
    let document: PagedDocument = typst::compile(&world)
        .output
        .map_err(|errs| ExportError::Other(format!("PDF layout failed: {}", errs.iter().map(|e| e.message.to_string()).collect::<Vec<_>>().join("; "))))?;
    typst_pdf::pdf(&document, &typst_pdf::PdfOptions::default())
        .map_err(|errs| ExportError::Other(format!("PDF export failed: {}", errs.iter().map(|e| e.message.to_string()).collect::<Vec<_>>().join("; "))))
}
