use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tokio::process::Command;
use tokio::time::{timeout, Duration};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolConfig {
    pub allow_shell: bool,
    pub shell_timeout_secs: u64,
    pub allow_file_write: bool,
    pub allow_patch_apply: bool,
}

pub async fn run_shell(config: &ToolConfig, command: &str, cwd: &Path) -> Result<String> {
    if !config.allow_shell {
        return Err(anyhow!("shell tool disabled"));
    }
    let mut cmd = Command::new("sh");
    cmd.arg("-c").arg(command).current_dir(cwd);
    let output = timeout(
        Duration::from_secs(config.shell_timeout_secs),
        cmd.output(),
    )
    .await
    .map_err(|_| anyhow!("shell command timed out"))??;

    if !output.status.success() {
        return Err(anyhow!(
            "shell failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

pub fn read_file(root: &Path, relative: &str) -> Result<String> {
    let path = safe_path(root, relative)?;
    Ok(std::fs::read_to_string(path)?)
}

pub fn write_file(config: &ToolConfig, root: &Path, relative: &str, content: &str) -> Result<()> {
    if !config.allow_file_write {
        return Err(anyhow!("file write tool disabled"));
    }
    let path = safe_path(root, relative)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, content)?;
    Ok(())
}

pub fn apply_patch(config: &ToolConfig, root: &Path, relative: &str, new_content: &str) -> Result<()> {
    if !config.allow_patch_apply {
        return Err(anyhow!("patch apply tool disabled"));
    }
    let path = safe_path(root, relative)?;
    let backup = if path.exists() {
        Some(std::fs::read_to_string(&path)?)
    } else {
        None
    };

    let write_result = (|| -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, new_content)?;
        Ok(())
    })();

    if write_result.is_err() {
        if let Some(prev) = backup {
            std::fs::write(&path, prev)?;
        }
    }
    write_result
}

fn safe_path(root: &Path, relative: &str) -> Result<PathBuf> {
    let joined = root.join(relative);
    let mut depth = 0isize;
    for comp in Path::new(relative).components() {
        match comp {
            std::path::Component::ParentDir => depth -= 1,
            std::path::Component::Normal(_) => depth += 1,
            _ => {}
        }
        if depth < 0 {
            return Err(anyhow!("path escapes workspace root"));
        }
    }
    if joined.is_absolute() && !joined.starts_with(root) {
        return Err(anyhow!("path escapes workspace root"));
    }
    Ok(joined)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_escape_path() {
        let root = std::env::temp_dir().join("toki-tools-test");
        let _ = std::fs::create_dir_all(&root);
        let escaped = safe_path(&root, "../nope.txt");
        assert!(escaped.is_err());
    }
}
