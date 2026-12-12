# Elaina — Breathing Desktop Companion & Multimodal VN RP Theater / 桌面伴侣与多模态视觉小说剧场

> *"没错，就是本小姐！" — 伊蕾娜 (Elaina)*

A personal desktop AI companion and SillyTavern-compatible multimodal Visual Novel RP Theater (`《妮可冒险谭》`) built with **Rust**, **Tauri v2**, and **React**. Elaina runs with **zero runtime Python subprocesses** and **zero external database setup** (embedded SQLite by default, optional PostgreSQL 18), combining a native D3D11 / Web Canvas animated companion with pixel-accurate 7-zone physics, pure-Rust ONNX TTS, Lumos life simulation, and a full-featured, sandbox-isolated SillyTavern card/preset/worldbook runtime.

---

一个基于 **Rust、Tauri v2 和 React** 构建的个人桌面 AI 伴侣与兼容 SillyTavern 生态的多模态视觉小说剧场（`《妮可冒险谭》`）。运行时**零 Python 子进程依赖**、**开箱内置 SQLite 零外部数据库前置**（同时保留 PostgreSQL 18 兼容），融合了原生 D3D11 / Web Canvas 七部位物理交互舞台、纯 Rust ONNX 语音合成、Lumos 生命模拟，以及自带隔离沙盒与原生更新中心的剧场 RP 引擎。

---

## Features / 核心功能

### 1. Desktop Companion & Lumos / 桌面伴侣与生命模拟

| Feature / 功能 | Description / 说明 |
|---|---|
| **Animated Companion Stage** | Native Windows D3D11 layered character stage (`elaina-companion-stage`) with Web Canvas fallback; pixel-accurate PSD layer 7-zone interactions (`head` / `cheek` / `chest` / `skirt` / `thigh` / `hand` / `foot`), hover rub, cursor micro-breeze, drag inertia, post-touch lingering postures, tool-free fast-lane LLM touch reactions, and adaptive quiet-idle 30 FPS / active full-refresh VSync pacing. / Windows 原生 D3D11 分层角色舞台（附 Web Canvas 回退），支持基于真实 PSD 图层的 7 部位像素级交互、悬停轻抚与微风轻推、拖拽惯性、触碰后情绪余韵姿态、无工具规划直通互动回复，以及静默待机 30 FPS / 互动满刷新率自适应节能。 |
| **Native Pure-Rust Voice (TTS / ASR)** | Pure-Rust ONNX voice synthesis (`elaina-tts-native`) with official Style-Bert-VITS2 2.7.0-JP-Extra morpheme-level G2P / `word2ph` alignment, DeBERTa context slicing, and rule-based English-to-Katakana fallback, plus remote TTS/ASR APIs. / 纯 Rust ONNX 本地语音合成（完整对齐官方 Style-Bert-VITS2 词粒度 G2P 与 DeBERTa 上下文切片，附未知英文片假名兜底）与远端 TTS/ASR 接口。 |
| **Lumos Life Simulation** | 60-second autonomous life tick maintaining needs, 2D valence/arousal emotions, energy, private internal monologue, daily rhythm, 5-phase relationship evolution, autonomous intentions, and daily diary reflection. / 每 60 秒演化的生命模拟运行时：需求、二维情绪、能量、内部独白、作息节律、五阶段关系、自主意图与每日日记。 |
| **Zero-Config SQLite & Optional PostgreSQL** | Embedded WAL-mode SQLite (`Data/elaina_memory.sqlite`, zero external setup) automatically enabled when `ELAINA_DATABASE_URL` is unset, with full parity to native PostgreSQL 18 for power users and strict Memory Firewall isolation from Theater RP sessions. / 默认零配置内置 WAL SQLite，同时完整保留 PostgreSQL 18 双后端支持，六层伴侣长期记忆与剧场 RP 会话之间严格隔离。 |
| **Vision & Governed Tools** | Permission-controlled desktop capture, multimodal dialogue, and governed web search / weather / tool loop. / 经授权的桌面视觉感知、多模态对话与受管控搜索/天气工具循环。 |

### 2. Multimodal VN RP Theater (`《妮可冒险谭》`) / 多模态视觉小说剧场

| Capability / 能力 | Details / 详情 |
|---|---|
| **SillyTavern Core Compatibility** | Imports PNG / JSON / CHARX v2 & v3 cards (including `extensions.world` / `extra_worlds`, `character_version`, and embedded regexes); true multi-turn `messages[]` assembly with `@D` depth injection, distinct `jailbreak` & `postHistory` slots, `Native` / `MergeConsecutive` / `StrictAlternating` role-merge strategies, Assistant Prefill, CBS macros, sandboxed `boa_engine` EJS (`ST-Prompt-Template` + `await` compatibility), and SillyTavern regex scripts (`{{match}}`, `minDepth`/`maxDepth`, `trimStrings`, JS lookbehind fallback). / 深度兼容酒馆角色卡、预设、正则与类脑 EJS 模板，保留原始多角色尾部破甲与锚点结构。 |
| **Dual-Pipeline Renderer & Isolated Sandbox** | Switch per card between **Grimoire** (sunlit cotton-rag parchment ink typography, zero iframe overhead) and **TavernCompat** (isolated `elaina-sandbox` custom protocol, lazy-loaded local Vue 3 / jQuery / Lodash / Toastr / js-yaml / marked vendor runtimes, SSRF-hardened `/proxy`, standardized `TavernBridge` JSON-RPC, and ST `SlashEngine` for `JS-Slash-Runner` / MVU frontend cards). / 双管线渲染（书卷视图 vs 酒馆原版隔离沙盒），原生运行主流重前端卡与 MVU 状态卡。 |
| **Branch-Isolated Long-Term Memory & Context** | Full Story Tree branching with per-node snapshots of MVU `stat_data`, structured Memory Ledger (`memory_tables`), local EJS/CBS `variables`, and World Info `sticky`/`cooldown` timers; real `tiktoken` (`o200k_base`) token budgeting; zero-intrusion **Sidecar Memory-Table Sync** (background summary model updates tables without polluting main RP prompts); two-tier Chronicles (`small` → auto-consolidating `grand` summaries); and **Branch-Isolated Historical Chat RAG** (cached local E5 + CJK/Latin lexical recall over archived/older turns). / 分支隔离的多层长篇记忆体系、真实 Token 预算、零侵入后台旁路填表、两级卷宗自动归并，以及本分支远古原文精准召回。 |
| **Full SillyTavern World Info Engine** | Supports `selectiveLogic` (`AndAny`/`NotAll`/`NotAny`/`AndAll`), separate `preventRecursion` vs `excludeRecursion`, `sticky`, `cooldown`, `delay`, `probability`, mutual-exclusion `group`/`groupWeight`, per-entry & global `scan_depth`, visible-only scanning, and a persistent in-memory E5 embedding cache. / 完整支持酒馆世界书时序、逻辑、互斥分组与持久化 E5 向量缓存。 |
| **Native Codex Updates Center (`更新中心`)** | Subscribe cards, worldbooks, presets, or combined bundles to **Manifest JSON**, **GitHub Releases** (with optional mirror prefix), **Direct URL** (`ETag`/`SHA-256`), or **Local Sync Folders**; performs ID-preserving in-place upgrades (keeping sessions, voice bindings & user preset toggles intact) with live Diff preview, SSRF-hardened downloads, and automatic timestamped JSON backups (`Data/Theater/Backups/`) for 1-click rollback. / 原生卡包/世界书/预设更新中心，原位升级不丢存档与开关，自动备份一键回滚。 |
| **Multi-Provider LLM & Illustration Studio** | Supports OpenAI-compatible (DeepSeek, DashScope, etc.), Anthropic Claude (with extended thinking & cache metrics), Google Gemini, and Vertex AI, plus multi-provider scene backdrop / Event CG generation and real-time usage/cost ledger. / 支持主流模型协议、思考链折页、缓存命中率统计与多引擎场景插画生成。 |

---

## Architecture / 架构

```text
elaina-rs/
├── crates/
│   ├── core/                Rust 核心 — 对象协议、伴侣对话、记忆防火墙、Lumos、剧场 RP 引擎
│   │   └── src/
│   │       ├── interface/   版本化对象协议（AppCommand / ObjectEvent / SecurityGuard）
│   │       ├── domain/      Lumos 生命领域 + 剧场卡片/预设/世界书/正则/记忆隔离契约
│   │       ├── service/     对话、语音、视觉、记忆、剧场性能栈（prompt_assembler / ejs / mvu / lorebook / history_rag / asset_updater / slash_engine）
│   │       ├── infra/       PostgreSQL、多协议 LLM 客户端（OpenAI / Anthropic / Gemini / Vertex）、本地 E5、配置加载
│   │       └── runtime/     运行时调度、剧场管理器（theater / theater_bridge / theater_updater）
│   ├── tauri/               Tauri v2 外壳 — 窗口、托盘、全局热键、elaina-sandbox 隔离自定义协议与 SSRF 代理
│   ├── tts-native/          纯 Rust ONNX 本地 TTS 引擎（Style-Bert-VITS2 / GPT-SoVITS ONNX）
│   └── companion-stage/     Windows 原生 D3D11 分层伴侣舞台渲染器
└── Web/                     React 19 + TypeScript + Tailwind CSS v4 + Vite 7 前端
    └── src/
        ├── Service/         命令总线（commandBus）、剧场 API（theaterApi）、音频与设置 hooks
        ├── Sandbox/         独立打包的隔离沙盒宿主（host.html + bridge.js + 本地懒加载 vendor）
        ├── UI/              桌面伴侣舞台、魔法扉页、星相仪设置、剧场（Grimoire / TavernCompat / 藏书阁 / 更新中心）
        └── components/      MascotCanvas（Web Canvas 渲染与碰撞检测）

Config/                      运行期配置（setting.yaml 与提示词模板）
Data/                        运行期本地数据（Data/Theater/catalog.json、Avatars、Assets、Backups）
Startup/                     Windows 已验证调试/发布可执行文件同步目录
Tool/                        离线辅助脚本（PostgreSQL 初始化、语音/PSD 离线工具）
```

All frontend/backend communication passes through the **versioned object protocol**: `AppCommand` → `SecurityGuard` → `dispatch` → `CommandHandler` → `ObjectEvent`.

所有前后端通信均通过**版本化对象协议**流转：`AppCommand` → `SecurityGuard` → `dispatch` → `CommandHandler` → `ObjectEvent`。

---

## Installation & Quickstart / 安装与快速开始

### Option A. Prebuilt Windows Installer (Recommended for End Users / 普通用户推荐)

1. Download the **Windows NSIS Installer (`Elaina_1.0.0_x64-setup.exe`)** from **GitHub Releases** (built automatically by `.github/workflows/release.yml`).
2. Launch Elaina — **no PostgreSQL, no Python, and no `.env` editing required**:
   - The original 41-layer **Casual (`私服`)** animated companion avatar (with 8 lip-sync mouth shapes and 4 paired eye expression presets) is bundled out of the box.
   - Embedded SQLite (`Data/elaina_memory.sqlite`) initializes automatically; writable data lives under `%APPDATA%\com.elaina.rust\` and read-only default configs/assets are seeded automatically on first launch.
3. Complete the **3-step Grimoire Setup Wizard (`初次启程手记`)**:
   - **Step 1**: Pick a provider preset (DeepSeek, DashScope, Gemini, Claude, OpenAI, Kimi, GLM, OpenRouter, Ollama, etc.), paste your API key, and click **Test Connection** to verify and load models.
   - **Step 2**: Choose **Text-Only** (default zero-setup), **Remote OpenAI-Compatible TTS (`/audio/speech`)**, or **Local Pure-Rust ONNX TTS** (if a voice pack is placed under `Voice/Engines/ElainaNative/`).
   - **Step 3**: Save directly to `Config/setting.yaml` and enter the Desktop Companion or open **Theater (`《妮可冒险谭》`)**.

### Option B. Build from Source / 源码编译（开发者）

#### Prerequisites / 环境要求

- **OS / 操作系统**:
  - **Windows 10 / 11 (x64)** — primary verified desktop runtime (WebView2 is preinstalled; requires **Visual Studio Build Tools** with *Desktop development with C++* for Rust native crates).
  - **Linux (Ubuntu/Debian)** — compatibility rules enforced; run `bash elaina-rs/scripts/linux/install-prereqs-ubuntu.sh` for WebKitGTK/Tauri system libraries.
- **Rust**: stable toolchain via [rustup](https://rustup.rs) compatible with `elaina-rs/Cargo.lock`.
- **Node.js**: **20.19+** (20.x) or **22.12+** (required by the locked Vite 7 toolchain).
- **Database**: **None required** (embedded SQLite is used automatically). Native **PostgreSQL 18** is optional if you set `ELAINA_DATABASE_URL=postgresql://...`.
- **LLM API Key**: at least one provider key (can be pasted directly in the first-launch Setup Wizard, no `.env` required).
- **Runtime Python**: **Not required** (Python is only used by optional offline utilities under `Tool/`).

#### Step 1. Clone & Install Frontend Dependencies / 克隆仓库并安装前端依赖

```bash
git clone https://github.com/Ortenssia/Elaina.git
cd Elaina
git config core.hooksPath .githooks
npm --prefix elaina-rs/Web ci
```

#### Step 2. Build, Deploy & Launch / 构建、同步并启动

##### Windows (Recommended One-Command Debug Workflow / 推荐日常一键构建部署)

```powershell
# Builds Web bundle (with all 14 frontend gates) + Debug elaina-tauri,
# verifies SHA-256, deploys to Startup/elaina-tauri-debug.exe, and restarts:
pwsh -File elaina-rs/scripts/deploy-debug.ps1

# Optional flags:
#   -NoRestart   Build and sync Startup/elaina-tauri-debug.exe without restarting a running instance
#   -SkipWeb     Skip npm build when only Rust files changed
pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart
```

Or run directly during development from `elaina-rs/`:

```powershell
npm --prefix Web run build
cargo run -p elaina-tauri
```

Other Windows helper scripts:
- `elaina-rs/start_elaina.bat` — launch the desktop binary from the workspace
- `elaina-rs/build_debug.bat` / `elaina-rs/build_release.bat` — standalone Debug / Release builds (`target/release/elaina-tauri.exe`)

##### Linux / macOS

```bash
# Non-mutating environment & config preflight check:
bash elaina-rs/start_elaina.sh --check

# Build frontend & run:
cd elaina-rs
npm --prefix Web run build
cargo run -p elaina-tauri
```

#### Optional: Use Native PostgreSQL 18 Instead of SQLite / 可选：切换本机 PostgreSQL 18

If you prefer PostgreSQL over embedded SQLite, copy `.env.example` to `.env` and run the initializer:

```powershell
cp .env.example .env
pwsh -File Tool/postgres/initialize.ps1
pwsh -File Tool/postgres/health.ps1
```

Whenever `ELAINA_DATABASE_URL` points to `postgresql://...`, Elaina uses PostgreSQL; leaving it unset or blank automatically uses `<data_root>/Data/elaina_memory.sqlite`. See [Config/README.md](Config/README.md) for configuration ownership.

> **First Launch / 首次启动**: On a fresh directory without `Data/Runtime/first_run_state.json`, Elaina opens the 3-step **Grimoire Setup Wizard** to configure your LLM provider & voice mode directly into `Config/setting.yaml`. Whenever frontend files change in source builds, run `npm --prefix elaina-rs/Web run build` (or `deploy-debug.ps1`) before starting the native binary.

---

## Optional Assets & Deployment Boundaries / 可选资源与部署边界

Elaina 1.0.0 bundles the original **Casual (`私服`)** layered avatar out of the box. Additional outfits and local ONNX voice weights are kept outside Git so the installer stays lightweight and free of third-party copyrighted weights:

| Asset / 资源 | Path / 路径 | Description / 说明 |
|---|---|---|
| Bundled default avatar | `Characters/Elaina/Avatars/casual/` | Included in Git & NSIS installer (41 layers, 8 mouth shapes, 4 paired eye presets) |
| Custom avatars (`.elaina-avatar.zip`) | `Characters/Elaina/Avatars/` | Import in-app via Wardrobe settings, or author new layered avatars with the standalone `Workshop/` (Grimoire Atelier) studio |
| Native ONNX TTS voice pack (optional) | `Voice/Engines/ElainaNative/` | Drop-in self-contained Style-Bert-VITS2 ONNX pack (`bert/model_distill_fp16.onnx`, `bert/vocab.txt`, `model/*.onnx`, `model/style_vectors.npy`, `jpreprocess-dict/naist-jdic/`, `ort-dml/`). See [elaina-rs/scripts/tts_onnx/README.md](elaina-rs/scripts/tts_onnx/README.md) |
| Remote TTS API (optional) | Settings (`星相仪`) | Any OpenAI-compatible `POST /audio/speech` endpoint (supports zh/ja/en with zero local model footprint) |
| Private asset restore | [MODEL_AND_RAW_DATA_BACKUP.md](elaina-rs/Docs/reference/MODEL_AND_RAW_DATA_BACKUP.md) | Maintainer restore procedure for private model/asset backups |

- **Path Resolution (`paths.rs`)**: Precedence is `ELAINA_ROOT` → `portable.flag` beside the executable → Git source workspace (`elaina-rs/Cargo.toml`) → OS app-data directory (`%APPDATA%\com.elaina.rust\` on installed Windows builds, with read-only defaults seeded automatically from Tauri's `resource_dir`).
- **Backup & Upgrade Safety**: Before major upgrades, stop the app and back up `Config/`, `Characters/`, and `Data/` (including `Data/elaina_memory.sqlite` and `Data/Theater/catalog.json`; if using PostgreSQL, also run `pg_dump --format=custom` and back up `.env`).

---

## Environment Variables / 环境变量参考

| Variable / 变量 | Required / 必填 | Purpose / 用途 |
|---|---|---|
| `ELAINA_DATABASE_URL` | Optional / 可选 | Leave unset for embedded SQLite; set `postgresql://...` for PostgreSQL 18 or `sqlite://<path>` for a custom SQLite path |
| `MAINMODELAPI_BASE_URL` | Optional | Optional `.env` endpoint override (can instead be configured in Setup Wizard / Settings) |
| `MAINMODELAPI_API_KEY` | Optional | Optional `.env` API key override |
| `MULTIMODELAPI_BASE_URL` | Optional | Multimodal / Vision / ASR endpoint |
| `MULTIMODELAPI_API_KEY` | Optional | Multimodal / Vision / ASR API key |
| `ELAINA_ROOT` | Optional | Override auto-detected writable data & resource root |
| `ELAINA_LOG_LEVEL` | Optional | Tracing verbosity (`error` / `warn` / `info` / `debug` / `trace`) |
| `ELAINA_DEVTOOLS` | Optional | Open WebView DevTools in debug sessions |
| `ELAINA_DISABLE_NATIVE_STAGE` | Optional | Force Web Canvas fallback instead of Windows D3D11 native stage |
| `ELAINA_SKIP_WEB_BUILD` | Optional | Set `1` to skip Tauri's `build.rs` frontend rebuild check |
| `ELAINA_SEARCH_BACKEND` / `ELAINA_SEARCH_API_KEY` | Optional | External web search provider configuration |
| `ELAINA_EMBEDDING_MODEL` | Optional | Override semantic embedding model identifier |

## Development & Verification / 开发与验证

Read [elaina-rs/Docs/ENGINEERING_GUIDE.md](elaina-rs/Docs/ENGINEERING_GUIDE.md) before editing governed files (plan-first protocol enforced locally by `.githooks/pre-commit`). Run commands from `elaina-rs/`:

```bash
# Rust workspace checks & tests (no PostgreSQL required for core SQLite/paths/theater/tts/stage suites)
cargo check --workspace
cargo test -p elaina-core --lib "infra::loader::paths"
cargo test -p elaina-core --lib "infra::database::sqlite_memory"
cargo test -p elaina-core --lib "service::dialogue"
cargo test -p elaina-core --lib "service::performance"
cargo test -p elaina-tts-native --features ort-runtime
cargo test -p elaina-companion-stage
cargo test -p elaina-tauri --lib

# Frontend build (tsc + 14 static/runtime gates + vite build) & Theater stage checks
npm --prefix Web run build
node Web/scripts/check-theater-stage.mjs
node Web/scripts/check-theater-compat-runtime.mjs
npm --prefix Web run check:docs
```
### Key Documentation / 核心文档

| Document / 文档 | Content / 内容 |
|---|---|
| [elaina-rs/README.md](elaina-rs/README.md) | Rust workspace layout, system model, and development gates / 工作区结构与开发门禁 |
| [elaina-rs/Docs/README.md](elaina-rs/Docs/README.md) | Active documentation entry point / 文档总入口 |
| [elaina-rs/Docs/ENGINEERING_GUIDE.md](elaina-rs/Docs/ENGINEERING_GUIDE.md) | Mandatory change protocol & specialized-doc reading matrix / 工程规范 |
| [elaina-rs/Docs/STATUS.md](elaina-rs/Docs/STATUS.md) | Single version source, module states, active programs & known risks / 当前状态页 |
| [elaina-rs/Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md](elaina-rs/Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md) | Main redesign roadmap (Breathing Companion & VN Theater) / 主线重构路线 |
| [elaina-rs/Docs/programs/THEATER_PRESET_WORLDBOOK_CODEX_PLAN.md](elaina-rs/Docs/programs/THEATER_PRESET_WORLDBOOK_CODEX_PLAN.md) | Theater SillyTavern fidelity, memory/RAG, Codex & Updates Center plan / 剧场核心与更新中心记录 |
| [elaina-rs/Docs/programs/THEATER_TAVERN_COMPAT_RUNTIME_PLAN.md](elaina-rs/Docs/programs/THEATER_TAVERN_COMPAT_RUNTIME_PLAN.md) | Dual-pipeline rendering, `elaina-sandbox` protocol, `TavernBridge` & `SlashEngine` / 沙盒与桥接架构 |
| [elaina-rs/Docs/programs/PORTABLE_DISTRIBUTION_AND_SQLITE_PLAN.md](elaina-rs/Docs/programs/PORTABLE_DISTRIBUTION_AND_SQLITE_PLAN.md) | Path decoupling, zero-config embedded SQLite, Grimoire Setup Wizard & Windows NSIS/portable CI / 零前置安装与便携分发计划 |
| [elaina-rs/Docs/programs/PERFORMANCE_OPTIMIZATION_AND_RENDERER_PLAN.md](elaina-rs/Docs/programs/PERFORMANCE_OPTIMIZATION_AND_RENDERER_PLAN.md) | Multi-wave performance, quiet-idle D3D11 pacing, chunk splitting & HTTP/SQLite tuning / 性能与渲染演进记录 |
| [elaina-rs/Docs/reference/BACKEND_PROTOCOL.md](elaina-rs/Docs/reference/BACKEND_PROTOCOL.md) | Versioned object protocol contract / 对象协议规范 |
| [elaina-rs/Docs/reference/CORE_INTERNAL_BOUNDARY_STANDARD.md](elaina-rs/Docs/reference/CORE_INTERNAL_BOUNDARY_STANDARD.md) | Internal layer boundaries for `crates/core` / 核心边界规范 |
| [elaina-rs/Docs/reference/LINUX_COMPATIBILITY_PLAN.md](elaina-rs/Docs/reference/LINUX_COMPATIBILITY_PLAN.md) | Linux compatibility rules & notes / Linux 兼容说明 |
| [elaina-rs/Docs/PRERELEASE_CHECKLIST.md](elaina-rs/Docs/PRERELEASE_CHECKLIST.md) | Release checklist / 发布检查清单 |

---

## Disclaimer / 免责声明

This project is a **character companion and interactive-fiction framework**. It does not distribute copyrighted character assets, voice samples, character model weights, or any third-party intellectual property.

本项目是一个**角色伴侣与互动小说框架**，不分发任何受版权保护的角色资源、语音样本、角色模型权重或第三方知识产权。

- The repository contains no copyrighted character-specific assets. Character names, personalities, and visual designs referenced in documentation are for demonstration purposes only and remain the property of their respective rights holders. / 仓库中不含任何受版权保护的角色专属资源。文档中引用的角色名称、性格和视觉设计仅作演示用途，版权归各自权利人所有。
- Voice synthesis reference audio and interaction voice files are **not** included. Users must provide their own legally acquired voice samples. / 语音合成参考音频和交互语音文件**不包含**在内。用户需自行提供合法获取的声音样本。
- Users who add Live2D support are responsible for complying with the [Live2D Cubism SDK License](https://www.live2d.com/en/download/cubism-sdk/). / 用户若添加 Live2D 支持，需自行遵守 [Live2D Cubism SDK 许可协议](https://www.live2d.com/en/download/cubism-sdk/)。
- Web search, remote card/worldbook updates, and optional image generation depend on the configured provider, credentials, and user-approved sources. / 网页搜索、远端卡包/世界书更新与可选图片生成均依赖用户自行配置的提供商、凭据与授权更新源。

Users are solely responsible for ensuring that any character content, voice data, and API usage comply with applicable laws and third-party terms.

用户对确保角色内容、语音数据和 API 使用符合适用法律及第三方条款负全部责任。

## License / 许可

[GPL-3.0](LICENSE)
