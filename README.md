<div align="center">

<img src="public/logo.png" width="96" height="96" alt="Samata Logo">

# Samata

**A local-first desktop app for notes, daily planning, databases, and files.**

[![License: AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-blue.svg)](LICENSE)
[![Tauri](https://img.shields.io/badge/Tauri-v2-24C8D8?logo=tauri&logoColor=white)](https://tauri.app)
[![Svelte](https://img.shields.io/badge/Svelte-5-FF3E00?logo=svelte&logoColor=white)](https://svelte.dev)
[![Rust](https://img.shields.io/badge/Rust-1.80+-orange?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![SQLite](https://img.shields.io/badge/SQLite-Local--First-003B57?logo=sqlite&logoColor=white)](https://sqlite.org)

</div>

---

## Free & Private

- **Completely free:** Every feature works out of the box. No subscriptions, paid tiers, trials, or hidden fees.
- **No sign-up required:** No accounts, no login screens, and no telemetry.
- **Free sync:** Sync your notes, databases, and attached files across your devices using any shared folder (OneDrive, Google Drive, Dropbox, Syncthing, NAS, etc.) with no cloud limits.
- **Your data stays on your computer:** Everything is stored locally in SQLite and a local files folder, with full Markdown export.

---

## What It Can Do

- **Daily notes (Today):** Start writing right away on today's page, or open it from anywhere with a global shortcut (`Ctrl+Shift+Space`).
- **Block editor:** Write with Markdown shortcuts, code blocks, callouts, toggles, tables, KaTeX math equations, inline tasks, and links to pages (`@` / `#`).
- **Tasks & reminders:** Track tasks across pages in one place, set due dates, and get desktop reminder notifications.
- **Custom databases:** Create databases and view them as **Table**, **Board**, **List**, **Gallery**, **Calendar**, **Chart**, **Timeline**, or **Form**, with filters, sorts, grouping, formulas, and rollups.
- **Files & attachments:** Drag and drop files onto any page, browse all attachments in the **Files** database (Table, Board, List, Gallery), open them in their default apps, and keep them synced across devices.

---

## Tech Stack

- **Desktop & Backend:** Rust + [Tauri v2](https://tauri.app/)
- **Frontend:** [Svelte 5](https://svelte.dev/), TypeScript, Vite
- **Storage:** Bundled SQLite (`rusqlite`, WAL mode) + local `files/` library
- **Editor:** [TipTap](https://tiptap.dev/) / ProseMirror + KaTeX
- **Sync:** Yjs CRDTs + Hybrid Logical Clocks (HLC) + folder-based sync

---

## Getting Started

Download the ready-to-run Windows build from [Releases](https://github.com/keeojxexod/samata/releases) and launch it — no setup or registration needed.

---

## Acknowledgements

Samata started as a fork of [Thought Desk](https://github.com/kusule1351-hue/thought-desk) by **Khuselbayar Enkhmunkh (Kusule)**.

Many thanks to Kusule for the original architecture, clean codebase, and open-source contribution that made this project possible.
