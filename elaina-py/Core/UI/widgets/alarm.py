# -*- coding: utf-8 -*-
from __future__ import annotations

import re
import shutil
import time
import uuid
from datetime import datetime, timedelta
from pathlib import Path

import yaml
from PySide6.QtCore import QObject, QTimer, Signal

from Main.utils import PROJ


DEFAULT_ALARM_SOUND = "小自恋的得意之声.wav"
REMINDER_PATTERN = re.compile(r"\[REMINDER:\s*([^|\]]+)\s*\|\s*([^\]]+)\]")


def parse_time_expr(value: str) -> float | None:
    """Parse common reminder time expressions into a unix timestamp."""
    text = value.strip()
    now = datetime.now()

    relative_patterns = [
        (r"(\d+(?:\.\d+)?)\s*(秒|秒钟|s|sec|seconds?)\s*(后|later)?", "seconds"),
        (r"(\d+(?:\.\d+)?)\s*(分钟|分|m|min|minutes?)\s*(后|later)?", "minutes"),
        (r"(\d+(?:\.\d+)?)\s*(小时|时|h|hr|hours?)\s*(后|later)?", "hours"),
        (r"(\d+(?:\.\d+)?)\s*(天|日|d|days?)\s*(后|later)?", "days"),
    ]
    for pattern, unit in relative_patterns:
        match = re.fullmatch(pattern, text, flags=re.IGNORECASE)
        if match:
            return (now + timedelta(**{unit: float(match.group(1))})).timestamp()

    absolute_formats = (
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d %H:%M",
        "%Y/%m/%d %H:%M:%S",
        "%Y/%m/%d %H:%M",
    )
    for fmt in absolute_formats:
        try:
            return datetime.strptime(text, fmt).timestamp()
        except ValueError:
            pass

    clock_match = re.fullmatch(r"(?:(今天|明天|后天)\s*)?(\d{1,2})[:：](\d{2})", text)
    if clock_match:
        day_word, hour_raw, minute_raw = clock_match.groups()
        target = now.replace(hour=int(hour_raw), minute=int(minute_raw), second=0, microsecond=0)
        if day_word == "明天":
            target += timedelta(days=1)
        elif day_word == "后天":
            target += timedelta(days=2)
        elif day_word is None and target <= now:
            target += timedelta(days=1)
        return target.timestamp()

    return None


class AlarmScheduler(QObject):
    alarm_triggered = Signal(str, str)

    def __init__(self, parent_companion=None):
        super().__init__(parent_companion)
        self.companion = parent_companion
        self.alarms_list: list[dict] = []
        self.alarm_file = PROJ / "Config" / "alarms.yaml"
        self.alarms_dir = PROJ / "Models" / "Elaina" / "Voice" / "alarm"

    def init_alarm_files(self) -> None:
        try:
            self.alarm_file.parent.mkdir(parents=True, exist_ok=True)
            self.alarms_dir.mkdir(parents=True, exist_ok=True)

            # Copy default alarm sound from reference directory if it does not exist
            dest_path = self.alarms_dir / DEFAULT_ALARM_SOUND
            if not dest_path.exists():
                ref_dir = PROJ / "Voice" / "Elaina" / "ref"
                src_best = ref_dir / "Elaina_best.wav"
                src_ref02 = ref_dir / "ref02.wav"
                if src_best.exists():
                    shutil.copy2(src_best, dest_path)
                elif src_ref02.exists():
                    shutil.copy2(src_ref02, dest_path)
        except Exception as exc:
            print(f"[Alarms] Error copying default sound files: {exc}")

    def load_alarms_from_disk(self) -> None:
        if not self.alarm_file.exists():
            return
        try:
            data = yaml.safe_load(self.alarm_file.read_text(encoding="utf-8"))
            if not data or "alarms" not in data:
                return

            now = time.time()
            for alarm_data in data["alarms"]:
                target_time = float(alarm_data["target_time"])
                if target_time <= now:
                    continue

                self.schedule_alarm_timer(
                    alarm_id=alarm_data["id"],
                    target_time=target_time,
                    event=alarm_data["event"],
                    sound=alarm_data.get("sound", DEFAULT_ALARM_SOUND),
                )
        except Exception as exc:
            print(f"[Alarms] Error loading alarms from disk: {exc}")

    def save_alarms_to_disk(self) -> None:
        try:
            clean_alarms = [
                {
                    "id": alarm["id"],
                    "target_time": alarm["target_time"],
                    "event": alarm["event"],
                    "sound": alarm["sound"],
                }
                for alarm in self.alarms_list
            ]
            self.alarm_file.parent.mkdir(parents=True, exist_ok=True)
            self.alarm_file.write_text(
                yaml.safe_dump({"alarms": clean_alarms}, allow_unicode=True),
                encoding="utf-8",
            )
        except Exception as exc:
            print(f"[Alarms] Error saving alarms to disk: {exc}")

    def schedule_alarm_timer(
        self, alarm_id: str, target_time: float, event: str, sound: str
    ) -> None:
        msec = max(1, int((target_time - time.time()) * 1000))
        timer = QTimer(self)
        timer.setSingleShot(True)
        timer.timeout.connect(lambda: self.trigger_alarm(alarm_id, event, sound))
        timer.start(msec)

        self.alarms_list.append(
            {
                "id": alarm_id,
                "target_time": target_time,
                "event": event,
                "sound": sound,
                "timer": timer,
            }
        )

    def add_new_alarm(self, target_time: float, event: str) -> None:
        alarm_id = str(uuid.uuid4())[:8]
        sound = DEFAULT_ALARM_SOUND
        if self.companion and self.companion.runtime:
            sound = getattr(self.companion.runtime.config.companion, "alarm_sound", DEFAULT_ALARM_SOUND)

        self.schedule_alarm_timer(alarm_id, target_time, event, sound)
        self.save_alarms_to_disk()

        dt_str = datetime.fromtimestamp(target_time).strftime("%Y-%m-%d %H:%M:%S")
        if self.companion:
            self.companion._add_system(f"[提醒] 设定成功！将在 {dt_str} 提醒您去做好：【{event}】")

    def trigger_alarm(self, alarm_id: str, event_desc: str, sound_name: str) -> None:
        if self.companion is None:
            return

        sound_path = self.alarms_dir / sound_name
        fallback_path = self.alarms_dir / DEFAULT_ALARM_SOUND
        if not sound_path.exists():
            sound_path = fallback_path
        if not sound_path.exists():
            sound_path = self.alarms_dir / "ref02.wav"

        if sound_path.exists():
            self.companion.voice_engine.play_audio(str(sound_path))

        message = (
            "🔔 【时间到啦！】\n"
            f"旅行者，约定的时间到了！您刚才让我提醒您去做好：【{event_desc}】哦，不要忘记啦~"
        )
        self.companion._add_message("Elaina", message)
        self.companion._add_system(f"🔔 闹钟提醒: {event_desc}")

        if hasattr(self.companion, "l2d"):
            self.companion.l2d.play_random_motion("Tap")

        self.alarms_list = [alarm for alarm in self.alarms_list if alarm["id"] != alarm_id]
        self.save_alarms_to_disk()

    def check_and_register_reminder(self, text: str) -> str:
        match = REMINDER_PATTERN.search(text)
        if not match:
            return text

        time_expr = match.group(1).strip()
        event = match.group(2).strip()
        target_time = parse_time_expr(time_expr)
        if target_time:
            self.add_new_alarm(target_time, event)
        elif self.companion:
            self.companion._add_system(f"[提醒] 无法解析时间表达式: {time_expr}")

        return REMINDER_PATTERN.sub("", text).strip()
