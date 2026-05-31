"""Repair script for elaina_companion.py corrupted by fuzzy matching edits."""
import re

filepath = r"F:\Elaina\Tool\runtime\elaina_companion.py"

with open(filepath, "r", encoding="utf-8") as f:
    lines = f.readlines()

print(f"Original lines: {len(lines)}")

# ---- FIX 1: Remove duplicated _stop_mic (lines 1785-1804) ----
# The first _stop_mic at line 1765 is good. The second one at 1785 is a duplicate.
# Also fix the broken except block at line 1783 that's missing its body.

# Find the broken except at line ~1783 (0-indexed 1782) and the duplicate _stop_mic
# Lines 1783-1804 need to be replaced with just the except body
fix1_start = None
fix1_end = None
for i in range(len(lines)):
    if i > 1780 and 'except Exception as e:' in lines[i] and fix1_start is None:
        # Check if next non-blank line is "def _stop_mic" (the duplicate)
        for j in range(i+1, min(i+3, len(lines))):
            if 'def _stop_mic' in lines[j]:
                fix1_start = i  # The broken except line
                break
        if fix1_start:
            break

if fix1_start:
    # Find where the duplicate _stop_mic's _on_speech_detected starts
    for i in range(fix1_start + 1, len(lines)):
        if 'def _on_speech_detected' in lines[i]:
            fix1_end = i
            break
    
    if fix1_end:
        # Replace lines fix1_start to fix1_end with just the except body
        replacement = [
            '        except Exception as e:\r\n',
            '            self._add_system(f"[麦克风] 关闭错误: {e}")\r\n',
            '\r\n',
        ]
        lines[fix1_start:fix1_end] = replacement
        print(f"FIX 1: Removed duplicate _stop_mic (replaced lines {fix1_start+1}-{fix1_end+1})")

# ---- FIX 2: Restore missing _synthesize_tts method ----
# It should be between _is_asr_error_text and _set_tts_provider
synthesize_exists = any('def _synthesize_tts' in line for line in lines)
if not synthesize_exists:
    # Find _is_asr_error_text end and _set_tts_provider start
    asr_error_end = None
    set_tts_start = None
    for i, line in enumerate(lines):
        if 'def _is_asr_error_text' in line:
            # Find the end of this method
            for j in range(i+1, len(lines)):
                if lines[j].strip() and not lines[j].startswith(' ') and not lines[j].startswith('\t'):
                    break
                if re.match(r'^    def ', lines[j]):
                    asr_error_end = j
                    break
        if 'def _set_tts_provider' in line:
            set_tts_start = i
            break

    # Check if there are orphaned lines from _synthesize_tts between them  
    # (the speak_text = ja_text... etc.)
    if asr_error_end and set_tts_start:
        # Check what's between
        between = lines[asr_error_end:set_tts_start]
        orphan_lines = [l for l in between if 'speak_text' in l or 'voice_thoughts' in l or 'synthesize' in l]
        if orphan_lines:
            # Remove orphaned lines and insert complete method
            lines[asr_error_end:set_tts_start] = []
            set_tts_start = asr_error_end  # Recalculate
        
        synthesize_method = [
            '\r\n',
            '    def _synthesize_tts(self, ja_text: str, zh_text: str) -> str | None:\r\n',
            '        if not self.runtime or not self.voice_enabled:\r\n',
            '            return None\r\n',
            '        import re\r\n',
            '        # 1. Determine the raw text to speak based on tts_speech_mode\r\n',
            '        mode = getattr(self.runtime.config.companion, "tts_speech_mode", "ja_only")\r\n',
            '        if mode == "zh_only":\r\n',
            '            speak_text = zh_text\r\n',
            '        elif mode == "bilingual":\r\n',
            '            if ja_text.strip() and zh_text.strip():\r\n',
            '                speak_text = f"{ja_text} {zh_text}"\r\n',
            '            else:\r\n',
            '                speak_text = ja_text if ja_text.strip() else zh_text\r\n',
            '        else: # "ja_only"\r\n',
            '            speak_text = ja_text\r\n',
            '            \r\n',
            '        # 2. Filter out thoughts/parentheses if configured\r\n',
            '        if not getattr(self.runtime.config.companion, "voice_thoughts", False):\r\n',
            "            speak_text = re.sub(r'\\([^)]*\\)', '', speak_text)\r\n",
            "            speak_text = re.sub(r'（[^）]*）', '', speak_text)\r\n",
            "            speak_text = re.sub(r'\\[[^\\]]*\\]', '', speak_text)\r\n",
            "            speak_text = re.sub(r'【[^】]*】', '', speak_text)\r\n",
            '            speak_text = speak_text.strip()\r\n',
            '            \r\n',
            '        if not speak_text.strip():\r\n',
            '            return None\r\n',
            '            \r\n',
            '        try:\r\n',
            '            return self.runtime.task_router.tts.synthesize(speak_text)\r\n',
            '        except Exception as e:\r\n',
            '            self._add_system(f"[语音] 合成出错: {e}")\r\n',
            '            return None\r\n',
            '\r\n',
        ]
        lines[set_tts_start:set_tts_start] = synthesize_method
        print(f"FIX 2: Inserted _synthesize_tts method at line {set_tts_start+1}")
    else:
        print(f"FIX 2: Could not find insertion point (asr_error_end={asr_error_end}, set_tts_start={set_tts_start})")

# ---- FIX 3: Restore _toggle_voice and _start_tts_server ----
# Find _toggle_voice and check if it's correct
for i, line in enumerate(lines):
    if 'def _toggle_voice' in line:
        # Check if the body is correct (should have _start_tts_server call, not subprocess)
        next_lines = ''.join(lines[i:i+6])
        if 'subprocess.Popen' in next_lines:
            # Broken — need to replace
            # Find the end of the broken block
            for j in range(i+1, len(lines)):
                if re.match(r'^    def ', lines[j]) and 'def _toggle_voice' not in lines[j]:
                    broken_end = j
                    break
            
            replacement = [
                '    def _toggle_voice(self, checked: bool):\r\n',
                '        if checked:\r\n',
                '            self._start_tts_server()\r\n',
                '        else:\r\n',
                '            self._stop_tts_server()\r\n',
                '        self.tray_voice_action.setChecked(checked)\r\n',
                '\r\n',
                '    def _start_tts_server(self):\r\n',
                '        provider = self.runtime.task_router.tts.active_provider if self.runtime else "cosyvoice"\r\n',
                '\r\n',
                '        if provider == "aliyun":\r\n',
                '            self.voice_enabled = True\r\n',
                '            self._add_system("[语音] 云端 TTS 已启用")\r\n',
                '            return\r\n',
                '\r\n',
                '        if self.tts_process and self.tts_process.poll() is None:\r\n',
                '            self.voice_enabled = True\r\n',
                '            return\r\n',
                '\r\n',
                '        self._add_system(f"[语音] 启动引擎 ({provider.upper()})...")\r\n',
                '        try:\r\n',
                '            if provider == "gpt-sovits":\r\n',
                '                if not GPT_SOVITS_PY.exists():\r\n',
                '                    raise FileNotFoundError(f"Python not found: {GPT_SOVITS_PY}")\r\n',
                '                if not GPT_SOVITS_API.exists():\r\n',
                '                    raise FileNotFoundError(f"GPT-SoVITS API not found: {GPT_SOVITS_API}")\r\n',
                '                self.tts_process = subprocess.Popen(\r\n',
                '                    [str(GPT_SOVITS_PY), str(GPT_SOVITS_API), "-p", "9880"],\r\n',
                '                    cwd=str(GPT_SOVITS_DIR),\r\n',
                '                    creationflags=subprocess.CREATE_NEW_CONSOLE if sys.platform == "win32" else 0,\r\n',
                '                )\r\n',
                '            else:\r\n',
                '                if not COSYVOICE_PY.exists():\r\n',
                '                    raise FileNotFoundError(f"Python not found: {COSYVOICE_PY}")\r\n',
                '                if not TTS_SERVER.exists():\r\n',
                '                    raise FileNotFoundError(f"CosyVoice server not found: {TTS_SERVER}")\r\n',
                '                self.tts_process = subprocess.Popen(\r\n',
                '                    [str(COSYVOICE_PY), str(TTS_SERVER)],\r\n',
                '                    creationflags=subprocess.CREATE_NEW_CONSOLE if sys.platform == "win32" else 0,\r\n',
                '                )\r\n',
                '            threading.Thread(target=self._poll_tts_ready, daemon=True).start()\r\n',
                '        except Exception as e:\r\n',
                '            self._add_system(f"[语音] 启动失败: {e}")\r\n',
                '            self.toolbar.voice_btn.setChecked(False)\r\n',
                '\r\n',
            ]
            lines[i:broken_end] = replacement
            print(f"FIX 3: Restored _toggle_voice + _start_tts_server (replaced lines {i+1}-{broken_end+1})")
        else:
            print(f"FIX 3: _toggle_voice looks OK at line {i+1}")
        break

# ---- FIX 4: Queue clearing race fix in _interrupt_response ----
for i, line in enumerate(lines):
    if 'def _interrupt_response' in line:
        # Find the queue clearing loops and add ValueError catch
        for j in range(i, min(i+30, len(lines))):
            if 'self.tts_queue.task_done()' in lines[j] and 'try:' not in lines[j-1]:
                # Wrap in try/except ValueError
                indent = '                '
                old_line = lines[j]
                lines[j] = f'{indent}try:\r\n{indent}    self.tts_queue.task_done()\r\n{indent}except ValueError:\r\n{indent}    pass  # Worker thread already called task_done\r\n'
                print(f"FIX 4a: Wrapped tts_queue.task_done() at line {j+1}")
                break
        for j in range(i, min(i+30, len(lines))):
            if 'self.play_queue.task_done()' in lines[j] and 'try:' not in lines[j-1]:
                indent = '                '
                lines[j] = f'{indent}try:\r\n{indent}    self.play_queue.task_done()\r\n{indent}except ValueError:\r\n{indent}    pass  # Worker thread already called task_done\r\n'
                print(f"FIX 4b: Wrapped play_queue.task_done() at line {j+1}")
                break
        break

# ---- Remove orphaned lines ----
# Check for any orphaned speak_text/mode lines between _is_asr_error_text return and next def
for i, line in enumerate(lines):
    if 'def _is_asr_error_text' in line:
        for j in range(i+1, len(lines)):
            if re.match(r'^    def ', lines[j]):
                # Check for orphans between i and j
                between_range = range(i+1, j)
                orphans = []
                past_return = False
                for k in between_range:
                    stripped = lines[k].strip()
                    if 'return any(marker' in lines[k]:
                        past_return = True
                    elif past_return and stripped and not stripped.startswith('#'):
                        if 'speak_text' in stripped or 'mode ==' in stripped or 'else:' in stripped:
                            orphans.append(k)
                if orphans:
                    for k in sorted(orphans, reverse=True):
                        del lines[k]
                    print(f"FIX 5: Removed {len(orphans)} orphaned lines after _is_asr_error_text")
                break
        break

with open(filepath, "w", encoding="utf-8") as f:
    f.writelines(lines)

print(f"\nFinal lines: {len(lines)}")
print("Repair complete!")
