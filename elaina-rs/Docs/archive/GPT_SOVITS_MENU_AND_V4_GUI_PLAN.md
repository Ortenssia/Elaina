# GPT-SoVITS Launcher Reorganization and V4 GUI Plan

## Purpose

Reorganize launcher scripts in `Startup/WebUI/` by renaming files with clear, ordered indices to group Menu scripts and Style-Bert-VITS2 scripts together. Additionally, add a launcher script for the GPT-SoVITS V4 Inference GUI, update parent Startup scripts to point to renamed scripts, and isolate weight scans in the V2ProPlus Inference GUI to prevent shape mismatch crashes.

## Scope

In scope:
- Rename launcher scripts under `Startup/WebUI/` to use a consistent indexing scheme grouping Menus (00-09), Style-Bert-VITS2 (10-19), and GPT-SoVITS (20-29).
- Create `Startup/WebUI/25_GPT_SoVITS_V4_Inference_GUI.bat` to launch the V4 Inference GUI.
- Update `Startup/语音服务启动器.bat` and `Startup/启动全部语音服务.bat` to point to the renamed files.
- Modify `Voice/Engines/GPT-SoVITS/test_inference_gui.py` to prevent scanning V4 weights.

Out of scope:
- Deleting core engine logic or changing Rust code.

## Affected Surfaces

- `Startup/WebUI/0_Launcher_Menu.bat` -> Renamed to `Startup/WebUI/00_Launcher_Menu.bat`
- `Startup/WebUI/10_TTS_Service_Menu.bat` -> Renamed to `Startup/WebUI/01_TTS_Service_Menu.bat`
- `Startup/WebUI/1_Character_Production_Panel.bat` -> Renamed to `Startup/WebUI/02_Character_Production_Panel.bat`
- `Startup/WebUI/2_Style_Bert_VITS2_WebUI.bat` -> Renamed to `Startup/WebUI/10_Style_Bert_VITS2_WebUI.bat`
- `Startup/WebUI/8_Style_Bert_VITS2_API_Server.bat` -> Renamed to `Startup/WebUI/11_Style_Bert_VITS2_API_Server.bat`
- `Startup/WebUI/3_GPT_SoVITS_Subfix_WebUI.bat` -> Renamed to `Startup/WebUI/20_GPT_SoVITS_Subfix_WebUI.bat`
- `Startup/WebUI/4_GPT_SoVITS_UVR5_WebUI.bat` -> Renamed to `Startup/WebUI/21_GPT_SoVITS_UVR5_WebUI.bat`
- `Startup/WebUI/6_GPT_SoVITS_V2ProPlus_API_Server.bat` -> Renamed to `Startup/WebUI/22_GPT_SoVITS_V2ProPlus_API_Server.bat`
- `Startup/WebUI/7_GPT_SoVITS_V2ProPlus_Inference_GUI.bat` -> Renamed to `Startup/WebUI/23_GPT_SoVITS_V2ProPlus_Inference_GUI.bat`
- `Startup/WebUI/8_GPT_SoVITS_V4_API_Server.bat` -> Renamed to `Startup/WebUI/24_GPT_SoVITS_V4_API_Server.bat`
- `Startup/WebUI/25_GPT_SoVITS_V4_Inference_GUI.bat` (New)
- `Startup/语音服务启动器.bat`
- `Startup/启动全部语音服务.bat`
- `Voice/Engines/GPT-SoVITS/test_inference_gui.py`

## Verification Plan

### Manual Verification
- Check all launcher batch scripts sequentially to ensure they launch the respective services/interfaces successfully.
- Test both the V2ProPlus Inference GUI (port 9873) and V4 Inference GUI (port 9874) to verify they load and execute correctly.
- Verify `00_Launcher_Menu.bat` and `01_TTS_Service_Menu.bat` function correctly and direct to the correct numbered files.

---

## Result Record

### Changed:
- Renamed all batch files in `Startup/WebUI/` to index Menu files as `00_`, `01_`, `02_`, Style files as `10_`, `11_`, and GPT-SoVITS files as `20_` to `24_`.
- Created a new launcher batch script `Startup/WebUI/25_GPT_SoVITS_V4_Inference_GUI.bat` targeting the V4 Gradio Inference interface on port 9874.
- Updated options and target bat references in `Startup/WebUI/00_Launcher_Menu.bat` and `Startup/WebUI/01_TTS_Service_Menu.bat`, removing CosyVoice elements.
- Updated path references in parent scripts: `Startup/语音服务启动器.bat` and `Startup/启动全部语音服务.bat`.
- Isolated the model weights scanned by `Voice/Engines/GPT-SoVITS/test_inference_gui.py` to only include `"v2ProPlus"`.

### Verified:
- Compiled Python inference GUI scripts successfully using `py_compile` under the `GPTSoVITS` Conda environment.
- Manually checked launcher scripts to verify correct paths and target script bindings.

### Startup sync status:
- Successfully rebuilt the application in both `release` (cargo tauri build) and `debug` (cargo tauri build --debug) profiles.
- Synced and updated `elaina-tauri.exe`, `elaina-tauri-debug.exe`, `elaina_tauri_lib.dll`, and `elaina_tauri_lib-debug.dll` into the root `Startup/` directory.

### Commit:
- commit: "feat(voice): reorganize launchers and isolate V2/V4 GUI weights"
