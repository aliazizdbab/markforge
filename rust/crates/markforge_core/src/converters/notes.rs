use crate::converters::xlsx::decode_text_lossy;
use crate::converters::{file_title_fallback, ConvertedDocument};
use anyhow::{Context, Result};
use std::path::Path;

pub fn convert_txt(path: &Path) -> Result<ConvertedDocument> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("Failed to read text file: {}", path.display()))?;
    let content = decode_text_lossy(&bytes).replace("\r\n", "\n");
    let title = file_title_fallback(path);

    let trimmed = content.trim();
    let md = if trimmed.starts_with("# ") {
        format!("{}\n", trimmed)
    } else {
        format!("# {}\n\n{}\n", title, trimmed)
    };

    Ok(ConvertedDocument {
        title,
        format: "txt".to_string(),
        pages: None,
        markdown: md,
        used_ocr: false,
        used_local_ai: false,
        assets: Vec::new(),
        warnings: Vec::new(),
    })
}

pub fn convert_html(path: &Path) -> Result<ConvertedDocument> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("Failed to read HTML file: {}", path.display()))?;
    let html = decode_text_lossy(&bytes);
    let title = extract_html_title(&html).unwrap_or_else(|| file_title_fallback(path));

    let converter = htmd::HtmlToMarkdown::builder()
        .skip_tags(vec!["script", "style", "noscript"])
        .build();
    let md_body = converter.convert(&html).unwrap_or_else(|_| html.clone());
    let cleaned = collapse_blank_lines(&md_body);

    let md = if cleaned.trim_start().starts_with("# ") {
        cleaned
    } else {
        format!("# {}\n\n{}", title, cleaned)
    };

    Ok(ConvertedDocument {
        title,
        format: "html".to_string(),
        pages: None,
        markdown: md,
        used_ocr: false,
        used_local_ai: false,
        assets: Vec::new(),
        warnings: Vec::new(),
    })
}

pub fn convert_rtf(path: &Path) -> Result<ConvertedDocument> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("Failed to read RTF file: {}", path.display()))?;
    let raw = String::from_utf8_lossy(&bytes);
    let plain = parse_rtf_to_text(&raw);
    let title = file_title_fallback(path);
    let md = format!("# {}\n\n{}\n", title, collapse_blank_lines(&plain).trim());

    Ok(ConvertedDocument {
        title,
        format: "rtf".to_string(),
        pages: None,
        markdown: md,
        used_ocr: false,
        used_local_ai: false,
        assets: Vec::new(),
        warnings: Vec::new(),
    })
}

#[derive(Clone, Copy)]
struct RtfGroupState {
    uc: usize,
    skip_group: bool,
    codepage: u32,
}

pub fn parse_rtf_to_text(rtf: &str) -> String {
    let bytes = rtf.as_bytes();
    let mut i = 0usize;
    let mut out = String::new();
    let mut stack: Vec<RtfGroupState> = vec![RtfGroupState {
        uc: 1,
        skip_group: false,
        codepage: 1256,
    }];
    let mut skip_chars = 0usize;

    const SKIP_DESTINATIONS: &[&str] = &[
        "fonttbl",
        "colortbl",
        "stylesheet",
        "info",
        "pict",
        "object",
        "header",
        "footer",
        "headerl",
        "headerr",
        "headerf",
        "footerl",
        "footerr",
        "footerf",
        "footnote",
        "listtable",
        "listoverridetable",
        "revtbl",
        "rsidtbl",
        "generator",
        "datastore",
        "themedata",
        "colorschememapping",
        "latentstyles",
        "xmlnstbl",
    ];

    while i < bytes.len() {
        let b = bytes[i];
        match b {
            b'{' => {
                let top = *stack.last().unwrap();
                stack.push(top);
                skip_chars = 0;
                i += 1;
            }
            b'}' => {
                if stack.len() > 1 {
                    stack.pop();
                }
                skip_chars = 0;
                i += 1;
            }
            b'\\' => {
                i += 1;
                if i >= bytes.len() {
                    break;
                }
                let next = bytes[i];
                let current_skip = stack.last().map(|s| s.skip_group).unwrap_or(false);

                match next {
                    b'\\' | b'{' | b'}' => {
                        if !current_skip {
                            out.push(next as char);
                        }
                        i += 1;
                    }
                    b'*' => {
                        if let Some(top) = stack.last_mut() {
                            top.skip_group = true;
                        }
                        i += 1;
                    }
                    b'\'' => {
                        i += 1;
                        if i + 1 < bytes.len() {
                            let hex_str = std::str::from_utf8(&bytes[i..i + 2]).unwrap_or("20");
                            if let Ok(byte_val) = u8::from_str_radix(hex_str, 16) {
                                if !current_skip {
                                    if skip_chars > 0 {
                                        skip_chars -= 1;
                                    } else {
                                        let cp = stack.last().map(|s| s.codepage).unwrap_or(1256);
                                        out.push(decode_single_byte(byte_val, cp));
                                    }
                                }
                            }
                            i += 2;
                        }
                    }
                    b'~' => {
                        if !current_skip {
                            out.push(' ');
                        }
                        i += 1;
                    }
                    b'-' => {
                        i += 1;
                    }
                    b'_' => {
                        if !current_skip {
                            out.push('-');
                        }
                        i += 1;
                    }
                    b'\r' | b'\n' => {
                        if !current_skip {
                            out.push('\n');
                        }
                        i += 1;
                    }
                    _ if next.is_ascii_alphabetic() => {
                        let start = i;
                        while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
                            i += 1;
                        }
                        let word = std::str::from_utf8(&bytes[start..i]).unwrap_or("");
                        let mut param: Option<i32> = None;
                        if i < bytes.len() && (bytes[i] == b'-' || bytes[i].is_ascii_digit()) {
                            let pstart = i;
                            if bytes[i] == b'-' {
                                i += 1;
                            }
                            while i < bytes.len() && bytes[i].is_ascii_digit() {
                                i += 1;
                            }
                            param = std::str::from_utf8(&bytes[pstart..i]).ok().and_then(|s| s.parse().ok());
                        }
                        if i < bytes.len() && bytes[i] == b' ' {
                            i += 1;
                        }

                        if SKIP_DESTINATIONS.contains(&word) {
                            if let Some(top) = stack.last_mut() {
                                top.skip_group = true;
                            }
                            continue;
                        }

                        match word {
                            "ansicpg" => {
                                if let (Some(cp), Some(top)) = (param, stack.last_mut()) {
                                    if cp > 0 {
                                        top.codepage = cp as u32;
                                    }
                                }
                            }
                            "uc" => {
                                if let (Some(n), Some(top)) = (param, stack.last_mut()) {
                                    top.uc = n.max(0) as usize;
                                }
                            }
                            "u" if !current_skip => {
                                if let Some(n) = param {
                                    let code = if n < 0 { (65536 + n) as u32 } else { n as u32 };
                                    if let Some(ch) = char::from_u32(code) {
                                        out.push(ch);
                                    }
                                    skip_chars = stack.last().map(|s| s.uc).unwrap_or(1);
                                }
                            }
                            "par" | "line" if !current_skip => out.push('\n'),
                            "tab" if !current_skip => out.push('\t'),
                            "emdash" if !current_skip => out.push('—'),
                            "endash" if !current_skip => out.push('–'),
                            "lquote" if !current_skip => out.push('‘'),
                            "rquote" if !current_skip => out.push('’'),
                            "ldblquote" if !current_skip => out.push('“'),
                            "rdblquote" if !current_skip => out.push('”'),
                            "bullet" if !current_skip => out.push_str("- "),
                            _ => {}
                        }
                    }
                    _ => {
                        i += 1;
                    }
                }
            }
            b'\r' | b'\n' => {
                i += 1;
            }
            _ => {
                let current_skip = stack.last().map(|s| s.skip_group).unwrap_or(false);
                // Decode UTF-8 char if multi-byte, else single byte
                let s_rest = &rtf[i..];
                if let Some(ch) = s_rest.chars().next() {
                    if !current_skip {
                        if skip_chars > 0 {
                            skip_chars -= 1;
                        } else {
                            out.push(ch);
                        }
                    }
                    i += ch.len_utf8();
                } else {
                    i += 1;
                }
            }
        }
    }

    out
}

fn decode_single_byte(byte: u8, codepage: u32) -> char {
    let enc = match codepage {
        1252 => encoding_rs::WINDOWS_1252,
        _ => encoding_rs::WINDOWS_1256,
    };
    let buf = [byte];
    let (cow, _, _) = enc.decode(&buf);
    cow.chars().next().unwrap_or(' ')
}

fn extract_html_title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start = lower.find("<title>")? + 7;
    let end = lower[start..].find("</title>")? + start;
    let t = html[start..end].trim();
    if t.is_empty() {
        None
    } else {
        Some(t.to_string())
    }
}

fn collapse_blank_lines(input: &str) -> String {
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
