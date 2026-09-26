import type { CapabilityDescriptor } from "../../Service/commandBus";

export interface CapabilityPresentation {
  nameZh: string;
  nameEn: string;
  descZh: string;
  descEn: string;
}

// UI copy only: capability IDs, security metadata and execution stay authoritative.
const CAPABILITY_BILINGUAL_MAP: Record<string, CapabilityPresentation> = {
  "capability.write_world_artifact": {
    nameZh: "写入世界产物",
    nameEn: "Write World Artifact",
    descZh: "创建或更新 Elaina 的世界产物，如网页剪藏、随笔、绘图记录和草稿。",
    descEn: "Creates or updates World artifacts such as web clips, notes, drawing records and drafts."
  },
  "capability.list_world_artifacts": {
    nameZh: "列出世界产物",
    nameEn: "List World Artifacts",
    descZh: "检索并列出本地目录中所有已保存的 Elaina 行为或世界产物列表。",
    descEn: "Lists Elaina-created action artifacts under Characters/Elaina/World/Artifacts."
  },
  "capability.read_world_artifact": {
    nameZh: "读取世界产物",
    nameEn: "Read World Artifact",
    descZh: "根据相对路径读取单个已保存的 Elaina 世界产物。",
    descEn: "Reads one Elaina-created artifact from Characters/Elaina/World/Artifacts by relative path."
  },
  "capability.search_world_artifacts": {
    nameZh: "检索世界产物",
    nameEn: "Search World Artifacts",
    descZh: "按关键词快速搜索本地保存的 Elaina 行为与世界产物。",
    descEn: "Searches Elaina-created World artifacts by keyword under Characters/Elaina/World/Artifacts."
  },
  "capability.manage_todos": {
    nameZh: "待办事项管理",
    nameEn: "Manage TODOs",
    descZh: "管理并同步本地的 Markdown 待办事项清单（增删改查及勾选任务）。",
    descEn: "Manages Elaina's local Markdown TODO checklist file under Characters/Elaina/World/TODO.md."
  },
  "capability.web_search": {
    nameZh: "互联网搜索",
    nameEn: "Web Search",
    descZh: "通过配置的搜索引擎检索最新的网络资讯，扩展知识时效性。",
    descEn: "Searches the web using the configured search backend to get current information."
  },
  "capability.read_web_page": {
    nameZh: "读取网页内容",
    nameEn: "Read Web Page",
    descZh: "获取公开网页的纯文本内容，过滤多余元素（不执行 JS 脚本）。",
    descEn: "Reads a public web page through a lightweight reader without executing JavaScript."
  },
  "capability.extract_web_links": {
    nameZh: "提取网页链接",
    nameEn: "Extract Web Links",
    descZh: "从指定网页中提取超链接列表，用于网络爬行或深度检索。",
    descEn: "Extracts public links from a page without executing JavaScript."
  },
  "capability.clip_web_page_to_world": {
    nameZh: "网页剪藏",
    nameEn: "Clip Web Page to World",
    descZh: "剪藏指定网页的文本，并作为网络碎片记录保存到本地世界产物中。",
    descEn: "Saves the extracted text of a web page as a web clip under Characters/Elaina/World/Artifacts."
  },
  "capability.open_elaina_browser": {
    nameZh: "打开 Elaina 观测镜",
    nameEn: "Open Elaina Browser",
    descZh: "在数据隔离的专属 WebView 窗口中打开网页，防止与主浏览器混淆。",
    descEn: "Opens a public URL in Elaina's dedicated isolated browser window."
  },
  "capability.close_elaina_browser": {
    nameZh: "关闭 Elaina 观测镜",
    nameEn: "Close Elaina Browser",
    descZh: "关闭当前处于开启状态的 Elaina 观测镜窗口。",
    descEn: "Closes Elaina's dedicated browser window if it is open."
  },
  "capability.clear_browser_page_cache": {
    nameZh: "清理页面缓存",
    nameEn: "Clear Page Cache",
    descZh: "清理 Elaina 网络检索时留下的文本缓存，释放本地磁盘空间。",
    descEn: "Clears Elaina's lightweight web page text cache under page_cache folder."
  },
  "capability.read_file": {
    nameZh: "读取受控文件",
    nameEn: "Read Controlled File",
    descZh: "读取处于安全授权白名单范围内的项目源文件、配置文件或文档。",
    descEn: "Reads a text file under an approved project source/config/docs/test area."
  },
  "capability.set_system_volume": {
    nameZh: "系统音量调节",
    nameEn: "Set System Volume",
    descZh: "调节 Windows 操作系统主扬声器的输出音量大小（0 - 100）。",
    descEn: "Sets the Windows system speaker volume percentage (0 to 100)."
  },
  "capability.change_avatar_skin": {
    nameZh: "更换看板服装",
    nameEn: "Change Avatar Skin",
    descZh: "切换当前角色可用的看板服装或视觉皮肤。",
    descEn: "Changes the active character's available avatar clothing or visual skin."
  },
  "capability.speech_recognition": {
    nameZh: "语音识别",
    nameEn: "Speech Recognition (ASR)",
    descZh: "将人声录音转录为纯文本，实现人声麦克风输入对话。",
    descEn: "Transcribes input speech audio into text for voice dialogue input."
  },
  "capability.speech_synthesis": {
    nameZh: "语音合成",
    nameEn: "Speech Synthesis (TTS)",
    descZh: "将文字转换为 Elaina 的逼真语音音频播放，支持多种发音模型。",
    descEn: "Synthesizes speech audio from text for realistic character voice playback."
  },
  "capability.interactive_voice": {
    nameZh: "看板娘互动语音",
    nameEn: "Interactive Voice Resolution",
    descZh: "解析并匹配看板娘特定点击交互区域所触发的预制语音音频资源。",
    descEn: "Resolves pre-recorded voice assets for specific desktop mascot interactions."
  },
  "capability.interactive_voice_lookup": {
    nameZh: "看板娘互动语音",
    nameEn: "Interactive Voice Resolution",
    descZh: "解析并匹配看板娘特定点击交互区域所触发的预制语音音频资源。",
    descEn: "Resolves pre-recorded voice assets for specific desktop mascot interactions."
  },
  "capability.renderer_resource": {
    nameZh: "加载渲染资源",
    nameEn: "Renderer Resource",
    descZh: "解析并加载看板形象、桌面布局等渲染资源。",
    descEn: "Resolves renderer assets such as avatar and mascot layout resources."
  },
  "capability.desktop_capture": {
    nameZh: "桌面截图",
    nameEn: "Desktop Capture",
    descZh: "截取当前桌面，并保存为图片文件。",
    descEn: "Captures the current desktop and saves it as an image file."
  },
  "capability.camera_capture": {
    nameZh: "保存摄像头画面",
    nameEn: "Camera Capture",
    descZh: "将传入的摄像头画面保存为图片文件。",
    descEn: "Saves a supplied camera frame data URL as an image file."
  },
  "capability.read_system_time": {
    nameZh: "读取系统时间",
    nameEn: "Read System Time",
    descZh: "读取本机的日期、时间、UTC 偏移和 Unix 时间戳。",
    descEn: "Reads the host date, time, UTC offset and Unix timestamp."
  },
  "capability.agent_memory": {
    nameZh: "智能体持久记忆",
    nameEn: "Agent Memory",
    descZh: "按 Agent Profile 和命名空间保存、读取跨会话的键值记忆，用于事实、偏好和工作记录。",
    descEn: "Stores and retrieves cross-session key-value memory scoped to an agent profile and namespace."
  },
  "capability.search_files": {
    nameZh: "搜索项目文件",
    nameEn: "Search Files",
    descZh: "在授权的项目目录内按正则表达式或文件通配符搜索，跳过版本控制、依赖和构建目录。",
    descEn: "Searches approved project files using regular expressions or globs, skipping version-control, dependency and build directories."
  },
  "capability.write_file": {
    nameZh: "写入项目文件",
    nameEn: "Write File",
    descZh: "在项目目录内创建或覆盖文件，禁止写入 .git 目录；调用前需要授权。",
    descEn: "Creates or overwrites files under the project root, excluding .git; explicit authorization is required."
  },
  "capability.patch_file": {
    nameZh: "修改项目文件",
    nameEn: "Patch File",
    descZh: "在项目文件中精确查找并替换文本，禁止修改 .git 目录；调用前需要授权。",
    descEn: "Applies exact-match text replacements to project files, excluding .git; explicit authorization is required."
  },
  "capability.execute_command": {
    nameZh: "执行终端命令",
    nameEn: "Execute Command",
    descZh: "在授权后执行终端命令，并限制运行时长和输出大小。",
    descEn: "Executes an authorized shell command with a timeout and capped output."
  },
  "capability.execute_code": {
    nameZh: "执行 Python 代码",
    nameEn: "Execute Code",
    descZh: "在授权后运行 Python 代码，并限制运行时长和输出大小。",
    descEn: "Runs authorized Python code with a timeout and capped output."
  },
  "capability.generate_image": {
    nameZh: "生成图像",
    nameEn: "Generate Image",
    descZh: "按用户请求调用「魔力回路」中配置的生图模型，保存图片及生成记录；失败时不自动重试。",
    descEn: "Uses the configured image model on user request, saving the image and generation record without automatic retries."
  },
  "capability.vision_analysis": {
    nameZh: "图像理解",
    nameEn: "Vision Analysis",
    descZh: "调用已配置的视觉模型分析图片内容。",
    descEn: "Analyzes image content using the configured vision model."
  },
  "capability.world_book_search": {
    nameZh: "检索世界书",
    nameEn: "World Book Search",
    descZh: "从当前启用的世界书条目中检索与输入内容相关的设定。",
    descEn: "Searches active world-book entries for lore relevant to the input."
  },
  "capability.coding_agent_read_status": {
    nameZh: "读取编程会话状态",
    nameEn: "Read Session Status",
    descZh: "读取一个或全部编程代理会话的运行状态与基本信息。",
    descEn: "Reads status and metadata for one or all coding-agent sessions."
  },
  "capability.coding_agent_read_log_tail": {
    nameZh: "读取编程会话日志",
    nameEn: "Read Log Tail",
    descZh: "按会话 ID 读取编程代理的最近日志。",
    descEn: "Reads the latest log lines for a coding-agent session by ID."
  },
  "capability.coding_agent_start_session": {
    nameZh: "启动编程会话",
    nameEn: "Start Session",
    descZh: "通过已注册的编程代理适配器启动受管理的会话。",
    descEn: "Starts a managed coding session through a registered adapter."
  },
  "capability.coding_agent_send_message": {
    nameZh: "发送编程会话消息",
    nameEn: "Send Message",
    descZh: "向正在运行的编程代理会话发送消息或补充指令。",
    descEn: "Sends a message or instruction to a running coding-agent session."
  },
  "capability.coding_agent_cancel_session": {
    nameZh: "取消编程会话",
    nameEn: "Cancel Session",
    descZh: "取消正在运行的编程代理会话，并终止其进程树。",
    descEn: "Cancels a running coding-agent session and terminates its process tree."
  },
  "capability.coding_agent_collect_diff": {
    nameZh: "收集代码变更",
    nameEn: "Collect Diff",
    descZh: "读取编程会话工作区的 Git 差异与变更文件列表。",
    descEn: "Collects the Git diff and changed-file list from a session worktree."
  },
  "capability.coding_agent_collect_artifacts": {
    nameZh: "收集编程产物",
    nameEn: "Collect Artifacts",
    descZh: "列出编程代理会话生成的产物文件。",
    descEn: "Lists artifact files generated by a coding-agent session."
  },
  "capability.coding_agent_approve_step": {
    nameZh: "审批编程操作",
    nameEn: "Approve Step",
    descZh: "批准或拒绝编程代理会话中等待审批的操作。",
    descEn: "Approves or denies a pending step in a coding-agent session."
  },
  "capability.coding_agent_discard_session": {
    nameZh: "归档并清理编程会话",
    nameEn: "Discard Session",
    descZh: "归档编程会话目录，并移除对应的工作树和分支。",
    descEn: "Archives the session directory and removes its worktree and branch."
  }
};

const containsChinese = (text: string) => /[\u3400-\u9fff]/u.test(text);

const readableName = (text: string) => text
  .replace(/^capability\./, "")
  .replace(/([a-z0-9])([A-Z])/g, "$1 $2")
  .replace(/[_.-]+/g, " ")
  .replace(/\b[a-z]/g, (letter) => letter.toUpperCase())
  .trim();

export function getCapabilityPresentation(capability: CapabilityDescriptor): CapabilityPresentation {
  const known = CAPABILITY_BILINGUAL_MAP[capability.id];
  if (known) return known;

  const name = capability.name?.trim() || "";
  const description = capability.description?.trim() || "";
  const chineseName = containsChinese(name);
  const chineseDescription = containsChinese(description);
  // Third-party descriptors do not guarantee translations. Preserve their original
  // text and clearly label missing copy instead of inventing a translated behavior.
  return {
    nameZh: chineseName ? name : "扩展能力",
    nameEn: readableName(chineseName || !name ? capability.id : name),
    descZh: chineseDescription ? description : description
      ? "此能力暂未提供中文说明，请参阅下方原文。"
      : "此能力暂未提供说明。",
    descEn: chineseDescription ? "No English description provided."
      : description || "No description provided.",
  };
}
