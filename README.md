# Elaina — Desktop Companion OS / 桌面伴侣操作系统

> *"没错，就是本小姐！" — 伊蕾娜 (Elaina)*

A personal desktop AI companion built with Rust, Tauri v2, and React. Elaina combines a PSD-based animated character, bilingual voice interaction, PostgreSQL memory, Lumos life simulation, Stardust activities, and a governed agent runtime.

---

一个基于 Rust、Tauri v2 和 React 的个人桌面 AI 伴侣：支持 PSD 分层角色动画、双语语音、PostgreSQL 持久记忆、Lumos 生命模拟、Stardust 活动与受管控的代理运行时。

---

## Features / 功能

### Core Companion / 核心伴侣

| Feature | Description |
|---|---|
| **Animated Companion** | PSD-based Web Canvas rendering with expressions, mouth animation, character hit testing, window resizing, and scene zoom. |
| **Bilingual Dialogue** | Japanese voice output (TTS) + simplified Chinese subtitles via LLM APIs (DeepSeek, DashScope, OpenAI-compatible). |
| **Voice Interaction** | Push-to-talk or continuous ASR → LLM → TTS pipeline. |
| **Vision Awareness** | Permission-controlled desktop capture and multimodal dialogue for contextual interaction. |
| **Memory System** | Episodic, semantic, preference, procedural, relationship, and reviewed-lore layers backed by native PostgreSQL. |
| **OS Console** | Operator cockpit: readiness gate, scheduler, task/action queues, memory inspector, TTS services, security audit. |

| 功能 | 说明 |
|---|---|
| **动画伴侣** | PSD 分层角色通过 Web Canvas 渲染，支持表情、口型、角色点击、窗口调整和整体缩放。 |
| **双语对话** | 日文语音输出 + 简体中文字幕，通过 LLM API 驱动。 |
| **语音交互** | 按键说话或持续录音 → ASR → LLM → TTS 全链路。 |
| **视觉感知** | 经授权的桌面截图与多模态对话，为交互提供上下文。 |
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

### Current Tracks / 当前进展

| Track / 路线 | Status / 状态 |
|---|---|
| **Lumos V5** | Completed life-simulation baseline / 已完成的生命模拟基线；见 [V5 release record](elaina-rs/Docs/archive/V5_ROADMAP.md)。 |
| **Stardust V6** | Active product route: Activity runtime and authoritative Werewolf are complete; TRPG/content runtime is next / 活动运行时与狼人杀已完成，下一阶段为 TRPG 与内容运行时；见 [V6 roadmap](elaina-rs/Docs/programs/V6_ROADMAP.md)。 |
| **Agent Runtime V7** | Shared agent loop, task planning, governed actions and agent memory, with follow-on work tracked separately / 共享代理循环、任务规划、受管控动作与代理记忆；见 [V7 program](elaina-rs/Docs/programs/V7_AGENT_RUNTIME_PLAN.md)。 |
| **Settings & Speech** | Provider/model configuration, autosave, local voice weights and runtime modes / 提供商与模型配置、自动保存、本地语音权重和运行模式。 |

The architecture release marker remains `object-architecture-v5.8.0`. Roadmap
numbers describe parallel product tracks; they do not imply every planned feature
has shipped. See the [current status and verification records](elaina-rs/Docs/OBJECT_ARCHITECTURE_STATUS.md).

架构发布标记仍为 `object-architecture-v5.8.0`。路线图编号不代表全部规划功能均已交付；
已验证范围及剩余工作以[当前状态](elaina-rs/Docs/OBJECT_ARCHITECTURE_STATUS.md)为准。

### Coding Agent Orchestration / 编程代理编排

Elaina coordinates installed coding tools (Codex, Claude Code) through governed capabilities:

- **Governed sessions** — prepare, start, message, cancel, collect changes/artifacts, and review outcomes
- **Worktree-first isolation** — every coding session runs in an isolated git worktree, never touching the main checkout
- **Three-tier message delivery** — control daemon (same-runtime) → local CLI follow-up → recorded-only
- **Structured approval flow** — dialogue intent detection → planned session → visible approval → dispatch → review → merge/discard
- **Restart recovery** — PID-based detection of lost processes after Elaina restart
- **MCP bridge** — detachable JSON-over-stdio adapter with retry and standard error codes
- **Mobile relay** — HTTP server (`ELAINA_MOBILE_HTTP_PORT`) with Bearer token auth; pairing and a dedicated mobile client remain planned work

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
│       ├── renderer/    伴侣渲染状态、布局与交互协议
│       └── plugin/      插件系统、清单、运行时发现
├── crates/tauri/        Tauri 外壳 — IPC 命令、窗口管理、移动端服务器
└── Web/                 React + TypeScript + Web Canvas 前端
    └── src/
        ├── Service/     命令总线、hooks（启动、聊天、音频、设置等）
        ├── UI/          组件（伴侣舞台、设置面板、OS 控制台、加载界面）
        ├── Renderer/    角色渲染与视图适配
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
git clone https://github.com/Ortenssia/Elaina.git
cd Elaina
git config core.hooksPath .githooks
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
npm ci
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
# Run from elaina-rs/ / 在 elaina-rs/ 目录执行
npm --prefix Web run build
cargo run -p elaina-tauri

# Routine debug build / 日常调试构建
cargo build -p elaina-tauri
# Windows, after verification / Windows 验证后同步启动目录
# cp target/debug/elaina-tauri.exe ../Startup/elaina-tauri-debug.exe

# Explicit release preparation only / 仅用于明确的发布准备
# cargo build -p elaina-tauri --release
```

The first run opens the **Setup Wizard** to configure models, voice, character and scheduler. Required services must pass readiness checks before normal interaction.

首次运行会打开**设置向导**，配置模型、语音、角色与调度器。必要服务通过就绪检查后进入正常交互。

Frontend changes require another `npm --prefix Web run build` before launching a
new native build. On Windows, the repository launcher is
`Startup/启动Rust版本.bat`; it uses the verified executable synchronized to the
repository `Startup/` directory.

修改前端后需重新构建 Web 资源，再启动新的原生构建。Windows 日常入口是项目内的
`Startup/启动Rust版本.bat`，使用同步到该目录的已验证可执行文件。

---

## Character Assets / 角色资源

Large assets are excluded from Git. Provide them separately:

大型资源不纳入 Git，需单独提供：

| Asset / 资源 | Location / 位置 | Description / 说明 |
|---|---|---|
| Character art and clothing | `Characters/Elaina/Clothing/` | Selected skin PSD, textures and manifest resources |
| Voice reference | `Characters/Elaina/Voice/ref/` | TTS 声音克隆参考音频 `.wav` |
| TTS engines | `Voice/Engines/` | Style-Bert-VITS2 and GPT-SoVITS; provision the selected engine and weights separately / 按所选引擎配置环境与权重 |

---

## Development / 开发

Run all commands below from `elaina-rs/`. Read the
[engineering guide](elaina-rs/Docs/ENGINEERING_GUIDE.md) and update the relevant
planning record before changing governed files.

以下命令均在 `elaina-rs/` 执行。修改前先阅读[工程规范](elaina-rs/Docs/ENGINEERING_GUIDE.md)
并更新对应计划记录；提交时由 `.githooks/pre-commit` 检查计划记录。

```bash
# Rust backend / 后端
cargo check --workspace
cargo test -p elaina-core --lib  # use a disposable PostgreSQL database for fixtures
cargo test --workspace

# Frontend / 前端
npm --prefix Web run check:protocol
npm --prefix Web run check:window-shell
npm --prefix Web run check:release-gate
npm --prefix Web run build
```

Database-backed tests require `ELAINA_DATABASE_URL` configured for a disposable
test database. Dated results and known limitations live in the
[verification records](elaina-rs/Docs/OBJECT_ARCHITECTURE_STATUS.md#verification-records).

数据库相关测试需要将 `ELAINA_DATABASE_URL` 指向可丢弃的测试数据库。
测试记录代表对应提交与环境的验证范围，不作为当前全部测试通过的声明。

Key docs / 核心文档：

| Document / 文档 | Content / 内容 |
|---|---|
| [Rust workspace](elaina-rs/README.md) | 工作区职责、架构与开发门禁 |
| [Documentation index](elaina-rs/Docs/README.md) | 活跃文档入口 |
| [Engineering guide](elaina-rs/Docs/ENGINEERING_GUIDE.md) | 日常工程规范与专题阅读矩阵 |
| [Architecture status](elaina-rs/Docs/OBJECT_ARCHITECTURE_STATUS.md) | 当前版本、验证证据与活跃计划 |
| [Core boundaries](elaina-rs/Docs/reference/CORE_INTERNAL_BOUNDARY_STANDARD.md) | 核心模块边界规范 |
| [Backend protocol](elaina-rs/Docs/reference/BACKEND_PROTOCOL.md) | 后端协议格式 |
| [Lumos V5 record](elaina-rs/Docs/archive/V5_ROADMAP.md) | 已完成的生命模拟路线与证据 |
| [Stardust V6 roadmap](elaina-rs/Docs/programs/V6_ROADMAP.md) | 活动、游戏与会话产品路线 |
| [Agent Runtime V7](elaina-rs/Docs/programs/V7_AGENT_RUNTIME_PLAN.md) | 共享代理运行时与后续工作 |
| [Coding-agent orchestration](elaina-rs/Docs/programs/CODING_AGENT_ORCHESTRATION_PLAN.md) | 编程代理编排技术方案 |
| [Linux compatibility](elaina-rs/Docs/reference/LINUX_COMPATIBILITY_PLAN.md) | Linux 兼容路线与验收记录 |
| [Prerelease checklist](elaina-rs/Docs/PRERELEASE_CHECKLIST.md) | 发布准备与剩余验收项 |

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
- Web search and optional image generation depend on the configured provider, credentials and capability policy. / 网页搜索与可选图片生成依赖所配置的提供商、凭据及能力策略。

Users are solely responsible for ensuring that any character content, voice data, and API usage comply with applicable laws and third-party terms.

用户对确保角色内容、语音数据和 API 使用符合适用法律及第三方条款负全部责任。

## License / 许可

[GPL-3.0](LICENSE)
