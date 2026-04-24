use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexedChunk {
    pub path: String,
    pub content: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ContextIndex {
    pub chunks: Vec<IndexedChunk>,
}

impl ContextIndex {
    pub fn build(root: &Path) -> Result<Self> {
        let mut chunks = Vec::new();
        let mut builder = ignore::WalkBuilder::new(root);
        builder.hidden(false).git_ignore(true).git_exclude(true);

        for entry in builder.build() {
            let entry = entry?;
            if !entry.file_type().map(|f| f.is_file()).unwrap_or(false) {
                continue;
            }
            let path = entry.path();
            if let Ok(content) = std::fs::read_to_string(path) {
                let rel = path.strip_prefix(root).unwrap_or(path).display().to_string();
                chunks.push(IndexedChunk { path: rel, content });
            }
        }
        Ok(Self { chunks })
    }

    pub fn retrieve(&self, query: &str, k: usize) -> Vec<IndexedChunk> {
        let mut ranked: Vec<(usize, &IndexedChunk)> = self
            .chunks
            .iter()
            .map(|c| (score(&c.content, query), c))
            .filter(|(s, _)| *s > 0)
            .collect();
        ranked.sort_by(|a, b| b.0.cmp(&a.0));
        ranked.into_iter().take(k).map(|(_, c)| c.clone()).collect()
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let body = serde_json::to_string(self)?;
        std::fs::write(path, body)?;
        Ok(())
    }

    pub fn load(path: &Path) -> Result<Self> {
        let body = std::fs::read_to_string(path)?;
        Ok(serde_json::from_str(&body)?)
    }
}

fn score(body: &str, query: &str) -> usize {
    query
        .split_whitespace()
        .map(|t| body.matches(t).count())
        .sum::<usize>()
}
