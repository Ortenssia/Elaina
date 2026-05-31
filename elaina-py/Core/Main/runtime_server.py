# -*- coding: utf-8 -*-
import json
import os
import queue
import sys
import threading
from pathlib import Path
from fastapi import FastAPI, Request
from fastapi.middleware.cors import CORSMiddleware
from fastapi.responses import StreamingResponse
from fastapi.staticfiles import StaticFiles

# Resolve imports from elaina-py
sys.path.append(str(Path(__file__).resolve().parent.parent))

from Loader.bootstrap import build_runtime

app = FastAPI(title="Elaina Desktop Companion Backend Server")

# Enable CORS for Tauri frontend
app.add_middleware(
    CORSMiddleware,
    allow_origins=["*"],  # Tauri origin could be custom or localhost
    allow_credentials=True,
    allow_methods=["*"],
    allow_headers=["*"],
)

app.mount("/assets", StaticFiles(directory="F:/Elaina"), name="assets")

# Build unified runtime service
print("[Server] Initializing Elaina Runtime Engine (ASR, LLM, TTS, Memory)...")
runtime = build_runtime()
print("[Server] Runtime Engine initialized successfully.")

def ensure_psd_cache(skin_path_relative: str):
    """Ensure the slice cache exists for the specified PSD skin, generating it if missing."""
    if not skin_path_relative:
        return
    project_root = Path("F:/Elaina")
    psd_path = project_root / "Models" / "Elaina" / skin_path_relative
    if not psd_path.exists():
        print(f"[PSD Slice] PSD file not found at {psd_path}")
        return
    
    cache_dir = psd_path.parent / f"{psd_path.stem}_cache_v3"
    layout_path = cache_dir / "model_layout.json"
    
    if cache_dir.exists() and layout_path.exists():
        print(f"[PSD Slice] Cache directory already exists at {cache_dir}")
        return
        
    print(f"[PSD Slice] Generating slice package for {psd_path.name} inside {cache_dir}...")
    cache_dir.mkdir(parents=True, exist_ok=True)
    
    try:
        from psd_tools import PSDImage
        
        psd = PSDImage.open(psd_path)
        
        # Read depth configuration if available
        json_path = psd_path.with_suffix(".psd.json")
        parts = {}
        if json_path.exists():
            try:
                p_data = json.loads(json_path.read_text(encoding="utf-8"))
                parts = p_data.get("parts", {})
            except Exception as je:
                print(f"[PSD Slice] Error parsing JSON layout: {je}")
                
        import numpy as np
        manifest_layers = []
        for idx, layer in enumerate(psd):
            name_lower = layer.name.lower().strip()
            is_bg = "background" in name_lower or "reference" in name_lower or "画布" in name_lower
            if is_bg or layer.width == 0 or layer.height == 0:
                continue
                
            safe_name = "".join(c for c in layer.name if c.isalnum() or c in ('-', '_')).strip()
            filename = f"{idx:02d}_{safe_name}.png"
            out_path = cache_dir / filename
            
            layer_img = layer.topil().convert("RGBA")
            arr = np.array(layer_img)
            non_transparent = np.where(alpha > 40)
            
            if non_transparent[0].size > 0 and non_transparent[1].size > 0:
                ymin, ymax = non_transparent[0].min(), non_transparent[0].max()
                xmin, xmax = non_transparent[1].min(), non_transparent[1].max()
                
                # Expand bounding box by 15 pixels to protect anti-aliasing and soft edges
                ymin = max(0, ymin - 15)
                ymax = min(layer_img.height - 1, ymax + 15)
                xmin = max(0, xmin - 15)
                xmax = min(layer_img.width - 1, xmax + 15)
                
                layer_img = layer_img.crop((xmin, ymin, xmax + 1, ymax + 1))
                layer_left = int(layer.left + xmin)
                layer_top = int(layer.top + ymin)
                layer_width = int(xmax - xmin + 1)
                layer_height = int(ymax - ymin + 1)
            else:
                layer_left = int(layer.left)
                layer_top = int(layer.top)
                layer_width = int(layer.width)
                layer_height = int(layer.height)
                
            layer_img.save(out_path, "PNG")
            
            # Match layout parts to map depth_median
            depth_val = 0.5
            for p_name, p_val in parts.items():
                if p_name.lower() == name_lower or p_name.lower() in name_lower or name_lower in p_name.lower():
                    depth_val = p_val.get("depth_median", 0.5)
                    break
                    
            manifest_layers.append({
                "name": layer.name.replace("\u0000", "").replace("\x00", "").strip(),
                "filename": filename,
                "width": layer_width,
                "height": layer_height,
                "x": layer_left,
                "y": layer_top,
                "z_index": idx,
                "depth": depth_val,
                "visible": layer.is_visible()
            })
            
        layout_data = {
            "model_name": psd_path.stem,
            "canvas_width": psd.width,
            "canvas_height": psd.height,
            "layers": manifest_layers
        }
        layout_path.write_text(json.dumps(layout_data, indent=2, ensure_ascii=False), encoding="utf-8")
        print(f"[PSD Slice] Slice package generated successfully.")
    except Exception as e:
        print(f"[PSD Slice] Failed to generate slice cache: {e}")

def read_current_skin():
    try:
        setting_yaml = Path("F:/Elaina/Config/setting.yaml")
        if setting_yaml.exists():
            content = setting_yaml.read_text(encoding="utf-8")
            for line in content.splitlines():
                if line.strip().startswith("skin:"):
                    return line.split(":", 1)[1].strip().strip('"').strip("'")
    except Exception:
        pass
    return ""

# Auto-generate cache for current skin on startup
try:
    print("[Server] Checking and ensuring PSD cache on startup...")
    ensure_psd_cache(read_current_skin())
except Exception as startup_err:
    print(f"[Server] Startup PSD cache generation error: {startup_err}")

@app.get("/api/status")
async def api_status():
    """Get Elaina's current intimacy level and mood."""
    try:
        repo = runtime.task_router.reasoner.memory.repo
        intimacy_state = repo.get_character_state("intimacy")
        mood_state = repo.get_character_state("mood")
        
        intimacy = intimacy_state.val_num if intimacy_state else 20.0
        mood = mood_state.val_text if mood_state else "Normal"
        
        # Calculate level description based on intimacy
        if intimacy <= 15.0:
            level_desc = "冷淡、带刺的戒备关系"
        elif intimacy <= 50.0:
            level_desc = "正常的毒舌吐槽、冷静旁观的旅行者"
        elif intimacy <= 85.0:
            level_desc = "亲切的朋友、偶尔毒舌的傲娇学姐"
        else:
            level_desc = "极其温柔甜美、托付一生的旅伴"
            
        return {
            "intimacy": intimacy,
            "mood": mood,
            "level_description": level_desc
        }
    except Exception as e:
        return {"error": str(e)}

@app.post("/api/chat")
async def api_chat(request: Request):
    """Bilingual chat prompt streaming endpoint."""
    payload = await request.json()
    user_prompt = payload.get("text", "").strip()
    if not user_prompt:
        return {"error": "Empty prompt"}
        
    event_queue = queue.Queue()
    
    def on_consolidated(new_mood, new_intimacy, new_lore=None):
        event_queue.put({
            "type": "consolidated",
            "mood": new_mood,
            "intimacy": new_intimacy,
            "lore": new_lore
        })

    def event_generator():
        try:
            # Streams dicts of {"type": "zh_token"|"ja_sentence"|"mood", "text": "..."}
            stream = runtime.task_router.reasoner.reply_bilingual_stream(
                user_prompt=user_prompt,
                on_consolidated_cb=on_consolidated,
            )
            for item in stream:
                yield json.dumps(item) + "\n"
                
            # Flush consolidated events
            while not event_queue.empty():
                yield json.dumps(event_queue.get()) + "\n"
        except Exception as exc:
            yield json.dumps({"type": "error", "text": str(exc)}) + "\n"
            
    return StreamingResponse(event_generator(), media_type="application/x-ndjson")

@app.post("/api/tts")
async def api_tts(request: Request):
    """Synthesize text to speech wav file, returning absolute path."""
    payload = await request.json()
    text = payload.get("text", "").strip()
    mood = payload.get("mood", "Normal")
    if not text:
        return {"error": "Empty text"}
        
    try:
        # Pre-process text to remove thoughts
        import re
        speak_text = re.sub(r'[（(][^）)]*[）)]', '', text)
        speak_text = re.sub(r'[【\[][^】\]]*[】\]]', '', speak_text)
        speak_text = speak_text.strip()
        
        if not speak_text:
            return {"wav_path": ""}
            
        wav_path = runtime.task_router.tts.synthesize(speak_text)
        if wav_path and os.path.exists(wav_path):
            return {"wav_path": str(wav_path)}
        else:
            return {"error": "TTS synthesis returned invalid path"}
    except Exception as e:
        return {"error": str(e)}

@app.post("/api/update_intimacy")
async def api_update_intimacy(request: Request):
    """Manually update intimacy level (e.g. from interaction click)."""
    payload = await request.json()
    delta = payload.get("delta", 0.0)
    try:
        repo = runtime.task_router.reasoner.memory.repo
        intimacy_state = repo.get_character_state("intimacy")
        current = intimacy_state.val_num if intimacy_state else 20.0
        new_intimacy = max(0.0, min(100.0, current + delta))
        repo.set_character_state("intimacy", val_num=new_intimacy)
        return {"success": True, "intimacy": new_intimacy}
    except Exception as e:
        return {"error": str(e)}

@app.get("/api/settings/get_memory_info")
async def api_get_memory_info():
    """Get counts of stored memories in SQLite database."""
    try:
        repo = runtime.task_router.reasoner.memory.repo
        counts = repo.get_memory_counts()
        return {"success": True, "counts": counts}
    except Exception as e:
        return {"error": str(e)}

@app.post("/api/settings/clear_memory")
async def api_clear_memory(request: Request):
    """Clear specific categories of memories in SQLite database."""
    payload = await request.json()
    scopes = {
        "dialogue_history": payload.get("dialogue_history", False),
        "user_facts": payload.get("user_facts", False),
        "episodic_milestones": payload.get("episodic_milestones", False),
        "custom_lore": payload.get("custom_lore", False),
        "reset_character_state": payload.get("reset_character_state", False),
    }
    try:
        repo = runtime.task_router.reasoner.memory.repo
        affected = repo.clear_memory(**scopes)
        return {"success": True, "affected": affected}
    except Exception as e:
        return {"error": str(e)}

@app.post("/api/settings/force_state")
async def api_force_state(request: Request):
    """Force override character intimacy score and mood state."""
    payload = await request.json()
    intimacy = payload.get("intimacy")
    mood = payload.get("mood")
    try:
        repo = runtime.task_router.reasoner.memory.repo
        if intimacy is not None:
            repo.set_character_state("intimacy", val_num=float(intimacy))
        if mood is not None:
            repo.set_character_state("mood", val_text=str(mood))
        return {"success": True}
    except Exception as e:
        return {"error": str(e)}

@app.get("/api/settings/get_skins")
async def api_get_skins():
    """List available clothing skins in Models directory and retrieve current skin."""
    try:
        clothing_dir = Path("F:/Elaina/Models/Elaina/Clothing")
        skins = []
        if clothing_dir.exists():
            for item in clothing_dir.iterdir():
                if item.is_dir():
                    psd_files = list(item.glob("*.psd"))
                    if psd_files:
                        skins.append({
                            "name": item.name,
                            "path": f"Clothing/{item.name}/{psd_files[0].name}"
                        })
        
        # Read current skin from setting.yaml
        setting_path = Path("F:/Elaina/Config/setting.yaml")
        current_skin = ""
        if setting_path.exists():
            content = setting_path.read_text(encoding="utf-8")
            for line in content.splitlines():
                if line.strip().startswith("skin:"):
                    current_skin = line.split(":", 1)[1].strip().strip('"').strip("'")
                    break
        return {"success": True, "skins": skins, "current_skin": current_skin}
    except Exception as e:
        return {"error": str(e)}

@app.post("/api/settings/set_skin")
async def api_set_skin(request: Request):
    """Update preferred skin path in setting.yaml."""
    payload = await request.json()
    skin_path = payload.get("skin_path")
    if not skin_path:
        return {"error": "No skin_path provided"}
    try:
        # Pre-generate PSD cache first
        ensure_psd_cache(skin_path)
        
        setting_yaml = Path("F:/Elaina/Config/setting.yaml")
        if setting_yaml.exists():
            content = setting_yaml.read_text(encoding="utf-8")
            new_lines = []
            for line in content.splitlines():
                if line.strip().startswith("skin:"):
                    indent = line[:len(line) - len(line.lstrip())]
                    new_lines.append(f"{indent}skin: \"{skin_path}\"")
                else:
                    new_lines.append(line)
            setting_yaml.write_text("\n".join(new_lines), encoding="utf-8")
            return {"success": True}
        else:
            return {"error": "setting.yaml not found"}
    except Exception as e:
        return {"error": str(e)}

if __name__ == "__main__":
    import uvicorn
    # Start on localhost:8000
    uvicorn.run(app, host="127.0.0.1", port=8000)
