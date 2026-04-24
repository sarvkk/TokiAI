use anyhow::Result;
use context::ContextIndex;
use crossterm::style::Stylize;
use plugins::PluginHost;
use providers::{build_provider, ChatMessage, ProviderConfig};
use serde::Deserialize;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use storage::Storage;
use tools::{apply_patch, read_file, run_shell, write_file, ToolConfig};

#[derive(Debug, Clone, Deserialize)]
pub struct AppConfig {
    pub app: AppSection,
    pub model: ModelSection,
    pub tools: ToolSection,
    pub plugins: PluginSection,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AppSection {
    pub name: String,
    pub workspace_root: String,
    pub database_url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModelSection {
    pub provider: String,
    pub model: String,
    pub base_url: Option<String>,
    pub temperature: Option<f32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ToolSection {
    pub allow_shell: bool,
    pub shell_timeout_secs: u64,
    pub allow_file_write: bool,
    pub allow_patch_apply: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PluginSection {
    pub enabled: bool,
    pub directory: String,
}

pub async fn chat(config_path: &Path, resume_id: Option<String>) -> Result<()> {
    let cfg = load_config(config_path)?;
    let workspace_root = PathBuf::from(&cfg.app.workspace_root);
    let (database_url, database_path) = normalize_database_url(&cfg.app.database_url, &workspace_root);
    ensure_database_dir(database_path.as_deref())?;
    let storage = Storage::connect(&database_url).await?;
    let session_id = match resume_id {
        Some(id) => id,
        None => storage.new_session().await?,
    };

    let tool_config = ToolConfig {
        allow_shell: cfg.tools.allow_shell,
        shell_timeout_secs: cfg.tools.shell_timeout_secs,
        allow_file_write: cfg.tools.allow_file_write,
        allow_patch_apply: cfg.tools.allow_patch_apply,
    };
    let provider = build_provider(ProviderConfig {
        provider: cfg.model.provider.clone(),
        model: cfg.model.model,
        base_url: cfg.model.base_url,
        api_key: provider_key(&cfg.model.provider),
    });
    let plugins = if cfg.plugins.enabled {
        PluginHost::load(Path::new(&cfg.plugins.directory))?
    } else {
        PluginHost::default()
    };

    print_banner(&cfg.app.name, &session_id);
    let mut messages = vec![ChatMessage {
        role: "system".into(),
        content: "You are Toki, a coding CLI assistant.".into(),
    }];

    for msg in storage.load_messages(&session_id).await? {
        messages.push(ChatMessage {
            role: msg.role,
            content: msg.content,
        });
    }

    let mut line = String::new();
    loop {
        line.clear();
        print_prompt();
        io::stdout().flush()?;
        io::stdin().read_line(&mut line)?;
        let input = line.trim();
        if input.is_empty() {
            continue;
        }
        if input == "/exit" || input == "/quit" {
            break;
        }

        if let Some(rest) = input.strip_prefix("/sh ") {
            plugins.run_pre_tool("shell");
            match run_shell(&tool_config, rest, &workspace_root).await {
                Ok(out) => {
                    storage
                        .log_tool_run(&session_id, "shell", rest, "ok")
                        .await?;
                    plugins.run_post_tool("shell");
                    print_tool_output("shell", &out);
                }
                Err(err) => {
                    storage
                        .log_tool_run(&session_id, "shell", rest, "error")
                        .await?;
                    eprintln!("{}", format!("shell error: {err}").red());
                }
            }
            continue;
        }

        if let Some(rest) = input.strip_prefix("/read ") {
            let out = read_file(&workspace_root, rest)?;
            print_tool_output("read", &out);
            continue;
        }

        if let Some(rest) = input.strip_prefix("/write ") {
            let mut parts = rest.splitn(2, ' ');
            if let (Some(path), Some(content)) = (parts.next(), parts.next()) {
                write_file(&tool_config, &workspace_root, path, content)?;
                storage.log_tool_run(&session_id, "write", path, "ok").await?;
                println!("{}", format!("wrote {path}").green());
            } else {
                println!("usage: /write <path> <content>");
            }
            continue;
        }

        if let Some(rest) = input.strip_prefix("/patch ") {
            let mut parts = rest.splitn(2, ' ');
            if let (Some(path), Some(content)) = (parts.next(), parts.next()) {
                apply_patch(&tool_config, &workspace_root, path, content)?;
                storage.log_tool_run(&session_id, "patch", path, "ok").await?;
                println!("{}", format!("patched {path}").green());
            } else {
                println!("usage: /patch <path> <new_content>");
            }
            continue;
        }

        let user_msg = ChatMessage {
            role: "user".into(),
            content: input.to_string(),
        };
        storage.save_message(&session_id, "user", input).await?;
        messages.push(user_msg);

        let chunks = match provider.stream(&messages).await {
            Ok(chunks) => chunks,
            Err(err) => {
                eprintln!("{}", format!("assistant error: {err}").red());
                eprintln!(
                    "{}",
                    "tip: if this is a 429, retry after a short delay or switch model.".dark_yellow()
                );
                continue;
            }
        };
        let mut merged = String::new();
        for c in chunks {
            merged.push_str(&c);
        }
        render_assistant_message(&merged);
        storage.save_message(&session_id, "assistant", &merged).await?;
        messages.push(ChatMessage {
            role: "assistant".into(),
            content: merged,
        });
    }
    Ok(())
}

pub fn index(config_path: &Path, query: &str) -> Result<()> {
    let cfg = load_config(config_path)?;
    let index_path = Path::new(".toki/index.json");
    let index = if index_path.exists() {
        ContextIndex::load(index_path)?
    } else {
        let built = ContextIndex::build(Path::new(&cfg.app.workspace_root))?;
        built.save(index_path)?;
        built
    };
    let top = index.retrieve(query, 5);
    println!("indexed_files={}", index.chunks.len());
    for c in top {
        println!("-- {}", c.path);
    }
    Ok(())
}

pub fn bench() {
    let start = std::time::Instant::now();
    let payload = "token".repeat(10000);
    let elapsed = start.elapsed();
    println!("startup_simulation_ms={}", elapsed.as_millis());
    println!("payload_size={}", payload.len());
}

fn load_config(path: &Path) -> Result<AppConfig> {
    let body = std::fs::read_to_string(path)?;
    Ok(toml::from_str(&body)?)
}

fn provider_key(provider: &str) -> Option<String> {
    match provider {
        "anthropic" => std::env::var("ANTHROPIC_API_KEY").ok(),
        "local" => None,
        _ => std::env::var("OPENAI_API_KEY").ok(),
    }
}

fn ensure_database_dir(database_path: Option<&Path>) -> Result<()> {
    if let Some(path) = database_path {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
    }
    Ok(())
}

fn normalize_database_url(database_url: &str, workspace_root: &Path) -> (String, Option<PathBuf>) {
    if database_url == "sqlite::memory:" {
        return (database_url.to_string(), None);
    }

    let raw_path = if let Some(path) = database_url.strip_prefix("sqlite://") {
        path.to_string()
    } else if let Some(path) = database_url.strip_prefix("sqlite:") {
        path.to_string()
    } else {
        database_url.to_string()
    };

    let clean_path = raw_path.trim_start_matches('/');
    let file_path = if Path::new(&raw_path).is_absolute() {
        PathBuf::from(&raw_path)
    } else {
        workspace_root.join(clean_path)
    };
    let abs = if file_path.is_absolute() {
        file_path
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(file_path)
    };
    (format!("sqlite://{}", abs.display()), Some(abs))
}

fn print_banner(app_name: &str, session_id: &str) {
    println!();
    println!("{}", "╭──────────────────────────────────────────────────────────╮".dark_cyan());
    println!(
        "{}",
        format!("│  {}  │", app_name.to_uppercase()).cyan().bold()
    );
    println!(
        "{}",
        format!("│  session: {}  │", session_id).dark_grey()
    );
    println!("{}", "╰──────────────────────────────────────────────────────────╯".dark_cyan());
    println!("{}", "Type /exit to quit • /sh, /read, /write, /patch available".dark_grey());
    println!();
}

fn print_prompt() {
    print!("{}", "toki ❯ ".magenta().bold());
}

fn print_tool_output(name: &str, body: &str) {
    println!("{}", format!("┌─ {} output", name).dark_cyan());
    for line in body.lines() {
        println!("{}", format!("│ {}", line).dark_grey());
    }
    println!("{}", "└─".dark_cyan());
}

fn render_assistant_message(body: &str) {
    println!("{}", "assistant".cyan().bold());
    let mut in_code_block = false;
    for line in body.lines() {
        if line.trim_start().starts_with("```") {
            in_code_block = !in_code_block;
            let marker = if in_code_block {
                "┌─ code"
            } else {
                "└─ end code"
            };
            println!("{}", marker.dark_cyan());
            continue;
        }
        if in_code_block {
            println!("{}", format!("│ {}", line).dark_yellow());
        } else if line.trim_start().starts_with("- ") {
            println!("{}", format!("  • {}", &line[2..]).white());
        } else if line.trim_start().starts_with('#') {
            println!("{}", line.bold().white());
        } else {
            println!("{}", line.white());
        }
    }
    println!();
}
