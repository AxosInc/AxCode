
#![forbid(unsafe_code)]

pub mod cjk;
mod links;

use std::io::{self, Read, Write};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

pub use links::{HyperlinkRegion, link_location, link_url};

pub const PROTOCOL_VERSION: u32 = 1;

pub const MAX_JSON_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_BIN_BYTES: usize = 256 * 1024 * 1024;

pub type Range = [u32; 4];

pub const LAST_CELL: [u32; 2] = [1_048_575, 16_383];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Purpose {
    Read,
    Copy,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PageInfo {
    pub width: f64,
    pub height: f64,
    pub hidden: bool,
    pub notes: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SheetLayout {
    pub width: f64,
    pub height: f64,
    pub frozen_rows: u32,
    pub frozen_cols: u32,
    pub scroll_x: f64,
    pub scroll_y: f64,
    pub used: Option<Range>,
    pub merges: Vec<Range>,
    pub hidden_rows: Vec<[u32; 2]>,
    pub hidden_cols: Vec<[u32; 2]>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GridMeta {
    pub start_row: u32,
    pub start_col: u32,
    pub row_offsets: Vec<f32>,
    pub col_offsets: Vec<f32>,
    pub row_indices: Option<Vec<u32>>,
    pub col_indices: Option<Vec<u32>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellText {
    pub text: String,
    pub literal: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Opened {
    pub pages: Vec<PageInfo>,
    pub sheets: Vec<String>,
    pub wants_cjk: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request {
    Open { doc_id: u64, kind: Kind, cjk_dir: Option<String>, now_serial: Option<f64> },
    Reopen { doc_id: u64, cjk_dir: Option<String>, now_serial: Option<f64> },
    Close { doc_id: u64 },
    RenderPage { doc_id: u64, page: usize, pixel_width: u32, pixel_height: u32, ticket: u64 },
    Layout { doc_id: u64, sheet: usize },
    RenderFrame { doc_id: u64, sheet: usize, viewport: [f64; 4], ratio: f64, pixel_width: u32, pixel_height: u32, ticket: u64 },
    Cells { doc_id: u64, sheet: usize, range: Range, ticket: u64, purpose: Purpose },
    Position { doc_id: u64, sheet: usize, cell: [u32; 2], ticket: u64 },
    Shutdown,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Response {
    Hello { protocol: u32, engine_version: String },
    Opened { doc_id: u64, opened: Opened },
    Failed { doc_id: u64, error: String },
    Page { doc_id: u64, page: usize, ticket: u64, css_width: f64, css_height: f64, pixel_width: u32, pixel_height: u32 },
    PageFailed { doc_id: u64, page: usize, ticket: u64, error: String },
    Layout { doc_id: u64, sheet: usize, layout: Result<SheetLayout, String> },
    Frame {
        doc_id: u64,
        sheet: usize,
        ticket: u64,
        css_width: f64,
        css_height: f64,
        pixel_width: u32,
        pixel_height: u32,
        grid: GridMeta,
        links: Vec<HyperlinkRegion>,
        viewport: [f64; 4],
    },
    FrameFailed { doc_id: u64, sheet: usize, ticket: u64, error: String },
    Cells { doc_id: u64, sheet: usize, range: Range, ticket: u64, cells: Result<Vec<Vec<CellText>>, String> },
    Copied { doc_id: u64, sheet: usize, ticket: u64, copy: Result<(String, String), String> },
    Position { doc_id: u64, sheet: usize, ticket: u64, rect: Result<[f64; 4], String> },
}

pub fn write_frame<W: Write, T: Serialize>(writer: &mut W, msg: &T, payload: &[u8]) -> io::Result<()> {
    let json = serde_json::to_vec(msg).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    if json.len() > MAX_JSON_BYTES || payload.len() > MAX_BIN_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "office protocol frame exceeds size limit"));
    }
    let mut header = [0u8; 8];
    header[0..4].copy_from_slice(&(json.len() as u32).to_le_bytes());
    header[4..8].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    writer.write_all(&header)?;
    writer.write_all(&json)?;
    if !payload.is_empty() {
        writer.write_all(payload)?;
    }
    writer.flush()
}

pub fn read_frame<R: Read, T: DeserializeOwned>(reader: &mut R) -> io::Result<Option<(T, Vec<u8>)>> {
    let mut header = [0u8; 8];
    let mut filled = 0;
    while filled < header.len() {
        match reader.read(&mut header[filled..]) {
            Ok(0) if filled == 0 => return Ok(None),
            Ok(0) => return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "truncated office frame header")),
            Ok(n) => filled += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    let json_len = u32::from_le_bytes([header[0], header[1], header[2], header[3]]) as usize;
    let bin_len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
    if json_len == 0 || json_len > MAX_JSON_BYTES || bin_len > MAX_BIN_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("invalid office frame lengths ({json_len}, {bin_len})")));
    }
    let mut json = vec![0u8; json_len];
    reader.read_exact(&mut json)?;
    let mut payload = vec![0u8; bin_len];
    if bin_len > 0 {
        reader.read_exact(&mut payload)?;
    }
    let msg = serde_json::from_slice(&json).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok(Some((msg, payload)))
}