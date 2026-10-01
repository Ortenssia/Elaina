# Configuration / 配置目录

The maintained application is the Rust/Tauri runtime. Configuration ownership is:

| File or directory | Purpose | Maintenance |
|---|---|---|
| `Config/setting.yaml` | Local model routes, providers, memory, companion, Lumos, Stardust and agent execution settings. | Generated on first launch and saved by Settings; ignored by Git. Preserve local values and credentials. |
| [Default settings template](../elaina-rs/crates/core/src/infra/loader/defaults/setting.yaml) | Defaults for a new installation. | Versioned template embedded by the Rust loader. Updating it does not overwrite an existing local settings file. |
| [prompts/dialogue.yaml](./prompts/dialogue.yaml) | Dialogue prompt templates. | Versioned and loaded by the active dialogue prompt loader. |
| [.env.example](../.env.example) → `.env` | Provider secrets and PostgreSQL connection URL. | Keep the actual `.env` local; do not put credentials into tracked defaults. |
| `Characters/<name>/` | Persona, clothing, voice and world knowledge. | Character-owned configuration, separate from application settings. |
| `Voice/Engines/` | Installed local TTS engines and their environments/model files. | Engine-owned assets and dependencies; not Python application dependencies. |

`setting.yaml` stores model routes, providers, memory and agent execution options
under `runtime`. Companion, Stardust (`stardust`), traveler and Lumos use their own top-level
sections. Prefer the Settings UI for everyday changes; the
[settings document codec](../elaina-rs/crates/core/src/infra/loader/config/document.rs)
owns file parsing and serialization.

Stardust has its own `modelPrimary`, optional `modelBackup`, `persona` and
conversation-content policy in `stardust`; changing Lumos model/profile settings
does not change those bindings. Existing conversation saves/settings require the
explicit offline [Stardust migration tool](../elaina-rs/scripts/migrate-stardust-conversations.py).
With the application stopped, run `python elaina-rs/scripts/migrate-stardust-conversations.py --check`
from the repository root, then `--apply` after the rehearsal succeeds. The tool
requires PyYAML, preserves provider credentials and reviewed content, writes the
new conversation store under `Data/Runtime/Stardust`, and keeps originals in
`Backups/stardust-migration` outside live runtime paths. The application loads
only the new format.

旧的 `app.yaml`、`modes.yaml`、`routing.yaml` 已删除：它们没有被当前程序读取。
其中的模式、重试次数、GPU/RAM 阈值与降级顺序此前也不会生效。
如需恢复历史内容，可从 Git 历史查找；不要通过重新创建这些文件来配置当前应用。

当前配置以本机 `setting.yaml` 和设置界面为准。不要把本机 `setting.yaml` 或密钥提交到仓库。

For installation, use the [project quick start](../README.md).
Local TTS process/interpreter selection is defined in the
[service profiles](../elaina-rs/crates/core/src/infra/providers/local_tts/service.rs).
The optional ONNX workflow has its own
[setup and validation guide](../elaina-rs/scripts/tts_onnx/README.md).
The root `pyproject.toml` remains for maintained Python tooling; it does not
install or start the removed Python companion application.

The default memory route uses local `intfloat/multilingual-e5-small` embeddings
for semantic world-book retrieval. Install Python packages `torch`,
`transformers`, and `huggingface_hub`, then run
`python Tool/embedding/install_e5.py` from the repository root. Model files are
stored in ignored `Data/Models/Embeddings/multilingual-e5-small`. Set
`ELAINA_EMBEDDING_PYTHON` to a Python executable when the default `python`
command does not have these packages. Model loading happens in the background;
keyword world-book lookup remains available if the model is absent.

Optional quick replies are read from `Config/fast_replies.yaml`. Only when that
file is absent does the application read legacy `Data/fast_replies.yaml`; an
invalid canonical file disables quick replies. The loader never migrates or
rewrites either file. Only complete greetings/gratitude in a fresh compatible
conversation may use canned replies; compound requests continue through the
normal dialogue path. Legacy `audio_path` entries are not loaded as media.

`capability.coding_agent_prepare_session` is a planning-only Agent capability.
It saves a pending plan for visible approval and cannot start a coding process.
New default profiles include it. Existing profiles keep their saved permissions;
use the Agent profile settings to admit it when desired. Direct start/approval
capabilities remain unavailable to the conversational model.
