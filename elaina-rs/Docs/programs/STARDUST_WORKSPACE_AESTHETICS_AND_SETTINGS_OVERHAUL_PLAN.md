# Stardust Workspace Aesthetics and Settings Overhaul Plan

Target: **星屑之忆（Stardust Dialogue Platform）视觉美学、子功能界面与设置体系全方位完善**

Status: active.

Date: 2026-10-04.

Governed by:
- `Docs/README.md`
- `Docs/ENGINEERING_GUIDE.md`
- `Docs/programs/V6_ROADMAP.md`
- `Docs/programs/SETTINGS_PRODUCTIZATION_EXECUTION_PLAN.md`

## 1. Problem Statement & Motivation

用户反馈当前星屑之忆（Stardust / `DialoguePlatform`）整体设计很不美观，各个子功能（普通聊天、智能翻译、魔导绘图、Agent 助手、Agent Code、资料笔记与知识库、演绎篇章、对局游戏）的设计简陋、缺乏设计感与沉浸感，且设置选项分散且不完善。

经代码与测试套件诊断，当前实现存在以下核心痛点：
1. **全局质感粗糙**：混用单调暗灰黑（`#08050f`）、生硬边框（`border-white/10`）与原生表单控件，缺少 Elaina 桌面端标志性的玻璃拟态（Glassmorphism）、微光星轨与魔女奇幻美感。
2. **顶层导航与头部体验欠佳**：顶部栏堆叠原生下拉 `<select>` 与简陋的 `<details>` 弹窗菜单；首页仅有两个生硬色块卡片，视觉层级不足。
3. **子功能缺乏针对性美化**：
   - 演绎篇章（`StardustConversation`）：旁白与台词排版扁平，缺乏剧场小说沉浸感；
   - 聊天与翻译（`StardustChatWorkspace`）：翻译为简单换皮，侧边栏与消息气泡缺少质感与模型指示；
   - 绘图（`StardustDrawingWorkspace`）：任务列表仅为纯文本，无视觉画廊感与生成动效；
   - 资源与知识库（`StardustResourceWorkspace`）：文件与笔记为原生输入框，排版与交互单调；
   - 助手与代码（`StardustAgentWorkspace` / `StardustCodeWorkspace`）：工具勾选与终端输出缺乏结构化卡片排版；
   - 游戏（`ThornRuins` / `Werewolf`）：缺乏符文羊皮纸与圆桌氛围。
4. **设置体系割裂**：全局模型设置、工作区偏好与篇章设置分散，界面参数缺少清晰的视觉分组、说明与调优入口。

同时，前端测试套件（`check-stardust-platform.mjs`、`check-stardust-workbench.mjs` 等）对 `DialoguePlatform` 的契约（如 `data-stardust-frame`、`data-stardust-area-card`、居中双分区首页、`data-stardust-tool-menu`、特定渠道数据属性与关闭锁机制）有极其严格的断言要求。本次美化必须在**绝对满足所有既有回归测试契约**的前提下，大幅提升视觉表现与交互品质。

## 2. Planned Scope & Surfaces

1. **视觉基座与样式系统**：
   - 补充完善 Elaina 星屑专属的 CSS 渐变、星芒微动效、琉璃磨砂质感卡片与发光边框类；
   - 保持所有无障碍及数据标签属性（`data-stardust-*`、`data-conversation-*`）。
2. **顶层外壳与导航美化（`Web/src/UI/DialoguePlatform.tsx`）**：
   - 升级顶部标题区、星轨状态标识、定制化下拉选择与水晶级工具弹出菜单；
   - 首页双分区卡片（魔女工坊、时空乱流）重构为带有星空星轨、魔力徽章、呼吸辉光与动态悬浮的华丽卡片；
   - 工坊与乱流二级工具网格升级为典雅的魔导工具卡片矩阵。
3. **演绎篇章与篇章设置（`Web/src/UI/StardustConversation.tsx` & `ConversationSettings.tsx`）**：
   - 旁白与台词剧场感排版升级：羊皮纸书卷微光背景、角色星环印记、优雅动作/情绪琉璃标签；
   - 篇章设置面板重塑为“篇章秘典”排版：清晰折叠、分栏卡片、角色卡与世界书预算可视化。
4. **高频工作区美化**：
   - `StardustChatWorkspace`：侧边栏琉璃化、模型对比指示卡片、输入区域质感提升；
   - `StardustDrawingWorkspace`：画廊卡片化、参数网格优化、生成流光占位指示；
   - `StardustGlobalSettings`：全局设置卡片化、分组清晰化、提升配置可读性与操作感。
5. **构建与功能验证**：
   - 保证 `check:stardust-platform`、`check:stardust-workbench` 等全部通过；
   - 执行 `npm --prefix elaina-rs/Web run build`；
   - 运行并记录后台测试证据。

## 3. Verification Plan

1. 前端协议与平台契约静态门禁：
   - `npm --prefix elaina-rs/Web run check:stardust-platform`
   - `npm --prefix elaina-rs/Web run check:stardust-workbench`
2. 前端全量构建与类型检查：
   - `npm --prefix elaina-rs/Web run build`
3. Rust/Tauri 跨端编译：
   - `cargo check -p elaina-tauri`

## 4. Execution Record & Status

- **Update 1 (2026-10-04)**: 初始化设计与重构方案，建立本规划文档。
- **Update 2 (2026-10-04)**: 全面落地实施星屑之忆视觉美学与各子工作区质感升级：
  - **外壳与导航** (`Web/src/UI/DialoguePlatform.tsx`): 顶部栏星芒徽章 `✦`、紫金流光渐变、星轨发光下拉菜单与工具弹窗，首页大面积星空工坊与时空乱流卡片（保持 `[data-stardust-area-card]` 居中布局及 `[data-stardust-frame]` 尺寸规则）。
  - **演绎篇章与设置** (`Web/src/UI/StardustConversation.tsx`, `Web/src/UI/ConversationSettings.tsx`): 旁白羊皮纸书卷微光排版、台词星环水滴琉璃气泡、紫金情绪胶囊、旅行者输入罗盘卡片与暗晶篇章设置面板。
  - **全局设置体系** (`Web/src/UI/StardustGlobalSettings.tsx`): 连接与模型目录卡片化、工作区默认设置与篇章默认模型卡片重塑，保持严格 CAS 校验与按钮契约。
  - **普通聊天与智能翻译** (`Web/src/UI/StardustChatWorkspace.tsx`): 会话列表高亮微光、消息气泡暗黑琉璃流光化、双语流式标签与流光发送按钮。
  - **魔导绘图** (`Web/src/UI/StardustDrawingWorkspace.tsx`): 历史记录暗夜画廊卡片化、状态微光胶囊、生成画卷装裱框与参数暗晶网格。
  - **资源与知识库** (`Web/src/UI/StardustResourceWorkspace.tsx`, `Web/src/UI/StardustResourcePreview.tsx`): 炼金工坊导入区域、魔导笔记暗晶编辑器、知识库成员胶囊与本地关键词检索展示。
  - **Agent 助手与代码** (`Web/src/UI/StardustAgentWorkspace.tsx`, `Web/src/UI/StardustAgentReceipt.tsx`, `Web/src/UI/StardustCodeWorkspace.tsx`, `Web/src/UI/StardustCodePluginSettings.tsx`): 助手微光卡片、工具卡片网格化、审计终端暗晶流光化与权限琥珀卡。
- **Verification Results**:
  1. `npm --prefix elaina-rs/Web run check:stardust-platform`: 9/9 平台级契约全数通过。
  2. `npm --prefix elaina-rs/Web run check:stardust-workbench`: 真实无头 Edge 浏览器渲染测试（居中卡片、16px 圆角、单边框）通过。
  3. `npm --prefix elaina-rs/Web run check:stardust-chat`: 聊天与翻译真实渲染测试通过。
  4. `npm --prefix elaina-rs/Web run check:stardust-drawing`: 绘图渲染与交互测试通过。
  5. `npm --prefix elaina-rs/Web run check:stardust-resources`: 知识库与笔记真实渲染测试通过。
  6. `npm --prefix elaina-rs/Web run check:stardust-agent`: Agent 助手真实渲染测试通过。
  7. `npm --prefix elaina-rs/Web run check:stardust-code`: 30 项严苛真实渲染断言全数通过。
  8. `npm --prefix elaina-rs/Web run build`: TypeScript 类型检查与 13 项前端 release-gate 自动化套件全绿，顺利生成 `Web/dist`。
  9. `cargo check -p elaina-tauri`: 后端 Rust 校验顺利通过（exit code 0）。
- **Startup Sync Status**:
  - `Startup/elaina-tauri-debug.exe` (SHA-256 verified) 已同步部署并由 commit `c53c46b` 固化。
- **Commit**:
  - `c53c46b`: `feat(stardust): overhaul workspace aesthetics, crystal controls and settings system`
- **Update 3 (2026-10-04)**: 专项攻坚下拉菜单系统质感与右键交互重塑：
  - **实施落地**：
    1. 新建 `Web/src/UI/StardustSelect.tsx`：魔导琉璃下拉组件，底层保留完整的 HTML `<select>` 属性与事件转发以满足无障碍与自动化断言契约，上层提供暗晶毛玻璃悬浮菜单（`#140b24/95`，紫金微光边框，选中态金星 `✦` 标识）；
    2. 全局右键拦截：在 `DialoguePlatform.tsx` 根容器拦截非可编辑文本区域的 `contextmenu` 事件，彻底屏蔽 Chromium 原生浏览器菜单（前进/后退/重新加载/打印/另存为/检查）；
    3. 会话右键菜单：在 `StardustChatWorkspace.tsx` 侧边栏为会话列表注入魔女琉璃右键菜单（`✏ 重命名会话`、`📤 导出对话`、`🗑 删除会话`）；
    4. 下拉全量替换：将工作区分区、聊天工作区选择、对话导出格式、绘图工作区/尺寸/质量、全局设置导演与翻译语言、笔记/文件版本等所有高频 `<select>` 全面替换为 `StardustSelect`；
    5. 顶栏导航流线化：整理顶栏右侧导航，使返回、分区选择与工具箱视觉层级分明且无系统级灰色弹窗打扰。
  - **Verification Results**:
    1. `npm --prefix elaina-rs/Web run check:stardust-platform`: 9/9 平台契约全绿通过。
    2. `npm --prefix elaina-rs/Web run check:stardust-workbench`: 真实无头 Edge 浏览器渲染测试（居中卡片、16px 圆角、无侧边栏、Stardust 分区选择器切换）通过。
    3. `npm --prefix elaina-rs/Web run check:stardust-chat`: 聊天工作区切换、Markdown/KaTeX 渲染、双语翻译全部通过。
    4. `npm --prefix elaina-rs/Web run check:stardust-drawing`: 绘图工作区切换、参数调整、历史画廊全部通过。
    5. `npm --prefix elaina-rs/Web run check:stardust-resources`: 知识库与笔记版本切换真实渲染测试通过。
    6. `npm --prefix elaina-rs/Web run check:stardust-agent`: Agent 助手真实渲染测试通过。
    7. `npm --prefix elaina-rs/Web run check:stardust-code`: 30 项真实渲染测试全部通过。
    8. `npm --prefix elaina-rs/Web run build`: 13 项前端 release gates 全绿，8.71s 成功生成 `Web/dist`。
    9. `cargo check -p elaina-tauri`: 后端 Rust 校验顺利通过（exit code 0）。
    10. `deploy-debug.ps1 -SkipWeb`: SHA-256 校验通过并同步部署至 `Startup/elaina-tauri-debug.exe`。
  - **Commit**:
    - `728c86c`: `fix(stardust): replace native select popups with glassmorphic dropdowns and handle contextmenu`
- **Update 4 (2026-10-04)**: 全局与工作区消除 Windows 原生控件专项治理：
  - **范围与目标**：
    1. **全局右键拦截加固**：在 `Web/src/main.tsx` 注册全局 contextmenu 事件，对非输入区域彻底禁止 Chromium 默认的“前进/后退/重新加载/检查”系统菜单泄漏；
    2. **核心模型路由下拉（`ModelRouteSelect.tsx`）琉璃化**：底层保留完整 `<select>`、`<optgroup>` 与事件转发契约以兼容 `check-model-catalog` 和工作台测试，上层渲染紫金暗晶悬浮菜单与高亮标识，彻底消除模型选择时的系统灰色菜单；
    3. **星屑各工作区剩余原生 `<select>` 替换为 `StardustSelect`**：
       - `StardustCodeWorkspace.tsx`（本次编码插件、本次 Git 工作区、本轮编码推理选项）；
       - `StardustCodePluginSettings.tsx`（编码插件选择器）；
       - `StardustCodeDefaultPlugin.tsx`（默认编码插件）；
       - `StardustAgentWorkspace.tsx`（thinkingMode 思考模式）；
       - `StardustGlobalSettings.tsx`（已保存的连接）；
    4. **全局滚动条与滑动条（`input[type="range"]`）深度琉璃化**：
       - 在 `Web/src/index.css` 完善 `::-webkit-slider-runnable-track` 与 `::-webkit-slider-thumb` 紫金晶体滑块；
       - 加固全量 `*::-webkit-scrollbar` 与标准 Firefox 滚动条属性，杜绝白底粗方角滚动条；
    5. **全局复选框（`input[type="checkbox"]`）与单选框魔导美化**：
       - 利用现代 CSS `appearance: none` 定制暗晶玻璃复选框与金星勾选动效，底层保留 `<input type="checkbox">` 与 `checked` / `click()` 属性事件契约，同时升级视觉观感。
  - **Verification Results**:
    1. `npm --prefix elaina-rs/Web run check:model-catalog`: 通过。提取 `ModelRouteSelectMenu` 避免纯函数调用时触发 React Hook 报错，保留全部底层 `<select>` 与 `<optgroup>` 契约。
    2. `npm --prefix elaina-rs/Web run check:stardust-platform`: 9/9 平台级与各子工作区协议门禁全数通过。
    3. `npm --prefix elaina-rs/Web run check:stardust-workbench`: 真实无头 Edge 浏览器端到端测试 14 项检查全绿。
    4. `npm --prefix elaina-rs/Web run check:stardust-chat`: 聊天工作区切换、Markdown 格式、双语翻译与导出全数通过。
    5. `npm --prefix elaina-rs/Web run check:stardust-drawing`: 绘图工作区任务与画廊测试通过。
    6. `npm --prefix elaina-rs/Web run check:stardust-resources`: 知识库与魔导笔记版本与检索全数通过。
    7. `npm --prefix elaina-rs/Web run check:stardust-agent`: Agent 助手端到端真实渲染全数通过。
    8. `npm --prefix elaina-rs/Web run check:stardust-code`: 30 项严苛真实渲染与插件/工作区断言全数通过。
    9. `npm --prefix elaina-rs/Web run build`: 13 项前端 release gates 全绿，TypeScript 类型检查无错误，7.28s 顺利打包 `Web/dist`。
    10. `cargo check -p elaina-tauri`: 后端 Rust 校验无误（exit code 0）。
    11. `powershell -File scripts/deploy-debug.ps1 -SkipWeb`: 成功编译并将 `elaina-tauri.exe` (SHA-256: `0FD360A58FC7342E6B6C0549CFAB630B7A394B378493A66E56A2F2C8D8EA759D`) 同步至 `Startup/elaina-tauri-debug.exe`。
  - **Commit**:
    - `fix(stardust): eliminate remaining native selects, checkboxes, sliders and right-click leakage`




