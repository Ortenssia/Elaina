# Conda & Python 虚拟环境恢复文档

> Archived on 2026-09-24. This record preserves past implementation evidence;
> use [current engineering guidance](../README.md) for active work.
> The Python application and several listed engines have been retired.
> The absolute paths, package counts and freeze-file locations below are a
> historical snapshot, not recovery commands for the current installation.
> See [current configuration ownership](../../../Config/README.md).

> 本文档用于在备份前删除 `.conda/` 和 `Voice/Engines/*/venv/` 后，原样恢复所有 Python 环境。
> 生成日期: 2026-06-04

---

## 总览

| 环境 | 路径 | Python | 包数量 | 用途 |
|---|---|---|---|---|
| GPTSoVITS | `.conda/envs/GPTSoVITS` | 3.10.20 | 237 | GPT-SoVITS 语音合成引擎 |
| CosyVoice3 | `.conda/envs/CosyVoice3` | 3.10.20 | 199 | CosyVoice3 语音克隆引擎 |
| Elaina | `.conda/envs/Elaina` | 3.11.15 | 174 | Elaina 主程序 (elaina-py) |
| SeeThrough | `.conda/envs/SeeThrough` | 3.10.20 | 132 | See-Through 视觉训练 |
| style-bert-venv | `Voice/Engines/Style-Bert-VITS2/venv` | 3.10.20 | - | Style-Bert-VITS2 引擎 |

**总计大小: 28G (conda) + 6.3G (venv) = 34.3G**

---

## 恢复步骤

### 前提条件

需要先安装 Miniconda/Miniconda3。本项目使用 **prefix-based** 环境 (安装在项目内部)，恢复时需要用 `--prefix` 参数。

### 1. 恢复 GPTSoVITS 环境 (237 packages)

```bash
# 创建环境
conda create -p f:/Elaina/.conda/envs/GPTSoVITS python=3.10 -y

# 激活环境
conda activate f:/Elaina/.conda/envs/GPTSoVITS

# 安装 PyTorch (CUDA)
pip install torch torchaudio --index-url https://download.pytorch.org/whl/cu118

# 安装 GPT-SoVITS 依赖
cd f:/Elaina/Voice/Engines/GPT-SoVITS
pip install -r requirements.txt
pip install -r extra-req.txt
```

### 2. 恢复 CosyVoice3 环境 (199 packages)

```bash
conda create -p f:/Elaina/.conda/envs/CosyVoice3 python=3.10 -y
conda activate f:/Elaina/.conda/envs/CosyVoice3

# CosyVoice3 的依赖在其源码目录
cd f:/Elaina/Voice/Engines/CosyVoice
pip install -r requirements.txt
```

### 3. 恢复 Elaina 环境 (174 packages)

```bash
conda create -p f:/Elaina/.conda/envs/Elaina python=3.11 -y
conda activate f:/Elaina/.conda/envs/Elaina

# 安装项目依赖
cd f:/Elaina
pip install -e ./elaina-py
# 如果有额外依赖，参考 elaina-py 内的 setup.py/pyproject.toml
```

### 4. 恢复 SeeThrough 环境 (132 packages)

```bash
conda create -p f:/Elaina/.conda/envs/SeeThrough python=3.10 -y
conda activate f:/Elaina/.conda/envs/SeeThrough

# See-Through 视觉训练环境
# 依赖包括 accelerate, torch, transformers 等
# 根据 Vision/See-Through/ 目录下的配置安装
pip install torch torchvision --index-url https://download.pytorch.org/whl/cu118
pip install accelerate transformers
```

### 5. 恢复 Style-Bert-VITS2 venv

```bash
cd f:/Elaina/Voice/Engines/Style-Bert-VITS2
python -m venv venv
venv/Scripts/activate

# 安装核心依赖
pip install torch torchaudio --index-url https://download.pytorch.org/whl/cu118
pip install -r requirements.txt
```

---

## 完整 pip freeze 备份

以下文件包含各环境在删除前的完整包列表，位于 `f:/Elaina/temp/`:

| 文件 | 环境 |
|---|---|
| `temp/GPTSoVITS_requirements.txt` | GPT-SoVITS 完整 freeze |
| `temp/CosyVoice3_requirements.txt` | CosyVoice3 完整 freeze |
| `temp/Elaina_requirements.txt` | Elaina 完整 freeze |
| `temp/SeeThrough_requirements.txt` | SeeThrough 完整 freeze |

可以用以下命令一键恢复 (激活对应环境后):

```bash
pip install -r f:/Elaina/temp/GPTSoVITS_requirements.txt
```

> ⚠️ 注意: freeze 文件中包含了一些本地路径包和 GPU 特定包 (如 `torch` 的 CUDA 版本)，恢复时可能需要根据实际硬件调整。

---

## 各引擎依赖说明

### GPT-SoVITS
- 依赖文件: `Voice/Engines/GPT-SoVITS/requirements.txt` + `extra-req.txt`
- 核心依赖: torch, torchaudio, transformers, faster-whisper, librosa, tensorboard
- 预训练模型: 自动下载到 `GPT_SoVITS/pretrained_models/`

### CosyVoice3
- 依赖文件: `Voice/Engines/CosyVoice/requirements.txt`
- 核心依赖: torch, torchaudio, transformers, modelscope
- 预训练模型: `Voice/Engines/CosyVoice/pretrained_models/` (9.1G，已保留)

### Style-Bert-VITS2
- 依赖文件: `Voice/Engines/Style-Bert-VITS2/requirements.txt`
- 核心依赖: torch<2.4, torchaudio<2.4, gradio, transformers, pyannote.audio
- 模型资产: `model_assets/` (5.7G), `bert/` (3.1G), `pretrained_jp_extra/` (463M)

### Elaina 主程序
- 依赖文件: `pyproject.toml` (项目根目录)
- 核心依赖: 主要的 AI 框架包

---

## 验证清单

恢复完成后逐项检查:

- [ ] `conda activate f:/Elaina/.conda/envs/GPTSoVITS` → `python -c "import torch; print(torch.cuda.is_available())"` → True
- [ ] `conda activate f:/Elaina/.conda/envs/CosyVoice3` → `python Voice/Engines/CosyVoice/webui.py --help`
- [ ] `conda activate f:/Elaina/.conda/envs/Elaina` → `python -c "import elaina"`
- [ ] `f:/Elaina/Voice/Engines/Style-Bert-VITS2/venv/Scripts/python -c "import torch; import gradio"`
- [ ] 启动各引擎的 TTS 服务确认正常工作
