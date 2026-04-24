# TokiAI CLI

Rust-native coding agent CLI inspired by Claude Code / OpenCode.

## Features

- Interactive chat with streaming output
- Provider abstraction (OpenAI, Anthropic, local-compatible APIs)
- Tool runtime (shell, file operations, patch apply)
- Session persistence via SQLite
- Project indexing and retrieval
- Command-based plugin hooks

## Quick Start

1. Install Rust stable.
2. Configure environment variables:
   - `TOKI_PROVIDER`
   - `TOKI_MODEL`
   - `OPENAI_API_KEY` and/or `ANTHROPIC_API_KEY`
3. Create config at `config/default.toml`.
4. Run:
   - `cargo run -p cli -- chat`

## Commands

- `toki chat`
- `toki resume <session_id>`
- `toki index`
- `toki bench`

### In-chat tool commands

- `/sh <command>` run shell command with timeout
- `/read <path>` read a file from workspace
- `/write <path> <content>` write content
- `/patch <path> <new_content>` replace file content safely
- `/exit` quit session

### Plugin hooks

Drop JSON manifests in `.toki/plugins`, using `.toki.sample.plugin.json` as a template.
