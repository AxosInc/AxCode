
pub mod cjk;
mod docx;
pub mod fonts;
mod pptx;
mod shared;
pub mod xlsx;

pub use shared::{PageScene, Skipped};

use anyhow::Result;

use fonts::FontPacks;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Document,
    Spreadsheet,
    Presentation,
}

impl Kind {
    pub fn of(path: &str) -> Option<Kind> {
        match path.rsplit('.').next()?.to_ascii_lowercase().as_str() {
            "docx" => Some(Kind::Document),
            "xlsx" => Some(Kind::Spreadsheet),
            "pptx" => Some(Kind::Presentation),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageInfo {
    pub width: f64,
    pub height: f64,
    pub hidden: bool,
    pub notes: String,
}

pub enum Document {
    Word(Box<docx::Docx>),
    PowerPoint(Box<pptx::Pptx>),
    Excel(Box<xlsx::Xlsx>),
}

impl Document {
    pub fn open(kind: Kind, bytes: &[u8], packs: &FontPacks, now_serial: Option<f64>) -> Result<Document> {
        Ok(match kind {
            Kind::Document => Document::Word(Box::new(docx::Docx::open(bytes, packs)?)),
            Kind::Presentation => Document::PowerPoint(Box::new(pptx::Pptx::open(bytes, packs)?)),
            Kind::Spreadsheet => Document::Excel(Box::new(xlsx::Xlsx::open(bytes, packs, now_serial)?)),
        })
    }

    pub fn kind(&self) -> Kind {
        match self {
            Document::Word(_) => Kind::Document,
            Document::PowerPoint(_) => Kind::Presentation,
            Document::Excel(_) => Kind::Spreadsheet,
        }
    }

    pub fn pages(&self) -> Vec<PageInfo> {
        match self {
            Document::Word(d) => d.pages(),
            Document::PowerPoint(p) => p.pages(),
            Document::Excel(_) => Vec::new(),
        }
    }

    pub fn scene(&self, page: usize) -> Result<PageScene> {
        match self {
            Document::Word(d) => d.scene(page),
            Document::PowerPoint(p) => p.scene(page),
            Document::Excel(_) => anyhow::bail!("a workbook draws frames, not pages"),
        }
    }

    pub fn wants_cjk(&self) -> bool {
        match self {
            Document::Word(d) => d.wants_cjk,
            Document::PowerPoint(p) => p.wants_cjk,
            Document::Excel(x) => x.wants_cjk,
        }
    }
}

fn cjk_requested(script: &str) -> bool {
    script.starts_with("cjk")
}