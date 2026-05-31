# Voice Tools

Canonical training audio format: `44.1kHz`, mono, `PCM_16`.

Analysis models still use their own rates internally:

- Silero VAD: `16kHz`
- ECAPA speaker embeddings: `16kHz`
- Whisper ASR: `16kHz`
- GPT-SoVITS v2ProPlus in this workspace: training config currently uses `32kHz`

Model/cache locations are pinned to this workspace by the active voice scripts:

- Whisper checkpoints: `F:\Elaina\Voice\Engines\Whisper`
- ECAPA speaker model: `F:\Elaina\Voice\Engines\Ecapa`
- Demucs model/cache downloads: `F:\Elaina\Voice\Engines\Demucs`
- Silero VAD torch hub cache: `F:\Elaina\Voice\Engines\SileroVad`
- HuggingFace cache used by voice tools: `F:\Elaina\Voice\Engines\HuggingFace`

---

## Data Directory Layout

```
F:\Elaina\Voice\Data\
├── Raw\                          ← 用户维护，脚本严格只读
│   ├── 魔女の旅々 动漫\           (.mp4)
│   └── 魔女の旅々 特装版ドラマCD\  (.mp3)
├── Process\
│   ├── extracted\
│   │   ├── anime\    ep01.wav … ep12.wav
│   │   ├── dramaCD\  ep01.wav … epNN.wav
│   │   └── legacy\   (旧 raw\ 迁移来的文件，待手动分类)
│   ├── demucs\       vocals.wav
│   ├── ecapa\        片段 + metadata.json + embeddings\
│   ├── postprocess\  去噪+归一化后的片段
│   ├── speaker_candidates\
│   ├── ref\          说话人匹配参考音频
│   └── temp\
└── DataSets\
    └── Elaina_YYYYMMDD_HHMMSS_<sources>\
        ├── wavs\  filelist.txt  manifest.json  dataset_info.json

F:\Elaina\Models\Elaina\Voice\   ← 仅 TTS 推理业务逻辑
    alarm\        dialogue\    interactive\
    music\        ref\         models\
```

> **`Process\extracted\legacy\`** 存放从旧 `Models\Elaina\Voice\raw\` 迁移的 ep01~ep38.wav。
> 请手动确认 ep01~ep12 为动漫，其余为剧情 CD，然后分别移入 `anime\` 和 `dramaCD\` 子目录。

---

## Recommended Pipeline

1. **`extract_audio.py`**
   从 `Raw\魔女の旅々 动漫\` MP4 提取音频 → `Process\extracted\anime\epXX.wav`

2. **`prepare_drama_cd.py`**
   从 `Raw\魔女の旅々 特装版ドラマCD\` MP3 转换 → `Process\extracted\dramaCD\epXX.wav`

3. **`demix_all.py --source anime|dramaCD`**
   批量 Demucs 人声分离 → `Process\demucs\`

4. **`demix_and_transcribe.py --source anime|dramaCD --all`**
   完整管道：Demucs → VAD → ECAPA → Whisper → `Process\ecapa\`

5. **`voice_postprocess.py`**
   质量分级、去噪、归一化 → `Process\postprocess\`

6. **`package_dataset.py [--sources anime dramaCD]`**
   打包带时间戳训练集 → `DataSets\Elaina_YYYYMMDD_HHMMSS_<sources>\`

7. **`prepare_style_bert_vits2.py`**
   自动读取最新 DataSet → 复制到 Style-Bert-VITS2 工作区

---

## Support Tools

- `build_ref_audio.py` — 从高置信度片段构建 TTS 推理参考音频（输出到 `Models\Elaina\Voice\` 推理目录）
- `workshop_voice_clean.py --src-type anime|dramaCD` — Workshop 准备源文件并运行 Demucs
- `workshop_voice_cluster.py --episode N` — Workshop 说话人聚类候选
- `normalize_dataset_44100.py` — 对现有 DataSet 重采样到 44.1kHz
- `remove_bad_line.py` — 从最新 DataSet filelist 删除指定片段条目
- `restore_clean.py`, `restore_original.py`, `restore_and_preprocess.py` — Style-Bert-VITS2 工作区重置

## Deprecated

- `merge_filelists.py` — **已废弃**，使用 `package_dataset.py` 替代

## Archived Legacy Scripts

These scripts predate the current 44.1kHz dataset convention or overlap with
the main pipeline. They were moved to
`F:\Elaina\Tool\archive\voice_legacy_20260525`:

- `extract_elaina_voice.py`
- `cluster_and_process.py`
- `filter_by_ref.py`
- `run_correct_extraction.py`
- `simple_embedder.py`

Do not use them as first-choice entry points. Restore from the archive only if
you need to compare old behavior.
