<div align="center">

<img src="src-tauri/icons/128x128.png" width="76" height="76" alt="Synapse Notebook" />

# Synapse Notebook

**A lightweight Windows tray app for instant text capture & personal knowledge flow**  
Select text in any window, press one hotkey to save it as **Idea / Skill / Knowledge / Next Action**, and turn scattered snippets into action through calm Weekly Reviews.

[简体中文](README.md) · **English**

[![Release](https://img.shields.io/github/v/release/licharlie1220-beep/Synapse-notebook?label=Release&color=5f8f8b)](https://github.com/licharlie1220-beep/Synapse-notebook/releases/latest)
[![Platform](https://img.shields.io/badge/Windows-10%20%2F%2011%20(x64)-0078D6?logo=windows)](https://github.com/licharlie1220-beep/Synapse-notebook/releases/latest)
[![Stack](https://img.shields.io/badge/Tauri%202-Rust%20%2B%20SQLite-24C8DB?logo=tauri)](src-tauri)
[![Languages](https://img.shields.io/badge/UI-%E7%AE%80%E4%BD%93%E4%B8%AD%E6%96%87%20%7C%20English-6b7280)](README.md)
[![License](https://img.shields.io/badge/License-AGPL--3.0--or--later-blue)](LICENSE)

[**⬇ Download Latest Installer (.exe)**](https://github.com/licharlie1220-beep/Synapse-notebook/releases/latest/download/Synapse-Notebook-setup.exe) · [Install Guide](docs/INSTALL.md) · [Releases](https://github.com/licharlie1220-beep/Synapse-notebook/releases) · [Contributing](CONTRIBUTING.md)

</div>

---

## Why Synapse Notebook?

When browsing the web, reading docs, or chatting with AI, great ideas, reusable tricks, and key facts fly by constantly. Traditional note apps are too heavy to capture in the moment, while browser bookmarks turn into graveyards.

Synapse Notebook turns capture into a simple, repeatable loop:

```text
Select text anywhere ──▶ Ctrl+Alt+Q to save ──▶ Calm Weekly Review ──▶ Instant "Find Skills" recall
```

- **Local-first**: All notes live in a local SQLite database — no account required, works 100% offline.
- **AI is completely optional**: Every workflow works manually. Plug in Gemini, DeepSeek, or any OpenAI-compatible API whenever you want one-line summaries, tag/category suggestions, weekly recaps, or semantic search.
- **Fast & featherweight**: Unbundled HTML/CSS/JS UI + Rust backend living quietly in your Windows system tray.

---

## Four Categories, One Clear Purpose

| Category | Shortcut | What goes here | Where it goes next |
| :--- | :---: | :--- | :--- |
| 🟣 **Idea** | `1` | Passing thoughts, tools to try, hypotheses to explore | During Weekly Review: plan for next week, promote to Next Action, keep, or discard |
| 🟢 **Skill** | `2` | Prompts, workflows, CLI commands, reusable recipes | Tagged by task/topic in Weekly Review and recalled via **Find Skills** |
| 🔵 **Knowledge** | `3` | Concepts, principles, long-term references | Grouped by category and exported as clean Markdown files in Cloud Backup |
| 🟠 **Next Action** | `4` | Urgent tasks you need to start soon | Pinned at the top of the main window (max 5 open), check to complete, no nagging alerts |

---

## Key Features

### ⚡ Instant Capture & a Reason to Remember
- Select text in any app and press `Ctrl + Alt + Q` (customizable). A compact 4-category popup appears right near your cursor — press `1`–`4` to save immediately, or `Esc` to dismiss.
- Automatically records the source app and window title. Press `Tab` to jot down a **reason** (why you saved it), then `Enter` to save to your last-used category or `Alt + 1~4` to pick another.
- Lives quietly in the system tray with optional Windows startup launch. Closing the main window only hides it to the tray; quit from the tray menu.

### 🎯 Pinned "Next Action" Queue & Stars
- Hard cap of **5 open items** keeps your urgent list focused. If it's full, the capture popup offers a one-key fallback to save it as an Idea.
- Promote any Idea into Next Action (from cards or Weekly Review), or move it back to Ideas anytime.
- Star important notes and sort by **★ Starred first**, completely offline.

### 🗓️ Weekly Review & Next Week's Todos
- Defaults to Sunday at `20:00` (customizable) with a gentle Windows notification. Missed it while powered off? It reminds you on next boot, or snooze for 1 hour.
- Guided 4-step cleanup: **Plan Ideas → Tag Skills → Categorize Knowledge → Write Weekly Summary** (with optional AI draft).
- Planned Ideas appear in **Next Week's Todos** as soft plans with zero nagging reminders; unfinished items resurface in your next review.

### 🔍 Find Skills & Relevance to Focus
- **Find Skills**: Describe the task you're about to tackle, get ranked skills with match explanations, check the ones you want, and copy them into your AI chat or notes in one click. You can also highlight a task description in any input box and press `Ctrl + Alt + S`.
- **Relevance to Focus**: Set your **Current Focus** in Settings to sort any note list by live relevance (Starred → Relevance → Time). Embeddings are computed in resilient batches with resumable progress; automatically falls back to local keyword scoring when offline or without an embedding model.

### ✨ Optional AI Assistant (Privacy-First)
- Works with **Gemini (Google AI Studio)**, **DeepSeek**, and any **OpenAI-compatible endpoint** (OpenAI, OpenRouter, DashScope, Ollama, etc.).
- **One-line summaries for long notes**: When enabled, long notes (over about 300 characters, or 100 Chinese characters) get a concise summary in the background without blocking capture — **source window titles and app names are never sent**. Edit or clear any summary manually (never overwritten), or backfill older notes in batches with a progress bar and cancel button.
- AI tag and category suggestions only fill in the input boxes; nothing is saved until you confirm.
- DeepSeek has no embeddings API, so with DeepSeek, Find Skills and focus relevance use keyword matching.
- API keys are stored exclusively in **Windows Credential Manager** — never written to SQLite or backup files.

### ☁️ Zero-Config Cloud Backup
- Point Synapse Notebook at any synced folder (**Google Drive for Desktop**, **OneDrive**, etc.). It backs up daily and after every Weekly Review — **no OAuth setup or cloud API credentials needed**:
  - `Synapse 笔记/备份.json`: full structured backup
  - `Synapse 笔记/历史/`: rolling 14-day history snapshots
  - `Synapse 笔记/知识/<Category>.md`: readable Markdown files per knowledge category
- Switching PCs? Wait for your sync client to finish, pick the same folder, and click **Restore from backup** for a smart, newest-wins merge.

### 🎨 Three Themes & Full Bilingual UI
- **Mist**, **Night**, and **Celadon** themes, with automatic Windows light/dark tracking.
- Instant **English / 简体中文 / Follow System** switching in Settings (no restart required) — UI, tray menu, window titles, notifications, and AI outputs all switch together.

---

## Keyboard Shortcuts

| Context | Shortcut | Action |
| :--- | :--- | :--- |
| Global Capture | `Ctrl + Alt + Q` (customizable) | Capture selected text and open the category popup |
| Global Skill Search | `Ctrl + Alt + S` (customizable) | Search skills using the currently selected task text |
| Capture Popup | `1` / `2` / `3` / `4` | Save immediately as Idea / Skill / Knowledge / Next Action |
| Capture Popup | `Tab` → `Enter` / `Alt+1~4` | Add a reason and save |
| Capture Popup | `Esc` | Cancel and close popup |
| Find Skills / Focus | `Ctrl + Enter` | Run search / Save Current Focus |

---

## Installation & Upgrades

- **Recommended**: [Download the latest installer `Synapse-Notebook-setup.exe`](https://github.com/licharlie1220-beep/Synapse-notebook/releases/latest/download/Synapse-Notebook-setup.exe) (always points to the latest release), or grab the versioned installer from [Releases](https://github.com/licharlie1220-beep/Synapse-notebook/releases/latest).
- **Requirements**: Windows 10 / 11 (64-bit). Installs per-user with **no administrator privileges required**. Upgrading in place preserves all notes and settings.
- **Data location**: `%APPDATA%\com.synapse.notebook\synapse.db` (SQLite). Uninstalling never deletes it.
- **Chinese names you may see**: for upgrade compatibility, the installer, Start menu entry, and backup folders keep the original name `Synapse 笔记` (backup files: `备份.json` = backup, `历史/` = history, `知识/` = knowledge).
- For SmartScreen prompts and uninstall steps, see [docs/INSTALL.md](docs/INSTALL.md).
- Want to test the latest dev build? Download artifacts from **Actions → Build Windows installer → Artifacts**.

<details>
<summary>Maintainer release workflow</summary>

1. Bump the version in `package.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, and `src-tauri/tauri.conf.json`, add `docs/releases/vX.Y.Z.md`, and merge to `main`.
2. Run **Actions → Release → Run workflow** to build and create a draft Release.
3. Review the draft on the Releases page and click **Publish release** (creates the `vX.Y.Z` tag). Keep both the versioned installer and `Synapse-Notebook-setup.exe`.

</details>

---

## Known Limitations

- **Text capture**: Simulates `Ctrl+C` and restores the clipboard (retries once, then falls back to Windows UI Automation):
  - Copy-protected pages/PDFs, elevated (Administrator) windows, and image-only scanned PDFs cannot be captured.
  - Clipboard restoration preserves plain text and images (rich text formatting and copied file lists are not restored); if Windows `Win+V` clipboard history is enabled, the capture appears in history.
  - Step-by-step capture diagnostics (without note text) are logged to `%APPDATA%\com.synapse.notebook\capture.log`.
- **Hotkey conflicts**: Only globally registered conflicts can be detected automatically; app-local shortcuts must be verified by trying them.
- **Web URLs**: Page URLs are not captured yet (requires a browser extension).

---

## Development & Architecture

Prerequisites: Rust (stable), Node.js 22, and on Windows: VS Build Tools + WebView2.

```bash
npm ci
npx tauri dev                  # Run in development mode
npx tauri build                # Build NSIS installer under src-tauri/target/release/bundle/nsis/
cd src-tauri && cargo test --lib
```

The frontend is zero-build vanilla HTML / CSS / JS (`ui/`); the Rust backend lives in `src-tauri/src/`:

| Module | Responsibility |
| :--- | :--- |
| `db.rs` | SQLite storage, schema migrations (`PRAGMA user_version = 5`), backup import/export |
| `selection.rs` | Windows selection capture (clipboard simulation + UI Automation fallback) |
| `lib.rs` | System tray, global hotkeys, window lifecycle, Tauri commands & background summaries |
| `i18n.rs` | System locale detection & bilingual preference management |
| `schedule.rs` / `review.rs` | Weekly review scheduling, notifications, todos & history |
| `ai.rs` | Optional AI client (Gemini / DeepSeek / OpenAI-compatible) |
| `search.rs` / `skills.rs` | Keyword & vector similarity scoring, Find Skills & Focus relevance |
| `backup.rs` | Sync-folder backup, 14-day history pruning & Markdown knowledge export |

---

## Roadmap

- **0.1**: Global text capture + local SQLite storage + browse & search
- **0.2**: Weekly Review workflow + Next Week's Todos + optional Gemini suggestions
- **0.3**: Semantic Find Skills + Search Hotkey + zero-config cloud folder backup
- **0.4**: Choice of AI provider (Gemini / DeepSeek / OpenAI-compatible) + UI redesign
- **0.5**: Pinned Next Action queue + reasons for saving + Starred notes
- **0.6**: AI summaries & batch backfill + Current Focus relevance sorting + 3 themes + **Full English & Chinese support (0.6.4)**

---

## License & Commercial Licensing

Synapse Notebook is free and open-source software licensed under [GNU AGPL-3.0-or-later](LICENSE). Copyright (C) 2026 licharlie1220-beep.

- **Free for everyone** — personal and commercial use are both permitted with no fees or permission needed.
- You may inspect, modify, and redistribute the software (including for a fee), provided that **any modified distribution is also licensed under AGPL-3.0** with the original copyright notice preserved (and network users of modified versions must be offered the corresponding source).
- **Need to embed this code in a closed-source product** or require a non-AGPL license? Open an issue in this repository to inquire about commercial licensing.
- Third-party components bundled in the installer remain under their respective licenses (see `THIRD-PARTY-NOTICES.html` in the install directory).
- Versions `0.6.2` and earlier were released under the MIT license and remain MIT-licensed; newer versions use AGPL-3.0-or-later.

### Name & Icon

The names "Synapse Notebook" and "Synapse 笔记" and the application icon represent official builds of this project and are not granted under the open-source license. Redistributed modified builds should use a different name and icon to avoid confusion (stating "modified from Synapse Notebook" is fine).

## Contributing

Issues and pull requests are welcome! Please read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a PR (first-time contributors must agree to the contributor license terms).
