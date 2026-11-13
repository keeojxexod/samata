<div align="center">

<img src="public/logo.png" width="96" height="96" alt="Samata Logo">

# Samata

**A fast, private, local-first workspace for notes, docs, and databases.**

Everything you need to write, plan, and organize — completely offline, blazingly fast, and under your control.

[![License: AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-blue.svg)](LICENSE)
[![Tauri](https://img.shields.io/badge/Tauri-v2-24C8D8?logo=tauri&logoColor=white)](https://tauri.app)
[![Svelte](https://img.shields.io/badge/Svelte-5-FF3E00?logo=svelte&logoColor=white)](https://svelte.dev)
[![Rust](https://img.shields.io/badge/Rust-1.80+-orange?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![SQLite](https://img.shields.io/badge/SQLite-Local--First-003B57?logo=sqlite&logoColor=white)](https://sqlite.org)

</div>

<br>

## ✨ Highlights

* 🔒 **100% Local-First & Private:** All notes, databases, and attachments live directly on your device in a local SQLite database. No mandatory accounts, telemetry, or third-party cloud lock-in.
* 🔄 **Peer-to-Peer Folder Sync:** Synchronize changes between devices using Syncthing, local shared folders, or cloud drives via distributed vector clocks, deltas, and tombstones.
* ✍️ **CRDT-Powered Text Sync (Yjs):** Real-time, conflict-free collaborative editing engine with seamless merge and character-level history.
* 📊 **Relational Databases:** Structure your information with tables, lists, and calendar views. Add custom properties (text, numbers, multi-select tags, dates), complex filters, and multi-column sorting.
* 📝 **Modern Block Editor:** Slash commands (`/`), Markdown shortcuts, LaTeX math rendering with KaTeX, code blocks with syntax highlighting, task lists, and bidirectional linked mentions (`[[page]]`).
* ⚡ **Lightweight & Resource Friendly:** Built on Tauri v2 and Svelte 5 instead of heavy Electron runtimes. Instant startup, tiny disk footprint, and minimal RAM usage.
* 🌐 **Multi-Language Support:** Fully localized in English, Russian, and Spanish.

---

## 🛠️ Tech Stack

* **Core & Backend:** [Rust](https://www.rust-lang.org/), [Tauri v2](https://tauri.app/), [rusqlite](https://github.com/rusqlite/rusqlite) (bundled SQLite)
* **Frontend:** [Svelte 5](https://svelte.dev/) (Runes), TypeScript, Vite
* **Rich Text Editing:** [TipTap](https://tiptap.dev/), [ProseMirror](https://prosemirror.net/)
* **Conflict Resolution & CRDT:** [Yjs](https://yjs.dev/), [yrs](https://github.com/y-crdt/ypy/tree/main/crates/yrs)
* **Styling & Icons:** Native CSS with design tokens, SVG iconography

---

## 🚀 Getting Started

### Prerequisites

* [Node.js](https://nodejs.org/) (v20 or newer)
* [Rust](https://rustup.rs/) (stable toolchain)
* **Platform build tools:**
  * **Windows:** Visual Studio C++ Build Tools ("Desktop development with C++")
  * **macOS:** Xcode Command Line Tools (`xcode-select --install`)
  * **Linux:** WebKit2GTK and build dependencies:
    ```bash
    sudo apt install build-essential libwebkit2gtk-4.1-dev libssl-dev libappindicator3-dev librsvg2-dev patchelf
    ```

### Installation & Development

```bash
# 1. Clone the repository
git clone https://github.com/keeojxexod/samata.git
cd samata

# 2. Install frontend dependencies
npm install

# 3. Run the desktop application with live reload
npm run app
```

### Production Build

```bash
# Compile optimized desktop installer / package
npm run bundle
```

---

## 🗺️ Roadmap

- [x] Local-first SQLite storage architecture
- [x] Peer-to-peer folder synchronization with CRDT vector clocks
- [x] Yjs integration for concurrent text merge
- [x] Full Russian localization
- [ ] **Android & Mobile:** Touch-adapted UI and native APK builds via Tauri v2
- [ ] **Real-time Sync Server:** Optional lightweight WebSocket relay for sub-second syncing across different networks
- [ ] **End-to-End Encryption (E2EE):** Zero-knowledge client-side encryption for synced data

---

## 📜 Attribution & License

Samata is free and open-source software licensed under the **[GNU Affero General Public License v3.0 or later](LICENSE)**.

### Upstream Acknowledgment
Samata originated as an independent fork of [Thought Desk](https://github.com/kusule1351-hue/thought-desk) by Khuselbayar Enkhmunkh and contributors. It has been extensively refactored with a local-first focus, Yjs CRDT synchronization, peer-to-peer folder sync, and new platform targets.

The user interface incorporates the [Inter](https://rsms.me/inter/) font family by Rasmus Andersson (SIL Open Font License 1.1).
