# Elaina — Desktop Companion OS / 桌面伴侣操作系统

> *"没错，就是本小姐！" — 伊蕾娜 (Elaina)*

A personal desktop AI companion featuring a Live2D mascot, bilingual voice interaction, persistent memory, autonomous life simulation, task scheduling, a coding-agent orchestration plane, and a mobile-ready protocol surface. Built with Rust, Tauri v2, and React.

---

一个搭载 Live2D 看版娘的个人桌面 AI 伴侣，支持双语语音交互、持久记忆、自主生命模拟、任务调度、编程代理编排和移动端协议。基于 Rust、Tauri v2 和 React 构建。

---

## Features / 功能

### Core Companion / 核心伴侣

| Feature | Description |
|---|---|
| **Live2D Mascot** | Transparent-window character rendering with mood-driven expressions, hit-test interaction, and procedural mouth animation. |
| **Bilingual Dialogue** | Japanese voice output (TTS) + simplified Chinese subtitles via LLM APIs (DeepSeek, DashScope, OpenAI-compatible). |
| **Voice Interaction** | Push-to-talk or continuous ASR → LLM → TTS pipeline. |
| **Vision Awareness** | Periodic desktop screenshot capture for contextual commentary. |
| **Memory System** | Episodic, semantic, preference, procedural, relationship, and reviewed-lore layers backed by native PostgreSQL. |
| **OS Console** | Operator cockpit: readiness gate, scheduler, task/action queues, memory inspector, TTS services, security audit. |

| 功能 | 说明 |
|---|---|
| **Live2D 看版娘** | 透明窗口角色渲染，表情随心情变化，支持点击交互和程序化口型动画。 |
| **双语对话** | 日文语音输出 + 简体中文字幕，通过 LLM API 驱动。 |
| **语音交互** | 按键说话或持续录音 → ASR → LLM → TTS 全链路。 |
| **视觉感知** | 定时截取桌面截图，提供上下文评论。 |
| **记忆系统** | 情景、语义、偏好、程序、关系和经审核世界书六层记忆，由本机 PostgreSQL 持久化。 |
| **OS 控制台** | 运维面板：就绪检查、调度器、任务队列、记忆查看、TTS 服务、安全审计。 |

### Life OS v5 — 生命模拟

Elaina has a **mind and life**, not just tools. The Life Simulation Runtime ticks every 60 seconds alongside the scheduler, maintaining:

- **Needs** — curiosity, expression, connection, rest (satisfaction/decay curves)
- **Emotions** — 2D valence/arousal model with inertia, blending, and event-driven perturbation
- **Energy** — recharge/deplete model keyed to time of day and interaction density
- **Internal Monologue** — private thought stream (200-entry ring buffer, never injected into dialogue)
- **Time Awareness** — daily rhythm profiles, seasonal sense, absence detection
- **Relationship Evolution** — five-phase model (stranger → acquaintance → companion → close friend → intimate)
- **Autonomous Intentions** — LifeIntent generation with TTL, priority competition, and proactive-mode gating
- **Diary & Self-Reflection** — first-person daily diary entries and growth markers (v5.6+)
- **Environmental Awareness** — user presence tracking and activity pattern learning (v5.7+)

伊蕾娜拥有**心灵与生命**，而不仅仅是工具。生命模拟运行时每 60 秒与调度器一起 tick，维护需求、情感、能量、内部独白、时间感知、关系进化、自主意图和日记/反思。

### Coding Agent Orchestration / 编程代理编排

Elaina coordinates installed coding tools (Codex, Claude Code) through governed capabilities:

- **9 registered capabilities** — start, message, cancel, collect-diff, collect-artifacts, approve, discard
- **Worktree-first isolation** — every coding session runs in an isolated git worktree, never touching the main checkout
- **Three-tier message delivery** — control daemon (same-runtime) → local CLI follow-up → recorded-only
- **Structured approval flow** — dialogue intent detection → planned session → visible approval → dispatch → review → merge/discard
- **Restart recovery** — PID-based detection of lost processes after Elaina restart
- **MCP bridge** — detachable JSON-over-stdio adapter with retry and standard error codes
- **Mobile relay** — HTTP server (`ELAINA_MOBILE_HTTP_PORT`) with Bearer token auth

伊蕾娜通过受管控的能力来编排本地编程工具（Codex、Claude Code），包括 worktree 隔离、三级消息投递、结构化审批流、重启恢复、MCP 桥接和移动端中继。

---

## Architecture / 架构

```
elaina-rs/
├── crates/core/         Rust 核心 — 对话、记忆、语音、视觉、生命引擎、编程代理
│   └── src/
│       ├── interface/   对象协议、命令/事件类型、安全守卫
│       ├── engine/      对话引擎、多模态引擎、生命引擎、表达式解析
│       ├── service/     对话、语音(TTS/ASR)、视觉、记忆、代理、主动OS
│       ├── domain/      生命模拟：需求、情感、能量、时间、关系、独白、意图
│       ├── infra/       数据库、加载器、编码代理适配器、VFS、进程管理
│       ├── runtime/     运行时注册、命令分发、安全模型、设置
│       ├── renderer/    Live2D 渲染状态、布局、气泡/看版娘/工具栏
│       └── plugin/      插件系统、清单、运行时发现
├── crates/tauri/        Tauri 外壳 — IPC 命令、窗口管理、移动端服务器
└── Web/                 React + TypeScript + PixiJS 前端
    └── src/
        ├── Service/     命令总线、hooks（启动、聊天、音频、设置等）
        ├── UI/          组件（伴侣舞台、设置面板、OS 控制台、加载界面）
        ├── Renderer/    程序化 Live2D 渲染器
        └── components/  MascotCanvas（运动控制、绘制、碰撞检测）

Tool/                   开发者工具 — 语音管道、原著解析、世界书待审稿、PSD 处理
```

All communication goes through a **versioned object protocol**: `AppCommand` → `SecurityGuard` → `dispatch` → `CommandHandler` → `ObjectEvent`.

所有通信都通过**版本化对象协议**：`AppCommand` → `SecurityGuard` → `dispatch` → `CommandHandler` → `ObjectEvent`。

---

## Quickstart / 快速开始

### Prerequisites / 环境要求

- [Rust](https://rustup.rs) toolchain compatible with `elaina-rs/Cargo.lock`
- [Node.js](https://nodejs.org) 20.19+ (20.x) or 22.12+, as required by the locked Vite toolchain
- Native PostgreSQL 18 with a local application database
- API keys for at least one LLM provider (DeepSeek, DashScope, or any OpenAI-compatible endpoint)

### 1. Clone & Install / 克隆并安装

```bash
git clone https://github.com/Ortenssia/elaina.git
cd elaina
```

### 2. Configure API Keys / 配置 API 密钥

```bash
cp .env.example .env
```

Edit `.env` / 编辑 `.env`：

```env
MAINMODELAPI_BASE_URL="https://api.deepseek.com"
MAINMODELAPI_API_KEY="sk-your-key-here"

MULTIMODELAPI_BASE_URL="https://dashscope.aliyuncs.com/compatible-mode/v1"
MULTIMODELAPI_API_KEY="sk-your-key-here"

ELAINA_DATABASE_URL="postgresql://elaina_app:replace-me@127.0.0.1:5432/elaina"
```

PostgreSQL installation remains user-managed. After installing it locally,
run `Tool/postgres/initialize.ps1` once to create the project role/database and
write the ignored local connection URL. Use `Tool/postgres/health.ps1` for a
non-mutating readiness check.

PostgreSQL 由用户在本机管理。安装完成后运行一次
`Tool/postgres/initialize.ps1` 创建项目角色与数据库；
`Tool/postgres/health.ps1` 用于只读健康检查。

On first launch the app auto-generates `Config/setting.yaml` with `${ENV_VAR}` references — no manual config file editing needed.

首次启动时自动生成 `Config/setting.yaml`（使用 `${ENV_VAR}` 引用 `.env`），无需手动编辑配置文件。

See [configuration ownership](Config/README.md) for active settings, prompt templates
and engine configuration. 各类配置的维护位置见[配置目录说明](Config/README.md)。

### 3. Install Frontend / 安装前端依赖

```bash
cd elaina-rs/Web
npm install
cd ..
```

### Deployment boundaries / 部署边界

The desktop executable currently depends on a resource root containing
`Characters/Elaina` (including Persona and World/Canon), `Config`, writable `Data`,
and a configured local PostgreSQL database. Optional voice engines, model weights
and their Python environments are provisioned separately. Set `ELAINA_ROOT` when
launching outside the repository. The current installer resource list does not
bundle this complete runtime, models or PostgreSQL.

目前可执行文件仍依赖项目资源目录和 PostgreSQL；它不是复制单个文件即可使用的独立安装包。
Windows 是已验证的桌面平台，Linux/macOS 原生打包、图形和语音验收仍待完成。
Unix 可先运行 `bash elaina-rs/start_elaina.sh --check` 检查路径和数据库配置是否存在；
这个检查不会启动客户端或语音服务，也不代替数据库连接检查。

Database schema upgrades run transactionally at bootstrap. Before upgrading,
stop the app and back up PostgreSQL with `pg_dump --format=custom` using the
configured database connection, plus `.env`, `Config`, `Characters` and `Data`.
Validate restores in a separate empty database before replacing a working
installation; copying `Data` alone does not back up relational memory. Retain the
previous executable and database backup for rollback. Failed memory derivation
jobs remain in health diagnostics; correct the provider configuration and restart
to retry them. Pending raw conversation remains readable.

The retired `python build.py` workshop entry now reports the Rust build commands.
Python dependencies belong to `requirements-psd.txt` and each selected provider's
own environment; the root `pyproject.toml` is tooling configuration.

### 4. Launch / 启动

```bash
# Development / 开发模式
cargo tauri dev

# Routine debug build / 日常调试构建
npm --prefix Web run build
cargo build -p elaina-tauri
# Windows: target/debug/elaina-tauri.exe -> ../Startup/elaina-tauri-debug.exe

# Explicit release preparation only / 仅用于明确的发布准备
# cargo build -p elaina-tauri --release
```

The first run opens the **Setup Wizard** (6 steps: models, voice, character, scheduler, complete). After that, Elaina appears on your desktop.

首次运行会打开**设置向导**（6 步：模型、语音、角色、调度、完成）。之后伊蕾娜就会出现在你的桌面上。

---

## Character Assets / 角色资源

Large assets are excluded from Git. Provide them separately:

大型资源不纳入 Git，需单独提供：

| Asset / 资源 | Location / 位置 | Description / 说明 |
|---|---|---|
| Character art and clothing | `Characters/Elaina/Clothing/` | Selected skin PSD, textures and manifest resources |
| Voice reference | `Characters/Elaina/Voice/ref/` | TTS 声音克隆参考音频 `.wav` |
| TTS engines | `Voice/Engines/` | Style-Bert-VITS2, GPT-SoVITS, CosyVoice |

---

## Development / 开发

```bash
# Rust backend / 后端
cargo check --workspace
cargo test -p elaina-core --lib  # use a disposable PostgreSQL database for fixtures
cargo test --workspace

# Frontend / 前端
cd Web
npm run check:protocol            # 验证协议边界
npm run check:window-shell        # 验证窗口 Shell 协议
npm run check:release-gate        # 验证发布门禁
npm run build                     # 生产构建

# Full gate / 全部门禁
cargo test --workspace && npm run check:release-gate && npm run build
```

**Current version / 当前版本:** `object-architecture-v5.8.0`

Key docs / 核心文档：

| Document / 文档 | Content / 内容 |
|---|---|
| `elaina-rs/Docs/README.md` | 活跃文档索引 |
| `elaina-rs/Docs/ENGINEERING_GUIDE.md` | 日常工程指导与专题文档阅读矩阵 |
| `elaina-rs/Docs/OBJECT_ARCHITECTURE_STATUS.md` | 版本历史与完成状态 |
| `elaina-rs/Docs/reference/CORE_INTERNAL_BOUNDARY_STANDARD.md` | 核心模块边界规范 |
| `elaina-rs/Docs/reference/BACKEND_PROTOCOL.md` | 后端协议格式 |
| `elaina-rs/Docs/programs/V5_ROADMAP.md` | Life OS v5 生命模拟路线图 |
| `elaina-rs/Docs/reference/LIFE_OS_TECHNICAL.md` | 生命引擎技术实现说明 |
| `elaina-rs/Docs/programs/CODING_AGENT_ORCHESTRATION_PLAN.md` | 编程代理编排技术方案 |
| `elaina-rs/Docs/reference/LINUX_COMPATIBILITY_PLAN.md` | Linux 兼容路线与 WebKitGTK QA 参考 |
| `elaina-rs/Docs/PRERELEASE_CHECKLIST.md` | 发布前检查清单 |

---

## Configuration / 配置

All runtime settings live in `Config/setting.yaml` (auto-generated on first run). API keys use `${ENV_VAR}` syntax resolved from the `.env` file.

所有运行时配置存在 `Config/setting.yaml`（首次运行自动生成）。API key 使用 `${ENV_VAR}` 语法从 `.env` 文件解析。

| Env Variable / 环境变量 | Purpose / 用途 |
|---|---|
| `MAINMODELAPI_BASE_URL` | 主推理模型端点 |
| `MAINMODELAPI_API_KEY` | 主推理模型 API key |
| `MULTIMODELAPI_BASE_URL` | 视觉/多模态/ASR 模型端点 |
| `MULTIMODELAPI_API_KEY` | 视觉/多模态/ASR 模型 API key |
| `ELAINA_DATABASE_URL` | 本机 PostgreSQL 应用角色连接（必填） |

### Optional / 可选配置

| Env Variable | Purpose |
|---|---|
| `ELAINA_ROOT` | 手动指定项目根目录（覆盖自动检测） |
| `ELAINA_MOBILE_HTTP_PORT` | 启用移动端 HTTP 中继服务端口 |
| `ELAINA_MOBILE_AUTH_TOKEN` | 移动端 Bearer token 认证 |
| `ELAINA_CODING_AGENT_MCP_COMMAND` | MCP 桥接命令 |
| `ELAINA_CODING_AGENT_MCP_RETRIES` | MCP 桥接重试次数（默认 2） |

---

## Disclaimer / 免责声明

This project is a **character companion framework**. It does not distribute copyrighted character assets, voice samples, character model weights, or any third-party intellectual property.

本项目是一个**角色伴侣框架**，不分发任何受版权保护的角色资源、语音样本、角色模型权重或第三方知识产权。

- The repository contains no character-specific assets. Character names, personalities, and visual designs referenced in documentation are for demonstration purposes only and remain the property of their respective rights holders. / 仓库中不含任何角色专属资源。文档中引用的角色名称、性格和视觉设计仅作演示用途，版权归各自权利人所有。
- Voice synthesis reference audio and interaction voice files are **not** included. Users must provide their own legally acquired voice samples. / 语音合成参考音频和交互语音文件**不包含**在内。用户需自行提供合法获取的声音样本。
- Users who add Live2D support are responsible for complying with the [Live2D Cubism SDK License](https://www.live2d.com/en/download/cubism-sdk/). / 用户若添加 Live2D 支持，需自行遵守 [Live2D Cubism SDK 许可协议](https://www.live2d.com/en/download/cubism-sdk/)。
- Web search is disabled by default. Enabling it requires explicit configuration of a third-party search API key. / 网页搜索默认关闭，启用需显式配置第三方搜索 API key。

Users are solely responsible for ensuring that any character content, voice data, and API usage comply with applicable laws and third-party terms.

用户对确保角色内容、语音数据和 API 使用符合适用法律及第三方条款负全部责任。

## License / 许可

[GPL-3.0](LICENSE)
