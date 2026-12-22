
pub mod copy;
mod links;
mod scene;
mod text;

use anyhow::{Context, Result};
use betteroffice_xlsx::{CalculationOptions, CellRef, CellValue, SheetId, Viewport, Workbook};
use betteroffice_xlsx::{RangeAddress, RangeTarget, ReadRequest, XlsxAnchor, XlsxExportOptions, XlsxExportScope};

use crate::fonts::{FontPacks, cjk_text};
use crate::shared::PageScene;

pub use betteroffice_xlsx::GridMeta;
pub use links::{HyperlinkRegion, link_location, link_url};

pub struct Xlsx {
    workbook: Workbook,
    fonts: text::SheetFonts,
    pub sheets: Vec<String>,
    pub wants_cjk: bool,
}

pub type Range = [u32; 4];

#[derive(Clone, Debug, Default, PartialEq)]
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

pub struct CellText {
    pub text: String,
    pub literal: bool,
}

pub struct SheetFrame {
    pub page: PageScene,
    pub grid: GridMeta,
    pub links: Vec<HyperlinkRegion>,
}

impl Xlsx {
    pub fn open(bytes: &[u8], packs: &FontPacks, now_serial: Option<f64>) -> Result<Xlsx> {
        let workbook = Workbook::open_recalculated(bytes, CalculationOptions { now_serial })?;
        let sheets = (0..workbook.sheet_count()).map(|i| workbook.sheet(SheetId(i as u32)).map(|s| s.name.clone()).unwrap_or_default()).collect();
        let wants_cjk = has_cjk_content(&workbook);
        let fonts = text::SheetFonts::new(packs.clone());
        Ok(Xlsx { workbook, fonts, sheets, wants_cjk })
    }

    pub fn layout(&mut self, sheet: usize) -> Result<SheetLayout> {
        self.workbook.set_active_sheet(SheetId(u32::try_from(sheet).context("sheet index")?))?;
        let info = self.workbook.sheet_info()?;
        let mut layout = SheetLayout {
            width: f64::from(info.content_width),
            height: f64::from(info.content_height),
            frozen_rows: info.frozen_rows,
            frozen_cols: info.frozen_cols,
            scroll_x: f64::from(info.initial_scroll_x),
            scroll_y: f64::from(info.initial_scroll_y),
            ..SheetLayout::default()
        };
        let options = XlsxExportOptions {
            scope: Some(vec![XlsxExportScope { sheet: sheet as u32, range: Some("A1:XFD1048576".into()) }]),
            max_cells: Some(1),
            include_defined_names: Some(false),
            ..XlsxExportOptions::default()
        };
        if let Ok(Ok(export)) = self.workbook.export_structured(&options)
            && let Some(exported) = export.content.sheets.first()
        {
            layout.used = exported.used_range.as_deref().and_then(parse_range);
            layout.merges = exported.merges.iter().filter_map(|m| anchor_range(&m.anchor)).collect();
            layout.hidden_rows = spans(&exported.hidden_rows, false);
            layout.hidden_cols = spans(&exported.hidden_columns, true);
        }
        Ok(layout)
    }

    pub fn cells(&self, sheet: usize, range: Range) -> Result<Vec<Vec<CellText>>> {
        let [top, left, bottom, right] = range;
        let target = RangeTarget {
            sheet_id: format!("sheet:{sheet}"),
            range: RangeAddress::RowCol { start: betteroffice_xlsx::CellPosition { row: top, col: left }, end: betteroffice_xlsx::CellPosition { row: bottom, col: right } },
        };
        let read = self.workbook.read_cells(&ReadRequest { ranges: vec![target] })?.map_err(|refusal| anyhow::anyhow!("{refusal:?}"))?;
        let cells = read.ranges.into_iter().next().map(|r| r.cells).unwrap_or_default();
        Ok(cells.into_iter().map(|row| row.into_iter().map(|cell| CellText { literal: literal(&cell), text: cell.display_text }).collect()).collect())
    }

    pub fn position(&self, sheet: usize, row: u32, col: u32) -> Result<[f64; 4]> {
        let rect = self.workbook.cell_rect(SheetId(u32::try_from(sheet).context("sheet index")?), CellRef::new(row, col))?;
        Ok([f64::from(rect.x), f64::from(rect.y), f64::from(rect.x + rect.w), f64::from(rect.y + rect.h)])
    }

    pub fn frame(&self, sheet: usize, x: f64, y: f64, width: f64, height: f64, ratio: f64) -> Result<SheetFrame> {
        let viewport = Viewport { x: x.max(0.0) as f32, y: y.max(0.0) as f32, width: width.max(1.0) as f32, height: height.max(1.0) as f32 };
        let list = self.workbook.display_list_for(SheetId(u32::try_from(sheet).context("sheet index")?), &viewport)?;
        Ok(SheetFrame { page: scene::translate_sheet(&list, ratio as f32, &self.fonts)?, grid: list.grid, links: list.hyperlinks })
    }
}

fn has_cjk_content(workbook: &Workbook) -> bool {
    let model = workbook.model();
    if model.shared_strings.iter().any(|s| cjk_text(s)) {
        return true;
    }
    if model.sheets.iter().any(|s| cjk_text(&s.name)) {
        return true;
    }
    if model.styles.num_fmts.iter().any(|(_, code)| cjk_text(code)) {
        return true;
    }
    for sheet in &model.sheets {
        if sheet.iter_cells().any(|(_, cell)| matches!(&cell.value, CellValue::Text { value } if cjk_text(value))) {
            return true;
        }
        if sheet.charts.iter().any(|chart| chart.raw_xml.as_deref().is_some_and(cjk_text)) {
            return true;
        }
    }
    false
}

pub const LAST_CELL: [u32; 2] = [1_048_575, 16_383];

fn anchor_range(anchor: &XlsxAnchor) -> Option<Range> {
    match anchor {
        XlsxAnchor::Cell { a1, .. } | XlsxAnchor::Range { a1, .. } => parse_range(a1),
        _ => None,
    }
}

fn parse_range(a1: &str) -> Option<Range> {
    let mut corners = a1.split(':');
    let first = parse_cell(corners.next()?)?;
    let last = match corners.next() {
        Some(c) => parse_cell(c)?,
        None => first,
    };
    Some([first[0].min(last[0]), first[1].min(last[1]), first[0].max(last[0]), first[1].max(last[1])])
}

fn parse_cell(a1: &str) -> Option<[u32; 2]> {
    let a1 = a1.trim_start_matches('$');
    let split = a1.find(|c: char| !c.is_ascii_alphabetic())?;
    let (letters, digits) = a1.split_at(split);
    let col = column_index(letters)?;
    let row = digits.trim_start_matches('$').parse::<u32>().ok().filter(|r| *r >= 1)? - 1;
    (row <= LAST_CELL[0] && col <= LAST_CELL[1]).then_some([row, col])
}

fn column_index(letters: &str) -> Option<u32> {
    if letters.is_empty() || letters.len() > 3 || !letters.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    Some(letters.bytes().fold(0u32, |n, b| n * 26 + u32::from(b.to_ascii_uppercase() - b'A' + 1)) - 1)
}

fn spans(list: &[String], columns: bool) -> Vec<[u32; 2]> {
    list.iter()
        .filter_map(|span| {
            let (first, last) = span.split_once(':').unwrap_or((span, span));
            let index = |s: &str| if columns { column_index(s) } else { s.parse::<u32>().ok().filter(|n| *n >= 1).map(|n| n - 1) };
            let (start, end) = (index(first)?, index(last)?);
            (end >= start).then_some([start, end])
        })
        .collect()
}

fn literal(cell: &betteroffice_xlsx::CellRead) -> bool {
    let text = cell.display_text.as_str();
    let Some(rest) = text.strip_prefix(['-', '+']) else { return false };
    if !matches!(cell.value, betteroffice_xlsx::CellValue::Number { .. }) || rest.is_empty() {
        return false;
    }
    let lower = rest.to_ascii_lowercase();
    let body = match lower.rsplit_once('e') {
        Some((b, e)) if e.len() > 1 && e.starts_with(['-', '+']) && e[1..].bytes().all(|c| c.is_ascii_digit()) => b,
        _ => lower.as_str(),
    };
    !body.is_empty() && body.chars().all(|c| c.is_ascii_digit() || c.is_whitespace() || ".,%".contains(c) || is_currency(c))
}

fn is_currency(c: char) -> bool {
    matches!(c, '$' | '\u{a2}'..='\u{a5}' | '\u{58f}' | '\u{60b}' | '\u{7fe}' | '\u{7ff}' | '\u{9f2}' | '\u{9f3}' | '\u{9fb}' | '\u{af1}' | '\u{bf9}' | '\u{e3f}' | '\u{17db}' | '\u{20a0}'..='\u{20c0}' | '\u{a838}' | '\u{fdfc}' | '\u{fe69}' | '\u{ff04}' | '\u{ffe0}' | '\u{ffe1}' | '\u{ffe5}' | '\u{ffe6}')
}