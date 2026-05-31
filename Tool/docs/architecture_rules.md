# Elaina 项目架构与命名规范

这份规则用于约束后续新增代码和渐进式整理旧代码。目标不是一次性重写，而是先把边界钉住，让新代码不再继续变脏。

## 1. 顶层分区

项目内容按来源和职责分为四类：

- `Src/`：主运行时代码。只放 Elaina 本体能力，包括对话、记忆、路由、语音、视觉、UI/API/CLI 适配。
- `Config/`：运行时配置。配置是主运行时的输入，不写业务逻辑。
- `Tool/build/`：构建配置、打包图标、PyInstaller spec、缓存和临时构建工作目录。
- `Tool/debug/unit/`：自动化测试，按 `agent/dialogue/loader/memory/persona/service` 等领域分组。
- `Tool/debug/manual/`：手动验证脚本，不由 pytest 自动断言业务正确性。
- `Tool/debug/artifacts/`：手动验证和排查产生的输出文本、截图、日志等。
- `Tool/docs/`：架构、命名、根目录布局等工程规则。
- `Tool/`：离线工具链，如角色工坊、语音清洗、训练前处理、构建辅助。

以下内容按外部资产或产物处理，不参与主运行时索引、lint 和单元测试：

- `Voice/Engines/`
- `Vision/See-Through/`
- `Models/`
- `Startup/`
- `Startup/WebUI/`
- 大体积音频、图片、模型权重、构建产物

## 2. 分层边界

主运行时按现有对象域组织，避免再新增小写旧分层目录：

```text
Main/UI -> Engine -> Service
Loader -> Service
Renderer -> UI/Main
Service -> local providers/storage/models
```

各对象域职责：

- `Main/`：桌面入口、CLI 入口、应用生命周期。
- `UI/`：Qt 控件、窗口控制器、对话框、toast。
- `Engine/`：桌宠能力编排，如对话、语音、听觉、视觉。
- `Service/`：业务服务、记忆系统、TTS/ASR/LLM 客户端、provider/storage 实现和服务内部数据模型。
- `Loader/`：运行时组装、配置加载、环境变量、路径解析、模型路径解析。
- `Renderer/`：Live2D/渲染相关实现。

硬规则：

- `Src/` 下不再新增 `app/`、`services/`、`domain/`、`infra/` 这类旧分层目录。
- `Service/` 内的 provider/storage 只服务主运行时，不反向 import `Main/` 或 `UI/`。
- `Engine/` 负责流程编排，不直接持久化 SQLite，也不直接拼散落绝对路径。
- `UI/` 不直接构建底层 provider/storage，跨层动作通过 Engine 或 Service 暴露的方法完成。
- `Loader/bootstrap.py` 只做依赖组装，不写业务流程。
- `Tool/` 不被 `Src/` import。

## 3. 命名规范

`Src/` 一级对象域使用 `PascalCase` 目录名，Python 文件统一使用 `snake_case`：

```text
Engine/
Loader/
Main/
Renderer/
Service/
UI/
```

二级目录和 Python 文件优先使用 `snake_case`：

```text
dialogue_service.py
bilingual_parser.py
prompt_builder.py
sqlite_memory_repository.py
runtime_paths.py
```

类名使用 `PascalCase`：

```text
DialogueService
BilingualStreamParser
SQLiteMemoryRepository
```

函数、变量使用 `snake_case`，常量使用 `UPPER_SNAKE_CASE`。

禁止新增以下命名：

- `*_new.py`
- `*_final.py`
- `*_backup.py`
- `*_test2.py`
- `_repair_*.py` 进入主线目录

临时修复脚本只能放在 `Tool/maintenance/`，并在完成后删除或归档。

## 4. 文件拆分标准

文件名回答“我负责什么”，目录回答“我属于哪层”。

建议拆分阈值：

- 超过 500 行：需要说明为什么继续保留在一个文件。
- 超过 1000 行：默认必须拆分。
- 一个文件同时负责 I/O、prompt、业务编排、解析、UI 时，优先拆。

优先拆分方向：

- `dialogue_service.py` -> `bilingual_parser.py`、`prompt_builder.py`、`tool_loop.py`、`dialogue_service.py`
- `memory_service.py` -> `memory_query_service.py`、`memory_consolidator.py`、`memory_maintenance.py`
- `sqlite_memory.py` -> `sqlite_memory_repository.py`
- 巨型 UI 文件 -> `windows/`、`widgets/`、`dialogs/`、`workers/`

## 5. 安全与副作用规则

- 模型工具默认不能写文件、不能执行 shell、不能读任意路径。
- 如需本地工具能力，必须经过白名单、路径限制、用户确认和日志记录。
- 禁止在主运行时使用 `subprocess.run(..., shell=True)`。
- 所有外部调用必须有 timeout。
- 后台线程必须捕获异常并记录日志，不能静默失败。
- 禁止裸 `except Exception: pass`。确实要降级时，也要说明原因并记录上下文。

## 6. 测试命名

自动化测试使用：

```text
Tool/debug/unit/memory/test_memory_repository.py
Tool/debug/unit/dialogue/test_bilingual_parser.py
Tool/debug/integration/test_runtime_bootstrap.py
```

手动测试使用：

```text
Tool/debug/manual/manual_test_mic.py
Tool/debug/manual/manual_test_live2d_render.py
```

新增自动化测试优先放入 `Tool/debug/unit/<area>/`，不要混入业务目录或手动验证目录。
