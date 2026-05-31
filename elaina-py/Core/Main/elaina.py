# -*- coding: utf-8 -*-
# =============================================================================
# ⚠️  DEPRECATED — elaina-py (Python/PySide6 版本)
# 本文件所属的 Python 版本已停止维护，不再接受新功能或 Bug 修复。
# 请迁移至 Rust 重构版本：../elaina-rs
# This Python version is NO LONGER MAINTAINED. Use elaina-rs instead.
# Archived: 2026-05-31
# =============================================================================
from __future__ import annotations
import os
import sys
import threading
import queue

from PySide6.QtCore import Qt, QTimer, Signal
from PySide6.QtWidgets import (
    QApplication, QMainWindow, QGraphicsOpacityEffect,
)
from PySide6.QtGui import QColor, QPalette
import live2d.v3 as live2d
from Renderer.live2d_widget import Live2DWidget
from Engine.hardware.mic_device import MicCapture
from Service.dialogue.fast_reply import FastReplyManager
from Engine.hardware.keyboard_hook import KeyboardHookManager, VK_T

# Dynamic structured package imports from user custom directories
from Main.utils import (
    PROJ, _acquire_single_instance_lock
)
from UI.bubble_controller import BubbleController
from UI.input_bar_controller import InputBarController
from UI.relationship_controller import RelationshipController
from UI.settings_controller import SettingsController
from UI.status_controller import StatusController
from UI.tray_controller import TrayController
from UI.widgets import FloatingInputBar, FloatingToolbar, SpeechBubble
from UI.window_controller import WindowController

from Renderer.renderer import Live2DRenderer
from Engine.auditory_engine import AuditoryEngine
from Engine.dialogue_engine import DialogueEngine
from Engine.voice_engine import VoiceEngine
from Engine.vision_engine import VisionEngine
from Loader.loader import RuntimeLoader
from Loader.model_path_resolver import ModelPathResolver
from UI.widgets.alarm import AlarmScheduler
from Loader.reloader import RuntimeReloader

class ElainaCompanion(QMainWindow):
    # Signals for thread-safe UI updates
    add_system_sig = Signal(str)
    display_reply_sig = Signal(str)
    play_audio_sig = Signal(str)
    status_sig = Signal(str)
    set_send_enabled_sig = Signal(bool)
    set_vision_enabled_sig = Signal(bool)
    set_mic_checked_sig = Signal(bool)
    set_voice_checked_sig = Signal(bool)
    mood_updated_sig = Signal(str, float)
    new_lore_detected_sig = Signal(dict)
    add_message_sig = Signal(str, str)
    
    # Streaming/Interruption Signals
    zh_token_sig = Signal(str)
    ja_sentence_sig = Signal(str)
    stream_finished_sig = Signal()
    mouth_open_sig = Signal(float)
    start_reply_stream_sig = Signal(int, bool)
    fade_bubble_sig = Signal()
    start_bubble_fade_timer_sig = Signal()

    # Push-to-Talk signals (from hook thread → main thread)
    ptt_press_sig = Signal()
    ptt_release_sig = Signal()
    # Runtime loaded signal for async startup
    runtime_loaded_sig = Signal()

    def __init__(self):
        super().__init__()
        self.setWindowTitle("Elaina - イレイナ")
        self.resize(360, 460)
        self.setMinimumSize(240, 320)
        
        # Transparent Desktop Pet Flags
        self.setWindowFlags(
            Qt.WindowType.FramelessWindowHint | 
            Qt.WindowType.WindowStaysOnTopHint | 
            Qt.WindowType.Tool
        )
        self.setAttribute(Qt.WidgetAttribute.WA_TranslucentBackground, True)

        # Runtime states
        self.runtime = None
        self._early_runtime_error = None
        self._runtime_loaded = False

        # PTT state
        self.is_ptt_recording = False
        self._ptt_key_hook: KeyboardHookManager | None = None
        self._ptt_mode_active = False  # set True when mic_mode == 'ptt'

        self.voice_enabled = False

        # Memory / Mood companion state attributes
        self.current_mood = "Normal"
        self.current_intimacy = 20.0
        self.current_level_desc = "正常的毒舌吐槽、冷静旁观的旅行者"

        # Microphone states
        self.mic: MicCapture | None = None
        self.mic_active = False
        self._mic_processing = False
        self._mic_suspended_for_reply = False
        self.model_path_resolver = ModelPathResolver(PROJ)

        # UI Setup
        self._setup_ui()

        # Queues, events and thread state for real-time speech and interruption
        self.tts_queue = queue.Queue()
        self.play_queue = queue.Queue()
        self.play_stop_event = threading.Event()
        self._generation_interrupted = False
        self._stream_finished = True
        self._stream_zh_accumulated = ""
        self._stream_ja_accumulated = ""
        self._stream_zh_sent_idx = 0
        self._stream_ja_sent_in_realtime = False
        self._tts_synth_active = False
        self._playback_active = False
        self._pending_mic_resume = False

        # Runtime objects owned by the desktop pet shell.
        self.renderer = Live2DRenderer(self.l2d)
        self.auditory_engine = AuditoryEngine(self)
        self.dialogue_engine = DialogueEngine(self)
        self.vision_engine = VisionEngine(self)
        self.voice_engine = VoiceEngine(self)
        self.runtime_reloader = RuntimeReloader(self, self.model_path_resolver)

        self.toolbar.watch_btn.toggled.connect(self.vision_engine.toggle_auto_watch)
        self.toolbar.vision_btn.clicked.connect(self.vision_engine.show_capture_menu)
        self.toolbar.mic_btn.toggled.connect(self.auditory_engine.set_mic_enabled)
        self.toolbar.voice_btn.toggled.connect(self.voice_engine.set_voice_enabled)
        self.auto_watch_timer.timeout.connect(self.vision_engine.handle_auto_watch_tick)

        # Connect signals
        self.add_system_sig.connect(self._add_system)
        self.display_reply_sig.connect(self.bubble_controller.display_reply)
        self.play_audio_sig.connect(self.voice_engine.play_audio)
        self.status_sig.connect(self._update_status_pill)
        self.set_send_enabled_sig.connect(self.input_bar.send_btn.setEnabled)
        self.set_vision_enabled_sig.connect(self.toolbar.vision_btn.setEnabled)
        self.set_mic_checked_sig.connect(self.toolbar.mic_btn.setChecked)
        self.set_voice_checked_sig.connect(self.toolbar.voice_btn.setChecked)
        self.mood_updated_sig.connect(self.relationship_controller.update_mood)
        self.new_lore_detected_sig.connect(self.relationship_controller.notify_new_lore)
        self.add_message_sig.connect(self.bubble_controller.add_message)
        
        self.zh_token_sig.connect(self._on_zh_token_received)
        self.ja_sentence_sig.connect(self._on_ja_sentence_received)
        self.stream_finished_sig.connect(self._on_stream_finished)
        self.mouth_open_sig.connect(self._on_mouth_open_received)
        self.start_reply_stream_sig.connect(self.bubble_controller.start_reply_stream)
        self.fade_bubble_sig.connect(self.bubble_controller.fade_active_bubble)
        self.start_bubble_fade_timer_sig.connect(self.bubble_controller.start_fade_timer)
        self.voice_engine.start_bubble_fade_timer_sig.connect(self.bubble_controller.start_fade_timer)
        self.voice_engine.playback_started.connect(self.auditory_engine.suspend)
        self.voice_engine.playback_finished.connect(self.auditory_engine.resume)
        self.auditory_engine.system_message_emitted.connect(self._add_system)
        self.auditory_engine.status_changed.connect(self._update_status_pill)
        self.auditory_engine.mic_checked_sig.connect(self.toolbar.mic_btn.setChecked)
        self.voice_engine.system_message_emitted.connect(self._add_system)
        self.voice_engine.tts_failed_sig.connect(self.bubble_controller.start_text_fallback_timer)
        self.vision_engine.system_message_emitted.connect(self._add_system)
        self.vision_engine.reply_ready.connect(self.bubble_controller.display_reply)
        self.vision_engine.status_changed.connect(self._update_status_pill)
        self.vision_engine.send_enabled_sig.connect(self.input_bar.send_btn.setEnabled)
        self.vision_engine.vision_enabled_sig.connect(self.toolbar.vision_btn.setEnabled)
        self.voice_engine.status_changed.connect(self._update_status_pill)

        # PTT signals
        self.ptt_press_sig.connect(self.auditory_engine.handle_ptt_pressed)
        self.ptt_release_sig.connect(self.auditory_engine.handle_ptt_released)
        self.runtime_loaded_sig.connect(self._on_runtime_loaded)

        self.fast_reply_mgr = FastReplyManager(PROJ / "Models" / "Data" / "fast_replies.yaml")

        # Initialize Alarm systems
        self.alarm_scheduler = AlarmScheduler(self)
        self.alarm_scheduler.init_alarm_files()
        self.alarm_scheduler.load_alarms_from_disk()

        # Initialize Proactive Idle Chatter QTimer (3 minutes)
        self.idle_chatter_timer = QTimer(self)
        self.idle_chatter_timer.setInterval(3 * 60 * 1000)
        self.idle_chatter_timer.timeout.connect(self._trigger_idle_chatter)

        # Launch async runtime loading so the UI opens instantly
        self.loader = RuntimeLoader()
        self.loader.async_load(self._set_loaded_runtime, self._set_runtime_load_error)

        self.window_controller.start()

        # Start background workers for voice synthesis & playback pipelines
        self.voice_engine.start_workers()

        # Show instant startup bubble
        QTimer.singleShot(400, self._show_startup_bubble)

    # ---------- UI Setup ----------
    def _setup_ui(self):
        # 1. Live2D View Canvas
        initial_path = self._get_current_model_path()
        self.l2d = Live2DWidget(str(initial_path), self)
        self.l2d.setGeometry(0, 0, self.width(), self.height())

        # 2. Glassmorphic Capsule Menu
        self.toolbar = FloatingToolbar(self)
        self.toolbar_opacity = QGraphicsOpacityEffect(self.toolbar)
        self.toolbar.setGraphicsEffect(self.toolbar_opacity)
        self.toolbar_opacity.setOpacity(0.0)

        # 3. Compact capsule text input
        self.input_bar = FloatingInputBar(self)
        self.input_bar_opacity = QGraphicsOpacityEffect(self.input_bar)
        self.input_bar.setGraphicsEffect(self.input_bar_opacity)
        self.input_bar_opacity.setOpacity(0.0)
        self.input_bar.hide()
        self.input_bar_controller = InputBarController(self)

        # Connect toolbar controls
        self.toolbar.keyboard_btn.toggled.connect(self.input_bar_controller.set_visible)
        self.toolbar.settings_btn.clicked.connect(self._show_settings_menu)
        self.toolbar.exit_btn.clicked.connect(self._exit_app)
        
        # Connect text send
        self.input_bar.input_entry.returnPressed.connect(self._on_send)
        self.input_bar.send_btn.clicked.connect(self._on_send)

        # 4. Comics speech bubbles
        self.bubble_controller = BubbleController(self)
        self.relationship_controller = RelationshipController(self)
        self.settings_controller = SettingsController(self)
        self.status_controller = StatusController(self)

        # 5. Auto watch timer (proactive observation)
        self.auto_watch_timer = QTimer(self)
        self.auto_watch_timer.setInterval(5 * 60 * 1000)  # 5 minutes

        # 6. System Tray Setup
        self.tray_controller = TrayController(self)
        self.tray = self.tray_controller.tray
        self.tray_mic_action = self.tray_controller.mic_action
        self.tray_voice_action = self.tray_controller.voice_action
        self.tray_watch_action = self.tray_controller.watch_action
        self.window_controller = WindowController(self)

    def resizeEvent(self, event):
        super().resizeEvent(event)
        if not hasattr(self, "window_controller"):
            return
        self.window_controller.layout_widgets()

    def _track_mouse_globally(self):
        self.window_controller.track_mouse_globally()

    def enterEvent(self, event):
        self.idle_chatter_timer.start()
        self.window_controller.enter_event(event)

    def leaveEvent(self, event):
        self.idle_chatter_timer.start()
        self.window_controller.leave_event(event)

    def _fade_out_toolbar(self):
        self.window_controller.fade_out_toolbar()

    def _trigger_hover_greeting(self):
        self.window_controller.trigger_hover_greeting()

    def _trigger_long_hover_greeting(self):
        self.window_controller.trigger_long_hover_greeting()

    # ---------- Runtime Setup ----------
    def _get_current_model_path(self):
        return self.model_path_resolver.resolve(self.runtime)

    def _set_loaded_runtime(self, runtime) -> None:
        self.runtime = runtime
        self._runtime_loaded = True
        self._early_runtime_error = None
        self.runtime_loaded_sig.emit()

    def _set_runtime_load_error(self, error: Exception) -> None:
        self._early_runtime_error = error
        self._runtime_loaded = False
        self.runtime_loaded_sig.emit()

    def _on_runtime_loaded(self):
        """Called on the main thread after async runtime loading completes."""
        if self._early_runtime_error:
            self._update_status_pill("error")
            self._add_system(f"[错误] 无法连接推理服务: {self._early_runtime_error}")
            return

        try:
            self._update_status_pill("ready")
            self.voice_enabled = False  # Starts off, toggled on demand
            
            # Start proactive idle chatter timer
            self.idle_chatter_timer.start()

            # Check if PTT mode is requested
            mic_mode = getattr(self.runtime.config.companion, "mic_mode", "")
            if mic_mode == "ptt":
                self.auditory_engine.start_ptt_mode()

            # Pre-warm local ASR model in background thread
            def pre_warm_asr():
                try:
                    if self.runtime and self.runtime.task_router and self.runtime.task_router.asr:
                        self.runtime.task_router.asr._load_model()
                        print("[ASR Pre-warm] Local ASR model pre-warmed successfully!")
                except Exception as e:
                    print(f"[ASR Pre-warm] Failed to pre-warm ASR model: {e}")
            threading.Thread(target=pre_warm_asr, daemon=True).start()

            self._show_welcome()
        except Exception as e:
            self._update_status_pill("error")
            self._add_system(f"[错误] 无法重载推理服务: {e}")

    # ---------- Alarm & Reminder Engine ----------
    def _check_and_register_reminder(self, text: str) -> str:
        return self.alarm_scheduler.check_and_register_reminder(text)

    def _show_startup_bubble(self):
        """Show a warm startup placeholder while runtime loads in the background."""
        if not self._runtime_loaded:
            self.bubble_controller.add_elaina("伊蕾娜正在整理魔导书与行李中，请稍等片刻哦...✨")

    def _show_welcome(self):
        import random
        
        # Dynamic Paradigm Generator
        hairs = ["灰色长发", "微风拂过的灰色秀发", "宛如丝绸般的灰发"]
        hairs_ja = ["灰色の長い髪", "風になびく美しい灰色の髪", "シルクのような灰色の髪"]
        actions = [
            {"zh": "乘着扫帚飞翔在晴空之中", "ja": "箒に乗って青空を飞んでいる"},
            {"zh": "漫步在充满异国情调的古老街道上", "ja": "異国情緒あふれる古い街並みを歩いている"},
            {"zh": "坐在安静的书屋角落静静看书", "ja": "静かな書斎の片隅で本を読んでいる"}
        ]
        qualities = [
            {"zh": "美貌绝伦、连盛开的百花见了都自惭形秽", "ja": "息をのむほど美しく、咲き誇る百花さえも羨む"},
            {"zh": "才华横溢且气质高雅", "ja": "才能に溢れ、非常にエレガント"},
            {"zh": "聪明伶俐且举世无双", "ja": "聡明で、この世に二つとない"}
        ]

        hair_idx = random.randint(0, len(hairs) - 1)
        action_idx = random.randint(0, len(actions) - 1)
        quality_idx = random.randint(0, len(qualities) - 1)

        dynamic_opening = {
            "zh": f"在某个地方有一位旅人。她有着{hairs[hair_idx]}，此时正{actions[action_idx]['zh']}。这位{qualities[quality_idx]['zh']}的魔女，究竟是谁呢？——没错，就是我。✨",
            "ja": f"あるところに一人の旅人がいました。{hairs_ja[hair_idx]}で、ちょうど{actions[action_idx]['ja']}ところです。この{qualities[quality_idx]['ja']}魔女は、いったい誰でしょうか？——そう、私です。"
        }

        static_openings = [
            {
                "zh": "在那个和平国洛贝塔里，有一位14岁就通过了魔术考试、成为史上最年轻见习魔女的少女。这位才华横溢、前途无量的美少女，究竟会是谁呢？——没错，就是本小姐！✨",
                "ja": "平和国ロベッタに、14歳で魔術試験に合格した、史上最年少の見習い魔女がいます。そう、いったい誰でしょうか？——そう、私です！"
            },
            {
                "zh": "戴着这枚彰显魔女身份的胸针，披着一头灰色秀发，其美貌与才能散发的光芒，连太阳见了都不由眯起眼睛的美女，究竟是谁呢？——没错，就是我。✨",
                "ja": "この魔女の証であるブローチを付け、灰色の長い髪をなびかせ、その美貌と才能の輝きに太陽も目を細める美女は、いったい誰でしょうか？——そう、私です。"
            },
            {
                "zh": "这位不输给色彩斑斓的鲜花，美得如花般绽放的人是谁呢？——没错，就是我。✨",
                "ja": "色とりどりの花に負けないほど、花のように美しく咲いているこの人は誰でしょうか？——そう、私です。"
            },
            {
                "zh": "有一位魔女飞在草原之上，魔女一副兴奋喜阅的模样，下一个国家会是什么样子，下一个遇见的人会是什么样子？她满心期待，这位旅行者究竟是谁呢？——没错，就是我。✨",
                "ja": "草原の上を飛んでいる魔女がいます。魔女はわくわくした様子で、次の国はどんなだろう、次の出会いはどんな人だろうと期待に胸を膨らませています。この旅人はいったい誰でしょうか？——そう、私なのでした。"
            },
            {
                "zh": "有一位魔女坐着扫帚飞在空中，灰色头发在风中飘逸。这位像洋娃娃一般漂亮又可爱，连夏天的当空烈日见了都会放出更炙热光芒的美女，究竟是谁呢？——没错，就是我。✨",
                "ja": "箒に乗って空を飛んでいる魔女がいます。灰色の髪が風になびいています。この人形のように可愛らしく、夏の真っ昼間の太陽さえもさらに熱く燃え上がらせる美女は、いったい誰でしょうか？——そう、私です。"
            },
            {
                "zh": "这个在钟表之乡洛施托夫广场上的，贫穷、饥饿、泫然若泣、美丽虚幻的女子是谁？没错，就是我。难受的是，这个人就是我。😢",
                "ja": "時計の郷ロシュトフの広場にいる、貧しく、飢え、泣きそうで、美しく儚い女性は誰？そう、私です。つらいことに、この人こそ私です。"
            },
            {
                "zh": "那么，请答题——漫步在清澈蓝天之下，如果有人在一旁，定会被吸引住目光，有着闭花羞月般美貌的魔女，究竟是谁呢？那就是身在旅途，编制着我和我们的故事《魔女之旅》的人——没错，就是我。✨",
                "ja": "さて、問題です——澄み渡る青空の下を歩いている、もし誰かがそばにいれば必ず目を奪われる、花も恥じらう美貌の魔女は、いったい誰でしょうか？それは旅をし、私と私たちの物語『魔女の旅々』を紡いでいる人——そう、私です。"
            }
        ]

        chosen = dynamic_opening if random.random() < 0.5 else random.choice(static_openings)
        self.bubble_controller.add_elaina(chosen["zh"])
        has_voice = self.voice_enabled and self.toolbar.voice_btn.isChecked()
        if has_voice:
            self.voice_engine.interrupt_for_standalone_response()
            self.tts_queue.put(chosen["ja"])

    def _trigger_idle_chatter(self) -> None:
        # Restart timer to maintain quiet intervals
        self.idle_chatter_timer.start()

        if not self.runtime:
            return
        if self.voice_engine.is_pipeline_busy():
            return
        if self.input_bar.isVisible():
            return
        if self.window_controller.is_dragging:
            return

        import random
        intimacy = self.current_intimacy
        
        if intimacy <= 15.0:
            pool = [
                ("idle_cold_1", "有什么事吗？如果没有重要的事情，我想安静地看会儿书。", "何か用ですか？特に用事がないなら、静かに本を読みたいのですが。"),
                ("idle_cold_2", "旅行者，魔女的时间可是很宝贵的，请不要无端打扰我哦。", "旅人さん、魔女の時間はとても貴重なのです。理由なく邪魔しないでくださいね。"),
                ("idle_cold_3", "呼……虽然保持礼貌是基本，但我现在并没有闲聊的兴致呢。", "ふぅ……礼儀を保つのは基本ですが、今は雑談する気分ではないのです。")
            ]
        elif intimacy <= 50.0:
            pool = [
                ("idle_normal_1", "哎呀，你一直盯着我，是因为被这位世界第一的美丽魔女迷住了吗？", "おや、ずっと私を見つめているのは、世界一美しいこの魔女に見とれてしまったからですか？"),
                ("idle_normal_2", "旅行者，如果总是发呆的话，可是会被落下的哦？快动起来吧。", "旅人さん、ぼーっとしてばかりいると、置いていってしまいますよ？早く動きましょう。"),
                ("idle_normal_3", "哼哼，又在偷懒了。真是拿你没办法呢。", "ふふ、またサボっているのですね。本当に仕方がない人です。")
            ]
        elif intimacy <= 85.0:
            pool = [
                ("idle_friendly_1", "累了吗？喏，这是我刚泡的茶，分你一杯好了。可要好好感谢我哦？", "疲れましたか？ほら、淹れたてのお茶です、一杯分けてあげます。ちゃんと私に感謝してくださいね？"),
                ("idle_friendly_2", "有你在身边旅行，旅途似乎变得更有趣了一些呢……咳，我只是随便说说而已！", "あなたと一緒に旅をしていると、旅が少し楽しくなった気がします……コホン、ただの独り言ですよ！"),
                ("idle_friendly_3", "如果你遇到了什么烦恼，尽管和我说吧。毕竟我可是超级优秀的魔女嘛。", "何か悩みごとがあるなら、遠慮なく言ってください。何と言っても、私は最高に优秀な魔女ですから。")
            ]
        else:
            pool = [
                ("idle_sweet_1", "能这样静静地待在你的身边，对我而言就是最幸福的时间了。", "こうして静かにあなたのそばにいられることが、私にとって一番幸せな時間です。"),
                ("idle_sweet_2", "未来的旅途，我也想一直和你一起走下去。可不能把我一个人丢下哦？", "これからの旅路も、ずっとあなたと一緒に歩んでいきたいです。私を一人にしてはいけませんよ？"),
                ("idle_sweet_3", "最喜欢你了，旅行者……诶？听到了吗？哼，听到了也不准笑话我！", "大好きですよ、旅人さん……え？聞こえましたか？ふん、聞こえてもからかわないでください！")
            ]

        key, zh, ja = random.choice(pool)
        
        has_voice = self.voice_enabled and self.toolbar.voice_btn.isChecked()
        self.bubble_controller.display_reply(zh, auto_fade=not has_voice, is_interaction=True)
        self.l2d.play_random_motion("Tap" if random.random() < 0.5 else "Flick")
        
        if has_voice:
            # Prevent overlapping active voices, clean interrupt and queue
            self.voice_engine.interrupt_for_standalone_response()
            provider = self.runtime.task_router.tts.active_provider if self.runtime else "gpt-sovits"
            p_dir = "gpt-sovits"
            if "style-bert-vits" in provider or "style_bert_vits" in provider:
                p_dir = "style-bert-vits2"
            elif "cosyvoice" in provider:
                p_dir = "cosyvoice"
            elif "aliyun" in provider:
                p_dir = "aliyun"
            local_wav_path = PROJ / "Voice" / "Elaina" / "interactive" / p_dir / f"{key}.wav"
            if local_wav_path.exists():
                self.play_audio_sig.emit(str(local_wav_path))
            else:
                self.tts_queue.put(ja)

    # ---------- Context Menu & Toggles ----------
    def _show_settings_menu(self):
        self.settings_controller.show_menu()

    def _on_settings_saved(self):
        self.runtime_reloader.apply_settings_saved()

    def _update_status_pill(self, status: str):
        self.status_controller.update_status_pill(status)

    def _add_system(self, text: str):
        self.status_controller.add_system(text)

    def _add_message(self, who: str, text: str):
        self.add_message_sig.emit(who, text)

    # ---------- Actions ----------
    def _on_send(self):
        self.idle_chatter_timer.start()
        self.dialogue_engine.handle_text_input()

    def _hover_reaction_allowed(self) -> bool:
        # 1. Do not allow reactions if the conversation/audio pipeline is busy
        if self.voice_engine.is_pipeline_busy():
            return False
        # 2. Do not allow reactions if speech bubbles are currently displayed (active reading)
        if self.elaina_bubble.isVisible() or self.user_bubble.isVisible():
            return False
        # 3. Do not allow reactions if the text input panel is open
        if self.input_bar.isVisible():
            return False
        return True

    def _on_zh_token_received(self, token: str):
        self.idle_chatter_timer.start()
        self._stream_zh_accumulated += token
        self.bubble_controller.update_elaina_stream(self._stream_zh_accumulated)

    def _on_ja_sentence_received(self, sentence: str):
        self._stream_ja_accumulated += sentence
        has_voice = self.voice_enabled and self.toolbar.voice_btn.isChecked()
        if has_voice:
            self._stream_ja_sent_in_realtime = True
            self.tts_queue.put(sentence)

    def _on_stream_finished(self):
        self._stream_finished = True
        zh_clean = self._check_and_register_reminder(self._stream_zh_accumulated).strip()

        has_voice = self.voice_enabled and self.toolbar.voice_btn.isChecked()
        # Keep the existing streaming bubble instead of archiving it and creating
        # a second full-size bubble. That avoids duplicate overlays and stale
        # empty space after the stream completes.
        if zh_clean:
            self.bubble_controller.finish_elaina_stream(zh_clean, auto_fade=not has_voice)
            self.l2d.play_random_motion("Idle")
            if has_voice and not getattr(self, "_stream_ja_sent_in_realtime", False):
                tts_text = self._stream_ja_accumulated.strip() or zh_clean
                if tts_text:
                    self.voice_engine._drain_queue(self.tts_queue)
                    self.tts_queue.put(tts_text)
        else:
            self.bubble_controller.fade_active_bubble()
        self.set_send_enabled_sig.emit(True)
        self.auditory_engine.maybe_resume_after_reply()
    def _on_mouth_open_received(self, value: float):
        if hasattr(self, "l2d") and self.l2d:
            self.l2d.set_mouth_open(value)

    def mousePressEvent(self, event):
        self.idle_chatter_timer.start()
        self.window_controller.mouse_press_event(event)

    def mouseMoveEvent(self, event):
        self.idle_chatter_timer.start()
        self.window_controller.mouse_move_event(event)

    def mouseReleaseEvent(self, event):
        self.idle_chatter_timer.start()
        self.window_controller.mouse_release_event(event)

    def moveEvent(self, event):
        super().moveEvent(event)
        self.bubble_controller.move_with_companion()

    def _exit_app(self):
        self.close()

    def closeEvent(self, event):
        self.tray.hide()
        self.auditory_engine.stop_ptt_mode()
        self.auditory_engine.stop_mic()
        self.voice_engine.stop_local_tts_process()
        self.bubble_controller.close_all()
        live2d.dispose()
        event.accept()
        import os
        os._exit(0)

    @property
    def bubble(self) -> SpeechBubble:
        return self.bubble_controller.elaina_bubble

    @property
    def user_bubble(self) -> SpeechBubble:
        return self.bubble_controller.user_bubble

    @property
    def elaina_bubble(self) -> SpeechBubble:
        return self.bubble_controller.elaina_bubble

def main():
    if not _acquire_single_instance_lock():
        sys.exit(0)

    try:
        app = QApplication(sys.argv)
        
        # Dynamically load the font without requiring system installation
        from PySide6.QtGui import QFontDatabase
        font_path = PROJ / "Models" / "Data" / "Fonts" / "LXGWWenKai-Regular.ttf"
        if font_path.exists():
            font_id = QFontDatabase.addApplicationFont(str(font_path))
            if font_id == -1:
                print(f"[Warning] Failed to load font: {font_path}")
        
        # Transparent background application palette
        p = app.palette()
        p.setColor(QPalette.ColorRole.Window, QColor(0, 0, 0, 0))
        app.setPalette(p)

        win = ElainaCompanion()
        win.show()
        app.exec()
    finally:
        live2d.dispose()

if __name__ == "__main__":
    main()
