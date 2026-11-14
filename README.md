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

* 💸 **100% Free & Unrestricted:** All features are available immediately out of the box — no subscriptions, no paywalls, no trial periods, and no hidden fees.
* 🔄 **Unlimited Sync Across Devices:** Keep all your notes and databases in sync across your computers and devices without artificial caps or cloud quotas.
* 📝 **Modern & Fast Block Editor:** Clean, distraction-free writing with full Markdown support, LaTeX math equations (KaTeX), interactive task lists, syntax-highlighted code, and page links.
* 📊 **Flexible Custom Databases:** Organize anything with tables, lists, and boards. Define custom fields and data types, build multi-condition filters, formulas, and sorts.
* 🔒 **Local-First & Private:** Everything is stored locally on your device in a fast SQLite database. No mandatory accounts, telemetry, or third-party cloud lock-in.

---

## 🛠️ Tech Stack

* **Desktop Runtime:** [Rust](https://www.rust-lang.org/) + [Tauri v2](https://tauri.app/) (lightweight native WebView2 wrapper, ~115 MB RAM)
* **Frontend:** [Svelte 5](https://svelte.dev/) (Runes), TypeScript, Vite
* **Storage & Local Engine:** Bundled SQLite (`rusqlite`) with WAL mode
* **Editor:** [TipTap](https://tiptap.dev/) / ProseMirror with KaTeX LaTeX typesetting
* **Sync & Merge:** Yjs CRDTs with hybrid logical clocks (HLC)

---

## 🚀 Getting Started

### For Users
Download the ready-to-run installer or portable version for Windows from [Releases](https://github.com/keeojxexod/samata/releases). Install and start taking notes right away — no registration or cloud setup required.

### For Developers

**Prerequisites:**
* [Node.js](https://nodejs.org/) (v20 or newer)
* [Rust](https://rustup.rs/) (stable toolchain)
* Windows: Visual Studio C++ Build Tools ("Desktop development with C++")

**Run in development mode:**
```bash
# 1. Clone the repository
git clone https://github.com/keeojxexod/samata.git
cd samata

# 2. Install dependencies
npm install

# 3. Launch the desktop app with hot reload
npm run app
```

**Build production installer:**
```bash
npm run bundle
```

---

## 🗺️ Roadmap

- [x] Local-first SQLite database architecture with fast search
- [x] Robust conflict-free document merge and sync engine
- [x] Complete Russian and English localizations
- [ ] **Android Version:** Touch-friendly UI adaptation and native Android app (.apk)
- [ ] **Instant Real-Time Sync Server:** Lightweight self-hostable synchronization server for instant multi-device updates
- [ ] **Linux Version:** Native desktop packages (.deb, AppImage)
- [ ] **macOS & iOS Support:** Apple platform builds (planned for later stages)

---

## 📜 Attribution & Gratitude

Samata originated as an independent fork of [Thought Desk](https://github.com/kusule1351-hue/thought-desk) by **Khuselbayar Enkhmunkh (Kusule)**.

We express our deepest and most sincere gratitude to Kusule for his tremendous work, exquisite architectural craftsmanship, and immense dedication to open-source software. Without his foundational work, creating Samata would not have been possible.

Samata is free and open-source software licensed under the **[GNU Affero General Public License v3.0 or later](LICENSE)**.

The user interface incorporates the [Inter](https://rsms.me/inter/) font family by Rasmus Andersson (SIL Open Font License 1.1).
