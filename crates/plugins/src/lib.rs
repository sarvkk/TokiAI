use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HookManifest {
    pub name: String,
    pub pre_tool: Option<String>,
    pub post_tool: Option<String>,
    pub pre_commit: Option<String>,
}

#[derive(Debug, Default)]
pub struct PluginHost {
    hooks: Vec<HookManifest>,
}

impl PluginHost {
    pub fn load(dir: &Path) -> Result<Self> {
        if !dir.exists() {
            return Ok(Self::default());
        }
        let mut hooks = Vec::new();
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let body = std::fs::read_to_string(path)?;
            let hook: HookManifest = serde_json::from_str(&body)?;
            hooks.push(hook);
        }
        Ok(Self { hooks })
    }

    pub fn run_pre_tool(&self, tool: &str) {
        self.run_for(|h| h.pre_tool.as_deref(), tool);
    }

    pub fn run_post_tool(&self, tool: &str) {
        self.run_for(|h| h.post_tool.as_deref(), tool);
    }

    fn run_for<F>(&self, pick: F, payload: &str)
    where
        F: Fn(&HookManifest) -> Option<&str>,
    {
        for hook in &self.hooks {
            if let Some(cmd) = pick(hook) {
                let _ = Command::new("sh")
                    .arg("-c")
                    .arg(cmd)
                    .env("TOKI_HOOK_PAYLOAD", payload)
                    .status();
            }
        }
    }
}
