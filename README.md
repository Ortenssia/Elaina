# Elaina — Desktop Companion OS

A personal desktop companion that brings the character Elaina (イレイナ) from *Wandering Witch: The Journey of Elaina* to your desktop. Built with Rust, Tauri, and Live2D.

---

## What It Does

- **Live2D character presence** on your desktop with transparent window rendering
- **Real-time dialogue** via LLM APIs (DeepSeek, OpenAI-compatible, DashScope)
- **Bilingual output**: Japanese voice + simplified Chinese subtitles
- **Voice interaction**: push-to-talk or continuous microphone with ASR → TTS pipeline
- **Vision awareness**: periodic desktop screenshots for contextual commentary
- **Memory system**: long-term relationship tracking, world-book lore, episodic milestones
- **Scheduler**: proactive idle chatter, startup self-checks, daily memory consolidation
- **OS Console**: monitor readiness, TTS services, task queues, security audit

---

## Architecture

```
elaina-rs/
├── crates/core/       Rust backend — dialogue, memory, speech, vision, agents
├── crates/tauri/      Tauri shell — window management, protocol bridge
└── Web/               React frontend — mascot canvas, bubbles, settings, OS Console

Tool/                  Developer tools — character production, voice pipelines, PSD
elaina-py/             Legacy Python backend (deprecated, no longer maintained)
```

The Rust app communicates entirely through a **versioned object protocol** (`AppCommand` / `CommandResult` / `ObjectEvent`). Every service, engine, and capability is a registered `AppObject`.

---

## Quickstart

### Prerequisites

- [Rust](https://rustup.rs) (stable)
- [Node.js](https://nodejs.org) 20+
- API keys for at least one LLM provider (DeepSeek, DashScope, or any OpenAI-compatible endpoint)

### 1. Clone & Install

```bash
git clone https://github.com/Ortenssia/elaina.git
cd elaina
```

### 2. Configure API Keys

```bash
cp .env.example .env
```

Edit `.env` with your API keys:

```env
MAINMODELAPI_BASE_URL="https://api.deepseek.com"
MAINMODELAPI_API_KEY="sk-your-key-here"

MULTIMODELAPI_BASE_URL="https://dashscope.aliyuncs.com/compatible-mode/v1"
MULTIMODELAPI_API_KEY="sk-your-key-here"

SPEECHAPI_BASE_URL="https://dashscope.aliyuncs.com/compatible-mode/v1"
SPEECHAPI_API_KEY="sk-your-key-here"
```

On first launch the app auto-generates `Config/setting.yaml` with `${ENV_VAR}` references — no manual config file editing needed.

### 3. Install Frontend Dependencies

```bash
cd Web
npm install
cd ..
```

### 4. Launch

```bash
cargo run
```

The first run opens the **Setup Wizard** (6 steps: models, voice, character, scheduler, complete). After that, Elaina appears on your desktop.

---

## Character Assets

Large assets are excluded from Git. You need to provide them separately:

| Asset | Location | Description |
|-------|----------|-------------|
| Live2D model | `Characters/Elaina/` | `.model3.json`, `.physics3.json`, textures, motions |
| Voice reference | `Characters/Elaina/Voice/ref/` | `.wav` files for TTS voice cloning |
| TTS engines | `Voice/Engines/` | Style-Bert-VITS2, GPT-SoVITS, or CosyVoice |

A sample character scaffold is at `Characters/_template/`.

### Local TTS Setup (optional)

If you want local voice synthesis instead of cloud API, launch the TTS servers before starting Elaina:

```bash
# Each engine needs its own Python venv. See Voice/Engines/ for setup.
# The OS Console can start/stop/restart them from the UI.
```

---

## Creating Characters

Use the **魔女の工坊** (Witch's Workshop) — a standalone Python GUI for character production:

```
python Tool/character/character_production_gui.py
```

It guides you through 5 pipeline stages:
1. **Concept & prompts** — AI-assisted character design via LLM
2. **Portrait review** — image import and AI visual judging
3. **Voice source** — Demucs separation → speaker clustering → reference audio
4. **Database seeding** — core/outfit world-book entries
5. **PSD slicing** — see-through segmentation for Live2D rendering

The workshop is a developer tool. End users install pre-built characters.

---

## Development

```bash
# Rust backend
cargo check --workspace
cargo test -p elaina-core

# Frontend
cd Web
npm run check:protocol   # verify protocol boundary
npm run build            # production build

# Full gate
cargo test --workspace && npm run check:protocol && npm run build
```

Current version: **object-architecture-v2.3.0** — 69 tests, 0 failures.

Key docs:
- `Docs/OBJECT_ARCHITECTURE_ROADMAP.md` — long-term vision and phases
- `Docs/OBJECT_ARCHITECTURE_STATUS.md` — version history and completion status
- `Docs/SILLYTAVERN_STYLE_PIPELINE_ROADMAP.md` — interaction pipeline design
- `Docs/BACKEND_PROTOCOL.md` — protocol wire format

---

## Configuration

All runtime settings live in `Config/setting.yaml` (auto-generated on first run). API keys use `${ENV_VAR}` syntax resolved from the `.env` file.

| Env Variable | Purpose |
|-------------|---------|
| `MAINMODELAPI_BASE_URL` | Primary reasoning model endpoint |
| `MAINMODELAPI_API_KEY` | Primary reasoning model API key |
| `MULTIMODELAPI_BASE_URL` | Vision/multimodal model endpoint |
| `MULTIMODELAPI_API_KEY` | Vision/multimodal model API key |
| `SPEECHAPI_BASE_URL` | ASR/TTS cloud API endpoint |
| `SPEECHAPI_API_KEY` | ASR/TTS cloud API key |

---

## Disclaimer

This project is a **character companion framework**. It does not distribute
copyrighted character assets, voice samples, character model weights, or any
third-party intellectual property.

- The repository contains no character-specific assets. Character names,
  personalities, and visual designs referenced in documentation are for
  demonstration purposes only and remain the property of their respective
  rights holders.
- Voice synthesis reference audio and interaction voice files are **not**
  included. Users must provide their own legally acquired voice samples.
- The Live2D Cubism rendering path (`pixi-live2d-display`) has been removed
  from the default distribution. Users who add Live2D support are responsible
  for complying with the [Live2D Cubism SDK License](https://www.live2d.com/en/download/cubism-sdk/).
- Web search is disabled by default. Enabling it requires explicit
  configuration of a third-party search API key (e.g. Brave Search).

Users are solely responsible for ensuring that any character content, voice
data, and API usage comply with applicable laws and third-party terms.

## License

[GPL-3.0](LICENSE)
