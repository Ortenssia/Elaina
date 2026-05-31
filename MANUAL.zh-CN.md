# Elaina 操作手册（中文）

## 0. 前置条件

- Windows + Anaconda 已安装
- 项目目录：`项目根目录`
- 你已创建环境：`项目根目录\.conda\envs\Elaina`

## 1. 只改两个文件

### 1.1 环境变量：`项目根目录\.env`

至少保证下面这几个不为空（按你的供应商填写）：

```dotenv
MAINMODELAPI_BASE_URL=https://api.deepseek.com
MAINMODELAPI_API_KEY=你的主模型Key

MULTIMODELAPI_BASE_URL=https://dashscope.aliyuncs.com/compatible-mode/v1
MULTIMODELAPI_API_KEY=你的多模态Key

SPEECHAPI_BASE_URL=https://api.deepseek.com
SPEECHAPI_API_KEY=你的语音Key

LMSTUDIO_BASE_URL=http://127.0.0.1:1234/v1
LMSTUDIO_API_KEY=lm-studio
```

### 1.2 运行配置：`Config\setting.yaml`

你主要改 `models` 区域：

- `reason_primary`：主推理模型
- `reason_backup`：超时时的备份模型
- `vision_primary`：视觉模型
- `asr_primary`：语音转写模型
- `tts_primary`：语音合成模型

注意：`model` 名称必须和平台真实模型 ID 一致。

## 2. 安装与启动

在 Anaconda Prompt 执行：

```powershell
conda activate .\.conda\envs\Elaina
cd /d 你的项目根目录
pip install -e .
powershell -ExecutionPolicy Bypass -File Tool\launch\chat.ps1
```

看到：

`[Elaina] chat ready. commands: /vision <desc>, /audio <hint>, /exit`

说明启动成功。

## 3. 基本使用

1. 文本聊天：直接输入内容  
2. 视觉链路：`/vision 请描述桌面上的窗口布局`  
3. 语音链路（当前是文本模拟）：`/audio 今天天气不错我们去散步吧`  
4. 退出：`/exit`

## 4. 快速排错

### 4.1 `Unsupported provider ...`

原因：`setting.yaml` 里 `models.*.provider` 名称与 `providers` 键不一致。  
修复：确保完全同名（区分大小写）。

### 4.2 `Invalid URL '/chat/completions'` 或 `MissingSchema`

原因：`base_url` 为空或写错。  
修复：检查 `.env` 的 `*_BASE_URL` 是否完整（包含 `https://`）。

### 4.3 `HTTP 401/403`

原因：Key 错误或无权限。  
修复：检查 `.env` 的 `*_API_KEY` 与账号模型权限。

### 4.4 超时或很慢

先做三件事：

1. 把 `max_tokens` 调低（例如 1600 -> 512）  
2. 关闭模型的深度思考模式（如有）  
3. 缩短 prompt（减少历史和冗余系统指令）

### 4.5 返回空文本

常见原因是模型只输出思考片段或被截断。  
修复：降低 `temperature`，并确保系统提示要求“只输出最终答案”。

## 5. 切换到本地保底（可选）

如果要启用 LM Studio：

1. 在 LM Studio 加载本地模型  
2. 打开 Local Server（`127.0.0.1:1234`）  
3. `setting.yaml` 里把 `reason_backup.provider` 指向 `LMStudio`

## 6. 推荐维护节奏

1. 先固定一组可用配置（不要频繁同时改很多参数）  
2. 每次只改一个变量并测试  
3. 可用后再做角色设定增强（persona + few-shot）

## 7. 动漫立绘图层分解与重建 (See-through)

该工具可以将单张静态动漫人设/立绘，自动分解为多达 23 个独立的语义图层（如发型、眼睛、衣服等）并重建导出为 `.psd` 文件。

### 7.1 前置条件与环境激活

使用独立的 `see_through` Conda 环境：
```powershell
# 1. 激活专用环境
conda activate .\.conda\envs\see_through

# 2. 进入 Vision 工具根目录
cd /d Vision\see-through
```

### 7.2 8GB 显存极速 Blockswap 运行 (推荐 RTX 4070 笔记本及 8GB 显存用户)

该方案在 `bf16` 原始精度下运行（画质完全无损），利用内存/显存块交换技术将显存控制在 ~8GB。**不需要安装任何额外的三方量化库，直接可以使用！**

- **单张图片处理**：
  ```powershell
  python inference/scripts/inference_psd_blockswap.py --srcp "你的图片文件路径.png" --save_to_psd
  ```
- **批量处理整个文件夹**：
  ```powershell
  # 在 PowerShell 中批量运行
  Get-ChildItem "你的图片文件夹路径\*" -Include *.png, *.jpg, *.jpeg | ForEach-Object { python inference/scripts/inference_psd_blockswap.py --srcp $_.FullName --save_to_psd }
  ```

### 7.3 其他运行模式（备选）

#### 7.3.1 NF4 高精量化版 (需要安装额外库)
占用约 8GB 显存，处理速度较快。需要先安装 bitsandbytes 库：
```powershell
# 安装量化库（仅需一次）
pip install -r requirements-inference-bnb.txt

# 运行处理
python inference/scripts/inference_psd_quantized.py --srcp "你的图片文件路径.png" --save_to_psd
```

#### 7.3.2 默认完整版 (显存需 >= 12GB-16GB)
*注意：在 8GB 显存设备上运行此脚本会导致严重掉速（爆显存转内存交换）。*
```powershell
python inference/scripts/inference_psd.py --srcp "你的图片路径" --save_to_psd
```

### 7.4 结果输出

处理结果默认保存在 `Vision\see-through\workspace` 目录下相应的输出文件夹中（例如 `workspace/layerdiff_output_blockswap`）。输出包含：
- 导出的多图层 `.psd` 文件（可以直接用 Photoshop 或 Live2D 导入工具打开）
- 深度图及各语义分解图层图片
- 运行统计 JSON 文件

---

如果你想，我下一步可以继续给你补一份 `config/persona/elaina_profile.template.yaml`，直接用于“小说版+动画版”融合设定提取。
