use chrono::Utc;
use std::path::Path;

pub fn build_frontmatter(
    source_path: &Path,
    title: &str,
    format: &str,
    pages: Option<u32>,
    sha256: &str,
) -> String {
    let esc_title = title.replace('"', "\\\"");
    let esc_src = source_path.to_string_lossy().replace('"', "\\\"");
    let now = Utc::now().to_rfc3339();
    let mut out = String::new();
    out.push_str("---\n");
    out.push_str(&format!("title: \"{}\"\n", esc_title));
    out.push_str(&format!("source: \"{}\"\n", esc_src));
    out.push_str(&format!("format: \"{}\"\n", format));
    if let Some(p) = pages {
        out.push_str(&format!("pages: {}\n", p));
    }
    out.push_str(&format!("converted_at: \"{}\"\n", now));
    out.push_str(&format!("sha256: \"{}\"\n", sha256));
    out.push_str("generator: \"MarkForge\"\n");
    out.push_str("---\n");
    out
}

pub fn read_frontmatter_sha256(md_path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(md_path).ok()?;
    let mut lines = text.lines();
    if lines.next()?.trim() != "---" {
        return None;
    }
    for line in lines {
        let t = line.trim();
        if t == "---" {
            break;
        }
        if let Some(rest) = t.strip_prefix("sha256:") {
            let val = rest.trim().trim_matches('"').trim_matches('\'');
            if val.len() == 64 {
                return Some(val.to_string());
            }
        }
    }
    None
}
