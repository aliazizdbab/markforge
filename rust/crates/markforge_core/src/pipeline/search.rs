use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub path: String,
    pub line_number: usize,
    pub snippet: String,
}

pub fn read_markdown_paginated(
    path: &Path,
    offset_lines: usize,
    limit_lines: usize,
) -> Result<(String, usize, bool)> {
    if !path.exists() || !path.is_file() {
        return Err(anyhow!("Markdown file does not exist: {}", path.display()));
    }
    let content = std::fs::read_to_string(path)
        .with_context(|| format!("Failed to read markdown: {}", path.display()))?;
    let lines: Vec<&str> = content.lines().collect();
    let total = lines.len();
    let limit = limit_lines.clamp(1, 2000);
    let end = (offset_lines + limit).min(total);
    let slice = if offset_lines < total {
        lines[offset_lines..end].join("\n")
    } else {
        String::new()
    };
    Ok((slice, total, end < total))
}

pub fn search_markdown_directory(
    dir: &Path,
    query: &str,
    max_results: usize,
) -> Result<Vec<SearchHit>> {
    if !dir.exists() || !dir.is_dir() {
        return Err(anyhow!("Directory does not exist: {}", dir.display()));
    }
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Ok(Vec::new());
    }

    let cap = max_results.clamp(1, 100);
    let mut hits = Vec::new();

    for entry in WalkDir::new(dir).follow_links(false).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let is_md = path
            .extension()
            .and_then(|s| s.to_str())
            .map(|e| e.eq_ignore_ascii_case("md"))
            .unwrap_or(false);
        if !is_md {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(path) else {
            continue;
        };
        for (idx, line) in content.lines().enumerate() {
            if line.to_lowercase().contains(&needle) {
                hits.push(SearchHit {
                    path: path.to_string_lossy().to_string(),
                    line_number: idx + 1,
                    snippet: line.chars().take(240).collect(),
                });
                if hits.len() >= cap {
                    return Ok(hits);
                }
            }
        }
    }

    Ok(hits)
}
