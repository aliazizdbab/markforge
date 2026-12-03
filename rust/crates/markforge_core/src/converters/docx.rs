use crate::converters::{file_title_fallback, sanitize_asset_stem, ConvertedDocument, ExtractedAsset};
use anyhow::{Context, Result};
use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use zip::ZipArchive;

pub fn convert_docx(path: &Path, extract_images: bool) -> Result<ConvertedDocument> {
    let file = File::open(path).with_context(|| format!("Failed to open docx: {}", path.display()))?;
    let mut archive = ZipArchive::new(file).context("Invalid DOCX zip archive")?;

    let rels = read_rels(&mut archive);
    let numbering_kinds = read_numbering(&mut archive);

    let mut media_map: HashMap<String, String> = HashMap::new();
    let mut assets: Vec<ExtractedAsset> = Vec::new();
    let doc_stem = sanitize_asset_stem(&file_title_fallback(path));

    if extract_images {
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i)?;
            let name = entry.name().to_string();
            if name.starts_with("word/media/") && !entry.is_dir() {
                let fname = Path::new(&name)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("image.bin")
                    .to_string();
                let mut bytes = Vec::new();
                entry.read_to_end(&mut bytes)?;
                let rel_key = name.trim_start_matches("word/").to_string();
                let asset_name = format!("{}_{}", doc_stem, fname);
                media_map.insert(rel_key, asset_name.clone());
                assets.push(ExtractedAsset {
                    filename: asset_name,
                    bytes,
                });
            }
        }
    }

    let doc_xml = read_zip_text(&mut archive, "word/document.xml")
        .context("Missing word/document.xml in DOCX")?;

    let mut markdown = parse_document_xml(&doc_xml, &rels, &media_map, &numbering_kinds, &doc_stem)?;
    markdown = normalize_blank_lines(&markdown);

    let title = extract_first_heading(&markdown).unwrap_or_else(|| file_title_fallback(path));

    Ok(ConvertedDocument {
        title,
        format: "docx".to_string(),
        pages: None,
        markdown,
        used_ocr: false,
        used_local_ai: false,
        assets,
        warnings: Vec::new(),
    })
}

fn read_zip_text(archive: &mut ZipArchive<File>, name: &str) -> Result<String> {
    let mut entry = archive.by_name(name)?;
    let mut s = String::new();
    entry.read_to_string(&mut s)?;
    Ok(s)
}

fn read_rels(archive: &mut ZipArchive<File>) -> HashMap<String, (String, String)> {
    let mut map = HashMap::new();
    let Ok(xml) = read_zip_text(archive, "word/_rels/document.xml.rels") else {
        return map;
    };
    let mut reader = Reader::from_str(&xml);
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Empty(e)) | Ok(Event::Start(e)) if local_name(e.name().as_ref()) == b"Relationship" => {
                let mut id = String::new();
                let mut target = String::new();
                let mut rtype = String::new();
                for attr in e.attributes().flatten() {
                    let key = local_name(attr.key.as_ref());
                    let val = attr.unescape_value().unwrap_or_default().to_string();
                    match key {
                        b"Id" => id = val,
                        b"Target" => target = val,
                        b"Type" => rtype = val,
                        _ => {}
                    }
                }
                if !id.is_empty() {
                    map.insert(id, (target, rtype));
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    map
}

fn read_numbering(archive: &mut ZipArchive<File>) -> HashMap<String, bool> {
    // maps numId -> is_ordered
    let mut abstract_ordered: HashMap<String, bool> = HashMap::new();
    let mut num_to_abstract: HashMap<String, String> = HashMap::new();
    let Ok(xml) = read_zip_text(archive, "word/numbering.xml") else {
        return HashMap::new();
    };
    let mut reader = Reader::from_str(&xml);
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();
    let mut current_abstract: Option<String> = None;
    let mut current_num: Option<String> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                let tag = local_name(e.name().as_ref()).to_vec();
                match tag.as_slice() {
                    b"abstractNum" => {
                        for attr in e.attributes().flatten() {
                            if local_name(attr.key.as_ref()) == b"abstractNumId" {
                                current_abstract = Some(attr.unescape_value().unwrap_or_default().to_string());
                            }
                        }
                    }
                    b"numFmt" => {
                        if let Some(abs_id) = &current_abstract {
                            for attr in e.attributes().flatten() {
                                if local_name(attr.key.as_ref()) == b"val" {
                                    let val = attr.unescape_value().unwrap_or_default();
                                    let ordered = val != "bullet";
                                    abstract_ordered.entry(abs_id.clone()).or_insert(ordered);
                                }
                            }
                        }
                    }
                    b"num" => {
                        for attr in e.attributes().flatten() {
                            if local_name(attr.key.as_ref()) == b"numId" {
                                current_num = Some(attr.unescape_value().unwrap_or_default().to_string());
                            }
                        }
                    }
                    b"abstractNumId" => {
                        if let Some(nid) = &current_num {
                            for attr in e.attributes().flatten() {
                                if local_name(attr.key.as_ref()) == b"val" {
                                    num_to_abstract.insert(nid.clone(), attr.unescape_value().unwrap_or_default().to_string());
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::End(e)) => {
                let qname = e.name();
                let tag = local_name(qname.as_ref());
                if tag == b"abstractNum" {
                    current_abstract = None;
                } else if tag == b"num" {
                    current_num = None;
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    let mut out = HashMap::new();
    for (nid, abs_id) in num_to_abstract {
        out.insert(nid, *abstract_ordered.get(&abs_id).unwrap_or(&false));
    }
    out
}

#[derive(Default)]
struct ParaState {
    style: Option<String>,
    num_id: Option<String>,
    ilvl: usize,
    text: String,
}

#[derive(Default)]
struct RunStyle {
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
}

fn parse_document_xml(
    xml: &str,
    rels: &HashMap<String, (String, String)>,
    media_map: &HashMap<String, String>,
    numbering_kinds: &HashMap<String, bool>,
    doc_stem: &str,
) -> Result<String> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut buf = Vec::new();

    let mut out = String::new();
    let mut in_p = false;
    let mut in_r = false;
    let mut in_t = false;
    let mut in_tbl = false;
    let mut in_tr = false;
    let mut in_tc = false;
    let mut hyperlink_url: Option<String> = None;

    let mut para = ParaState::default();
    let mut run_style = RunStyle::default();
    let mut run_text = String::new();

    let mut current_table: Vec<Vec<String>> = Vec::new();
    let mut current_row: Vec<String> = Vec::new();
    let mut current_cell_paras: Vec<String> = Vec::new();
    let mut list_counters: HashMap<(String, usize), usize> = HashMap::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let tag = local_name(e.name().as_ref()).to_vec();
                match tag.as_slice() {
                    b"tbl" => {
                        in_tbl = true;
                        current_table.clear();
                    }
                    b"tr" if in_tbl => {
                        in_tr = true;
                        current_row.clear();
                    }
                    b"tc" if in_tr => {
                        in_tc = true;
                        current_cell_paras.clear();
                    }
                    b"p" => {
                        in_p = true;
                        para = ParaState::default();
                    }
                    b"hyperlink" if in_p => {
                        for attr in e.attributes().flatten() {
                            if local_name(attr.key.as_ref()) == b"id" {
                                let rid = attr.unescape_value().unwrap_or_default().to_string();
                                if let Some((target, rtype)) = rels.get(&rid) {
                                    if rtype.contains("hyperlink") {
                                        hyperlink_url = Some(target.clone());
                                    }
                                }
                            }
                        }
                    }
                    b"r" if in_p => {
                        in_r = true;
                        run_style = RunStyle::default();
                        run_text.clear();
                    }
                    b"t" | b"delText" | b"instrText" if in_r => {
                        if tag.as_slice() == b"t" {
                            in_t = true;
                        }
                    }
                    b"pStyle" if in_p => {
                        para.style = get_val_attr(&e);
                    }
                    b"numId" if in_p => {
                        para.num_id = get_val_attr(&e);
                    }
                    b"ilvl" if in_p => {
                        if let Some(v) = get_val_attr(&e) {
                            para.ilvl = v.parse().unwrap_or(0);
                        }
                    }
                    b"b" if in_r => run_style.bold = get_bool_attr(&e, true),
                    b"i" if in_r => run_style.italic = get_bool_attr(&e, true),
                    b"strike" if in_r => run_style.strike = get_bool_attr(&e, true),
                    b"rFonts" if in_r => {
                        for attr in e.attributes().flatten() {
                            let val = attr.unescape_value().unwrap_or_default().to_ascii_lowercase();
                            if val.contains("consolas") || val.contains("courier") || val.contains("mono") {
                                run_style.code = true;
                            }
                        }
                    }
                    b"blip" if in_p => {
                        handle_blip(&e, rels, media_map, doc_stem, &mut para.text);
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let tag = local_name(e.name().as_ref()).to_vec();
                match tag.as_slice() {
                    b"pStyle" if in_p => para.style = get_val_attr(&e),
                    b"numId" if in_p => para.num_id = get_val_attr(&e),
                    b"ilvl" if in_p => {
                        if let Some(v) = get_val_attr(&e) {
                            para.ilvl = v.parse().unwrap_or(0);
                        }
                    }
                    b"b" if in_r => run_style.bold = get_bool_attr(&e, true),
                    b"i" if in_r => run_style.italic = get_bool_attr(&e, true),
                    b"strike" if in_r => run_style.strike = get_bool_attr(&e, true),
                    b"rFonts" if in_r => {
                        for attr in e.attributes().flatten() {
                            let val = attr.unescape_value().unwrap_or_default().to_ascii_lowercase();
                            if val.contains("consolas") || val.contains("courier") || val.contains("mono") {
                                run_style.code = true;
                            }
                        }
                    }
                    b"br" | b"cr" if in_r => run_text.push('\n'),
                    b"tab" if in_r => run_text.push('\t'),
                    b"blip" if in_p => handle_blip(&e, rels, media_map, doc_stem, &mut para.text),
                    _ => {}
                }
            }
            Ok(Event::Text(e)) if in_t && in_r => {
                let t = e.unescape().unwrap_or_default();
                run_text.push_str(&t);
            }
            Ok(Event::End(e)) => {
                let tag = local_name(e.name().as_ref()).to_vec();
                match tag.as_slice() {
                    b"t" => in_t = false,
                    b"r" if in_r => {
                        in_r = false;
                        let formatted = format_run(&run_text, &run_style);
                        if let Some(url) = &hyperlink_url {
                            if !formatted.trim().is_empty() {
                                para.text.push_str(&format!("[{}]({})", formatted, url));
                            }
                        } else {
                            para.text.push_str(&formatted);
                        }
                        run_text.clear();
                    }
                    b"hyperlink" => hyperlink_url = None,
                    b"p" if in_p => {
                        in_p = false;
                        let line = format_paragraph(&para, numbering_kinds, &mut list_counters);
                        if in_tc {
                            if !line.trim().is_empty() {
                                current_cell_paras.push(line.trim().to_string());
                            }
                        } else if !line.is_empty() {
                            out.push_str(&line);
                            out.push_str("\n\n");
                        }
                    }
                    b"tc" if in_tc => {
                        in_tc = false;
                        current_row.push(current_cell_paras.join(" ").replace('|', "\\|"));
                        current_cell_paras.clear();
                    }
                    b"tr" if in_tr => {
                        in_tr = false;
                        if !current_row.is_empty() {
                            current_table.push(current_row.clone());
                        }
                        current_row.clear();
                    }
                    b"tbl" if in_tbl => {
                        in_tbl = false;
                        if !current_table.is_empty() {
                            out.push_str(&render_markdown_table(&current_table));
                            out.push('\n');
                        }
                        current_table.clear();
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(anyhow::anyhow!("DOCX XML parse error: {}", e)),
            _ => {}
        }
        buf.clear();
    }

    Ok(out)
}

fn handle_blip(
    e: &quick_xml::events::BytesStart<'_>,
    rels: &HashMap<String, (String, String)>,
    media_map: &HashMap<String, String>,
    _doc_stem: &str,
    target_text: &mut String,
) {
    for attr in e.attributes().flatten() {
        if local_name(attr.key.as_ref()) == b"embed" {
            let rid = attr.unescape_value().unwrap_or_default().to_string();
            if let Some((rel_target, _)) = rels.get(&rid) {
                let norm = rel_target.trim_start_matches('/').trim_start_matches("./").to_string();
                if let Some(asset_name) = media_map.get(&norm) {
                    target_text.push_str(&format!("\n![image](assets/{})\n", asset_name));
                }
            }
        }
    }
}

fn format_run(text: &str, style: &RunStyle) -> String {
    if text.is_empty() {
        return String::new();
    }
    if text.trim().is_empty() {
        return text.to_string();
    }
    let leading_ws: String = text.chars().take_while(|c| c.is_whitespace()).collect();
    let trailing_ws: String = text.chars().rev().take_while(|c| c.is_whitespace()).collect::<String>().chars().rev().collect();
    let core = text.trim();

    let mut wrapped = if style.code {
        format!("`{}`", core)
    } else if style.bold && style.italic {
        format!("***{}***", core)
    } else if style.bold {
        format!("**{}**", core)
    } else if style.italic {
        format!("*{}*", core)
    } else {
        core.to_string()
    };

    if style.strike {
        wrapped = format!("~~{}~~", wrapped);
    }

    format!("{}{}{}", leading_ws, wrapped, trailing_ws)
}

fn format_paragraph(
    para: &ParaState,
    numbering_kinds: &HashMap<String, bool>,
    list_counters: &mut HashMap<(String, usize), usize>,
) -> String {
    let text = para.text.trim();
    if text.is_empty() {
        return String::new();
    }

    if let Some(style) = &para.style {
        let lower = style.to_ascii_lowercase();
        if lower == "title" {
            return format!("# {}", strip_outer_bold(text));
        }
        if lower == "subtitle" {
            return format!("## {}", strip_outer_bold(text));
        }
        if let Some(rest) = lower.strip_prefix("heading") {
            let level: usize = rest.trim().parse().unwrap_or(1).clamp(1, 6);
            return format!("{} {}", "#".repeat(level), strip_outer_bold(text));
        }
        if lower == "listparagraph" && para.num_id.is_none() {
            return format!("- {}", text);
        }
    }

    if let Some(num_id) = &para.num_id {
        if num_id != "0" {
            let indent = "  ".repeat(para.ilvl.min(6));
            let is_ordered = *numbering_kinds.get(num_id).unwrap_or(&false);
            if is_ordered {
                let entry = list_counters.entry((num_id.clone(), para.ilvl)).or_insert(0);
                *entry += 1;
                return format!("{}{}. {}", indent, *entry, text);
            } else {
                return format!("{}- {}", indent, text);
            }
        }
    }

    text.to_string()
}

fn strip_outer_bold(s: &str) -> &str {
    let trimmed = s.trim();
    if trimmed.starts_with("**") && trimmed.ends_with("**") && trimmed.len() >= 4 {
        &trimmed[2..trimmed.len() - 2]
    } else {
        trimmed
    }
}

fn render_markdown_table(rows: &[Vec<String>]) -> String {
    if rows.is_empty() {
        return String::new();
    }
    let cols = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    if cols == 0 {
        return String::new();
    }
    let mut out = String::new();
    for (idx, row) in rows.iter().enumerate() {
        out.push('|');
        for c in 0..cols {
            let cell = row.get(c).map(|s| s.trim()).unwrap_or("");
            out.push(' ');
            out.push_str(&cell.replace('\n', "<br>"));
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

fn get_val_attr(e: &quick_xml::events::BytesStart<'_>) -> Option<String> {
    for attr in e.attributes().flatten() {
        if local_name(attr.key.as_ref()) == b"val" {
            return Some(attr.unescape_value().unwrap_or_default().to_string());
        }
    }
    None
}

fn get_bool_attr(e: &quick_xml::events::BytesStart<'_>, default_true: bool) -> bool {
    match get_val_attr(e) {
        Some(v) => !matches!(v.as_str(), "0" | "false" | "off"),
        None => default_true,
    }
}

fn local_name(name: &[u8]) -> &[u8] {
    match name.iter().position(|&b| b == b':') {
        Some(pos) => &name[pos + 1..],
        None => name,
    }
}

fn extract_first_heading(md: &str) -> Option<String> {
    for line in md.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("# ") {
            if !rest.trim().is_empty() {
                return Some(rest.trim().to_string());
            }
        }
    }
    None
}

fn normalize_blank_lines(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut blank_run = 0;
    for line in input.lines() {
        if line.trim().is_empty() {
            blank_run += 1;
            if blank_run <= 1 {
                out.push('\n');
            }
        } else {
            blank_run = 0;
            out.push_str(line.trim_end());
            out.push('\n');
        }
    }
    out.trim().to_string() + "\n"
}
