use crate::converters::{file_title_fallback, ConvertedDocument};
use anyhow::{Context, Result};
use calamine::{open_workbook_auto, Data, Reader};
use std::path::Path;

pub fn convert_xlsx(path: &Path) -> Result<ConvertedDocument> {
    let mut workbook = open_workbook_auto(path)
        .with_context(|| format!("Failed to open spreadsheet: {}", path.display()))?;
    let sheet_names = workbook.sheet_names().to_vec();
    let title = file_title_fallback(path);

    let mut md = format!("# {}\n\n", title);
    let mut non_empty_sheets = 0usize;

    for name in &sheet_names {
        if let Ok(range) = workbook.worksheet_range(name) {
            let rows: Vec<Vec<String>> = range
                .rows()
                .map(|r| r.iter().map(cell_to_string).collect())
                .filter(|r: &Vec<String>| r.iter().any(|c| !c.is_empty()))
                .collect();

            if rows.is_empty() {
                continue;
            }
            non_empty_sheets += 1;
            md.push_str(&format!("## {}\n\n", name));
            md.push_str(&render_table(&rows));
            md.push('\n');
        }
    }

    if non_empty_sheets == 0 {
        md.push_str("_Empty workbook_\n");
    }

    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("xlsx")
        .to_ascii_lowercase();

    Ok(ConvertedDocument {
        title,
        format: ext,
        pages: Some(sheet_names.len() as u32),
        markdown: md,
        used_ocr: false,
        used_local_ai: false,
        assets: Vec::new(),
        warnings: Vec::new(),
    })
}

pub fn convert_csv(path: &Path) -> Result<ConvertedDocument> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("Failed to read CSV file: {}", path.display()))?;
    let text = decode_text_lossy(&bytes);

    let mut rdr = csv::ReaderBuilder::new()
        .flexible(true)
        .has_headers(false)
        .from_reader(text.as_bytes());

    let mut rows: Vec<Vec<String>> = Vec::new();
    for result in rdr.records() {
        let record = result.context("CSV parse error")?;
        let row: Vec<String> = record.iter().map(|s| s.trim().to_string()).collect();
        if row.iter().any(|c| !c.is_empty()) {
            rows.push(row);
        }
    }

    let title = file_title_fallback(path);
    let mut md = format!("# {}\n\n", title);
    if rows.is_empty() {
        md.push_str("_Empty CSV_\n");
    } else {
        md.push_str(&render_table(&rows));
    }

    Ok(ConvertedDocument {
        title,
        format: "csv".to_string(),
        pages: Some(1),
        markdown: md,
        used_ocr: false,
        used_local_ai: false,
        assets: Vec::new(),
        warnings: Vec::new(),
    })
}

fn cell_to_string(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(s) => s.trim().to_string(),
        Data::Int(i) => i.to_string(),
        Data::Float(f) => {
            if (f.fract()).abs() < 1e-9 {
                format!("{:.0}", f)
            } else {
                f.to_string()
            }
        }
        Data::Bool(b) => b.to_string(),
        Data::DateTime(dt) => dt.to_string(),
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.clone(),
        Data::Error(e) => format!("#ERR:{:?}", e),
    }
}

fn render_table(rows: &[Vec<String>]) -> String {
    if rows.is_empty() {
        return String::new();
    }
    let cols = rows.iter().map(|r| r.len()).max().unwrap_or(1).max(1);
    let mut out = String::new();

    for (idx, row) in rows.iter().enumerate() {
        out.push('|');
        for c in 0..cols {
            let val = row
                .get(c)
                .map(|s| s.replace('|', "\\|").replace(['\r', '\n'], " "))
                .unwrap_or_default();
            out.push(' ');
            out.push_str(val.trim());
            out.push_str(" |");
        }
        out.push('\n');
        if idx == 0 {
            out.push('|');
            for _ in 0..cols {
                out.push_str(" --- |");
            }
            out.push('\n');
        }
    }
    out
}

pub fn decode_text_lossy(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(&bytes[3..]).to_string();
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let (cow, _, _) = encoding_rs::UTF_16LE.decode(&bytes[2..]);
        return cow.into_owned();
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let (cow, _, _) = encoding_rs::UTF_16BE.decode(&bytes[2..]);
        return cow.into_owned();
    }
    if let Ok(utf8) = std::str::from_utf8(bytes) {
        return utf8.to_string();
    }
    // Fallback to Windows-1256 (Arabic) when invalid UTF-8 bytes are present
    let (cow, _, _) = encoding_rs::WINDOWS_1256.decode(bytes);
    cow.into_owned()
}
