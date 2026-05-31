# -*- coding: utf-8 -*-
from __future__ import annotations

import random
import time

from PySide6.QtCore import QEasingCurve, QPropertyAnimation, QTimer, Qt
from PySide6.QtGui import QCursor

from Main.utils import PROJ


class WindowController:
    """Owns shell-level window layout, hover affordances, and drag inertia."""

    def __init__(self, companion) -> None:
        self.companion = companion
        self.last_hover_reaction = 0.0
        self.drag_tilt_x = 0.0
        self.drag_tilt_y = 0.0
        self.drag_vel_x = 0.0
        self.drag_vel_y = 0.0
        self.is_dragging = False
        self.last_drag_time = 0.0

        self.eye_timer = QTimer(companion)
        self.eye_timer.setInterval(16)
        self.eye_timer.timeout.connect(self.track_mouse_globally)

        self.leave_timer = QTimer(companion)
        self.leave_timer.setSingleShot(True)
        self.leave_timer.timeout.connect(self.fade_out_toolbar)

        self.long_hover_timer = QTimer(companion)
        self.long_hover_timer.setSingleShot(True)
        self.long_hover_timer.timeout.connect(self.trigger_long_hover_greeting)

        self.anim_in = None
        self.anim_out = None
        self.anim_ib_in = None
        self.anim_ib_out = None

    def start(self) -> None:
        self.eye_timer.start()

    def layout_widgets(self) -> None:
        c = self.companion
        c.l2d.setGeometry(0, 0, c.width(), c.height())

        tb_w = min(320, c.width() - 20)
        tb_h = 42
        c.toolbar.setGeometry((c.width() - tb_w) // 2, c.height() - tb_h - 15, tb_w, tb_h)

        if c.input_bar.isVisible():
            ib_w = min(320, c.width() - 20)
            ib_h = 36
            c.input_bar.setGeometry(
                (c.width() - ib_w) // 2,
                c.height() - tb_h - ib_h - 25,
                ib_w,
                ib_h,
            )

        sb_w = min(280, c.width() - 40)
        c.system_banner.setGeometry((c.width() - sb_w) // 2, 10, sb_w, 28)
        c.toolbar.raise_()

    def track_mouse_globally(self) -> None:
        c = self.companion
        if not c.l2d:
            return

        # Track global mouse cursor relative to character window center
        cursor_pos = QCursor.pos()
        win_center = c.geometry().center()

        dx = cursor_pos.x() - win_center.x()
        dy = cursor_pos.y() - win_center.y()

        # Smoothly track cursor within a 500px radius
        target_tilt_x = (dx / 500.0) * 30.0
        target_tilt_y = (dy / 500.0) * 30.0
        target_tilt_x = max(-30.0, min(30.0, target_tilt_x))
        target_tilt_y = max(-30.0, min(30.0, target_tilt_y))

        # Smooth lag follow using lerp at 60fps
        self.drag_tilt_x += (target_tilt_x - self.drag_tilt_x) * 0.1
        self.drag_tilt_y += (target_tilt_y - self.drag_tilt_y) * 0.1

        if hasattr(c.l2d, "apply_physics_sway"):
            c.l2d.apply_physics_sway(self.drag_tilt_x, self.drag_tilt_y)

    def enter_event(self, event) -> None:
        c = self.companion
        self.leave_timer.stop()

        self._fade_toolbar_in()
        self._fade_input_in_if_enabled()

        if not c._hover_reaction_allowed():
            return

        self.long_hover_timer.start(5000)

        current_time = time.time()
        if current_time - self.last_hover_reaction > 15.0:
            self.last_hover_reaction = current_time
            self.trigger_hover_greeting()

    def leave_event(self, event) -> None:
        self.long_hover_timer.stop()
        self.leave_timer.start(1200)

    def fade_out_toolbar(self) -> None:
        c = self.companion
        is_focused = c.input_bar.input_entry.hasFocus()
        has_text = bool(c.input_bar.input_entry.text().strip())

        cursor_local = c.mapFromGlobal(QCursor.pos())
        is_under_toolbar = c.toolbar.geometry().contains(cursor_local)
        is_under_input = c.input_bar.geometry().contains(cursor_local)

        if is_focused or has_text or is_under_toolbar or is_under_input:
            self.leave_timer.start(1200)
            return

        self.anim_out = QPropertyAnimation(c.toolbar_opacity, b"opacity")
        self.anim_out.setDuration(350)
        self.anim_out.setStartValue(c.toolbar_opacity.opacity())
        self.anim_out.setEndValue(0.0)
        self.anim_out.setEasingCurve(QEasingCurve.InCubic)
        self.anim_out.start()

        if c.input_bar.isVisible():
            self.anim_ib_out = QPropertyAnimation(c.input_bar_opacity, b"opacity")
            self.anim_ib_out.setDuration(350)
            self.anim_ib_out.setStartValue(c.input_bar_opacity.opacity())
            self.anim_ib_out.setEndValue(0.0)
            self.anim_ib_out.setEasingCurve(QEasingCurve.InCubic)
            self.anim_ib_out.finished.connect(c.input_bar.hide)
            self.anim_ib_out.start()

    def trigger_hover_greeting(self) -> None:
        c = self.companion
        if not c._hover_reaction_allowed():
            return

        reactions = [
            ("有什么事吗？", "何かご用ですか？"),
            ("嘿~", "えいっ~"),
            ("哼哼，盯着我做什么呢？", "ふふ、私を見つめてどうするんですか？"),
            ("我很可爱吧？", "私、可愛いですか？"),
            ("旅行者？", "旅人さん？"),
        ]
        zh, ja = random.choice(reactions)
        
        has_voice = c.voice_enabled and c.toolbar.voice_btn.isChecked()
        c.bubble_controller.display_reply(zh, auto_fade=not has_voice, is_interaction=True)
        c.l2d.play_random_motion("Flick" if random.random() < 0.5 else "Tap")

        provider = c.runtime.task_router.tts.active_provider if c.runtime else "gpt-sovits"
        p_dir = "gpt-sovits"
        if "style-bert-vits" in provider or "style_bert_vits" in provider:
            p_dir = "style-bert-vits2"
        elif "cosyvoice" in provider:
            p_dir = "cosyvoice"
        elif "aliyun" in provider:
            p_dir = "aliyun"
        ref_filename = f"hover_{reactions.index((zh, ja)) + 1}.wav"
        local_wav_path = PROJ / "Voice" / "Elaina" / "interactive" / p_dir / ref_filename

        if has_voice:
            c.voice_engine.interrupt_for_standalone_response()
            if local_wav_path.exists():
                c.play_audio_sig.emit(str(local_wav_path))
            else:
                c.tts_queue.put(ja)

    def trigger_long_hover_greeting(self) -> None:
        c = self.companion
        if not c._hover_reaction_allowed():
            return

        hover_greetings = [
            (
                "你一直把鼠标放在我身上，是想要引起我的注意，还是在做某种魔女研究呢？……哼哼，如果是后者，可是要收费的哦？",
                "ずっとマウスを私の上に置いているなんて、私の気を引きたいのですか、それとも何か魔女的研究ですか？……ふふ、後者なら、有料ですよ？",
                "long_hover_1.wav",
            ),
            (
                "哎呀，这么近距离地看着我，旅行者是迷路了，还是被这位世界第一优秀的魔女吸引了呢？",
                "おや、こんなに近くで私を見つめるなんて、旅人さんは迷子になったのですか、それとも世界一優秀なこの魔女に魅了されたのですか？",
                "long_hover_2.wav",
            ),
            (
                "手放在人家身上……好痒哦。好啦，别闹啦，快去工作吧。",
                "手を私の上に置くなんて……くすぐったいですよ。もう、いたずらはやめて、早く仕事をしてください。",
                "long_hover_3.wav",
            ),
        ]

        zh, ja, wav_filename = random.choice(hover_greetings)
        
        has_voice = c.voice_enabled and c.toolbar.voice_btn.isChecked()
        c.bubble_controller.display_reply(zh, auto_fade=not has_voice, is_interaction=True)
        c.l2d.play_random_motion("Tap" if random.random() < 0.5 else "Flick")

        provider = c.runtime.task_router.tts.active_provider if c.runtime else "gpt-sovits"
        p_dir = "gpt-sovits"
        if "style-bert-vits" in provider or "style_bert_vits" in provider:
            p_dir = "style-bert-vits2"
        elif "cosyvoice" in provider:
            p_dir = "cosyvoice"
        elif "aliyun" in provider:
            p_dir = "aliyun"
        local_wav_path = PROJ / "Voice" / "Elaina" / "interactive" / p_dir / wav_filename
        if has_voice:
            c.voice_engine.interrupt_for_standalone_response()
            if local_wav_path.exists():
                c.play_audio_sig.emit(str(local_wav_path))
            else:
                c.tts_queue.put(ja)

    def mouse_press_event(self, event) -> None:
        c = self.companion
        if event.button() == Qt.LeftButton:
            c.drag_position = event.globalPosition().toPoint() - c.frameGeometry().topLeft()
            self.last_drag_pos = event.globalPosition().toPoint()
            self.is_dragging = True
            self.last_drag_time = time.time()
            self.press_pos = event.position()
            event.accept()

    def mouse_move_event(self, event) -> None:
        c = self.companion
        if event.buttons() == Qt.LeftButton and hasattr(c, "drag_position"):
            curr_pos = event.globalPosition().toPoint()
            curr_time = time.time()
            dt = curr_time - self.last_drag_time
            if dt > 0:
                dx = curr_pos.x() - self.last_drag_pos.x()
                dy = curr_pos.y() - self.last_drag_pos.y()
                self.drag_vel_x += dx * 0.4
                self.drag_vel_y += dy * 0.4
            self.last_drag_pos = curr_pos
            self.last_drag_time = curr_time

            c.move(curr_pos - c.drag_position)
            event.accept()

    def mouse_release_event(self, event) -> None:
        c = self.companion
        if event.button() == Qt.LeftButton:
            self.is_dragging = False
            
            # Check click vs drag: if mouse moved less than 5 pixels
            if hasattr(self, "press_pos") and (event.position() - self.press_pos).manhattanLength() < 5:
                pos = event.position()
                hit_part = None
                
                if getattr(c.l2d, "_is_psd_mode", False):
                    hit_part = c.l2d.hit_test(pos.x(), pos.y())
                else:
                    # Fallback vertical coordinate-based hit test for standard Live2D:
                    # Top 35% is head/face, 35%-65% is chest/torso, otherwise other parts
                    pos_y_ratio = pos.y() / c.height()
                    if pos_y_ratio < 0.35:
                        hit_part = "face"
                    elif 0.35 <= pos_y_ratio < 0.65:
                        hit_part = "topwear"
                    else:
                        hit_part = "other"
                
                if hit_part:
                    self.handle_part_click(hit_part)
                    
            event.accept()

    def handle_part_click(self, part_name: str) -> None:
        c = self.companion
        
        # Stop any active voice/LLM response
        c.voice_engine.interrupt_for_standalone_response()
        
        part_name_lower = part_name.lower().strip()
        
        # Define areas
        head_parts = {"face", "eyebrow", "eyelash", "irides", "eyewhite", "eyewear", "ears", "nose", "mouth", "front hair", "back hair", "fronthair", "backhair"}
        chest_parts = {"topwear", "neck", "objects"}
        
        intimacy = c.current_intimacy
        
        if intimacy <= 15.0:
            headpat_dialogues = [
                ("headpat_cold_1", "……请不要随便乱碰我的头发，这很不礼貌。", "……私の髪に勝手に触らないください、失礼ですよ。"),
                ("headpat_cold_2", "请注意保持社交距离，旅行者。", "ソーシャルディスタンス保持に気をつけてください、旅人さん。")
            ]
            badge_dialogues = [
                ("badge_cold_1", "你在摸哪里？请自重，否则我真的要使用魔法了哦？", "どこを触っているのですか？自重してください。さもなければ魔法でお仕置きしますよ。"),
                ("badge_cold_2", "请不要碰人家的胸针。这非常失礼。", "私のブローチに触らないでください。大変失礼ですよ。")
            ]
            default_dialogues = [
                ("click_cold_1", "请不要做出这般越界的举动，好吗？", "このような境界線を越える行為はやめていただけますか？")
            ]
        elif intimacy <= 50.0:
            headpat_dialogues = [
                ("headpat_normal_1", "哎呀，摸人家的头什么的……不要把我当小孩子啦！虽然……其实也不讨厌就是了。", "あ、頭を撫でるなんて……子供扱いしないでください！まあ……嫌いではないですけど。"),
                ("headpat_normal_2", "既然你这么喜欢摸我的头，那我就勉为人难地让你多摸一下好了。不过，只限今天哦？", "そんなに私の頭を撫でたいなら、仕方なくもう少し撫でさせてあげます。でも、今日限制ですよ？"),
                ("headpat_normal_3", "呜……头发都被你弄乱了啦。魔女的发型可是很珍贵的！", "うぅ……髪がボサボサになっちゃいましたよ。魔女のヘアスタイルはとても貴重なんですから！")
            ]
            badge_dialogues = [
                ("badge_normal_1", "呀！你在摸哪里啊？这个可是象征着魔女身份的胸针，可不是什么玩具！", "きゃっ！どこを触っているんですか？これは魔女的証たるブローチで、おもちゃじゃないですよ！"),
                ("badge_normal_2", "别、别碰那个徽章！这可是非常重要的东西……再乱碰的话，我真的要用魔法惩罚你了哦？", "そ、そのブローチに触らないでください！これはとても大切なもので……これ以上悪戯するなら、本当に魔法でお仕置きしますよ？"),
                ("badge_normal_3", "盯着人家的胸针看，还随随便便动手……旅行者，你是不是有点太失礼了？", "人のブローチをじっと見つめて、挙句の果てに勝手に触るなんて……旅人さん、少し失礼すぎませんか？")
            ]
            default_dialogues = [
                ("click_normal_1", "哎呀，别闹啦，快去工作吧。", "もう、いたずらはやめて、早く仕事をしてください。")
            ]
        elif intimacy <= 85.0:
            headpat_dialogues = [
                ("headpat_friendly_1", "既然你这么喜欢摸我的头，那我就勉为其难地让你多摸一下好了。不过，只限今天哦？", "そんなに私の頭を撫でたいなら、仕方なくもう少し撫でさせてあげます。でも、今日だけですよ？"),
                ("headpat_friendly_2", "手掌暖烘烘的……真是的，别一直像对待小宠物一样摸我啦，会害羞的。", "手のひらが暖かいですね……もう、ペットみたいに撫でないでください、照れるじゃないですか。")
            ]
            badge_dialogues = [
                ("badge_friendly_1", "真是的，总喜欢戳人家的胸口徽章……你就这么对魔女的秘密感兴趣吗？", "もう、いつも私の胸元のブローチをいじるなんて……そんなに魔女的秘密に興味があるのですか？"),
                ("badge_friendly_2", "别一直戳那里啦，心跳都会变快的……好啦，听话，快去工作吧。", "そこを触らないでください、鼓動が早くなってしまいます……ほら、良い子ですから、早く仕事をしてください。")
            ]
            default_dialogues = [
                ("click_friendly_1", "好啦好啦，我知道啦，等会儿再陪你玩嘛。", "はいはい、わかりましたから、後で遊んであげますよ。")
            ]
        else:
            headpat_dialogues = [
                ("headpat_sweet_1", "最喜欢被你摸头了，感觉所有的烦恼都被你的温柔治愈了呢。再多摸一会儿嘛……", "あなたに頭を撫えられるのが一番好きです、悩みが全部癒やされる気がします。もうちょっと撫でてください……"),
                ("headpat_sweet_2", "嗯……好舒服。只要在你身边，我就能做回最真实的自己呢。", "ん……気持ちいいです。あなたのそばにいれば、本当の自分に戻れる気がします。")
            ]
            badge_dialogues = [
                ("badge_sweet_1", "手放在这里，能感受到我的心跳吗？因为它全都是因为你而在跳动哦……", "手をここに置いて、私の鼓動が感じられますか？これは全部あなたのために動いているんですよ……"),
                ("badge_sweet_2", "你温暖的体温隔着衣服传过来了呢……嘿嘿，只要你想，随时都可以碰哦。", "あなたの暖かい体温が服越しに伝わってきますね……へへ、あなたが望むなら、いつでもいいですよ。")
            ]
            default_dialogues = [
                ("click_sweet_1", "能有你陪着，我真的是世界上最幸福的魔女啦。", "あなたに寄り添ってもらえるなんて、私は本当に世界一幸せな魔女です。")
            ]
            
        if any(hp in part_name_lower for hp in head_parts):
            key, zh, ja = random.choice(headpat_dialogues)
            motion = "Tap"
        elif any(cp in part_name_lower for cp in chest_parts):
            key, zh, ja = random.choice(badge_dialogues)
            motion = "Flick"
        else:
            key, zh, ja = random.choice(default_dialogues)
            motion = "Idle"
            
        has_voice = c.voice_enabled and c.toolbar.voice_btn.isChecked()
        c.bubble_controller.display_reply(zh, auto_fade=not has_voice, is_interaction=True)
        c.l2d.play_random_motion(motion)
        
        if has_voice:
            # Check local WAV path first for ultra-fast zero-latency playback
            provider = c.runtime.task_router.tts.active_provider if c.runtime else "gpt-sovits"
            p_dir = "gpt-sovits"
            if "style-bert-vits" in provider or "style_bert_vits" in provider:
                p_dir = "style-bert-vits2"
            elif "cosyvoice" in provider:
                p_dir = "cosyvoice"
            elif "aliyun" in provider:
                p_dir = "aliyun"
            local_wav_path = PROJ / "Voice" / "Elaina" / "interactive" / p_dir / f"{key}.wav"
            if local_wav_path.exists():
                c.play_audio_sig.emit(str(local_wav_path))
            else:
                c.tts_queue.put(ja)

    def _fade_toolbar_in(self) -> None:
        c = self.companion
        self.anim_in = QPropertyAnimation(c.toolbar_opacity, b"opacity")
        self.anim_in.setDuration(250)
        self.anim_in.setStartValue(c.toolbar_opacity.opacity())
        self.anim_in.setEndValue(1.0)
        self.anim_in.setEasingCurve(QEasingCurve.OutCubic)
        self.anim_in.start()

    def _fade_input_in_if_enabled(self) -> None:
        c = self.companion
        if not c.toolbar.keyboard_btn.isChecked():
            return

        c.input_bar.show()
        self.anim_ib_in = QPropertyAnimation(c.input_bar_opacity, b"opacity")
        self.anim_ib_in.setDuration(250)
        self.anim_ib_in.setStartValue(c.input_bar_opacity.opacity())
        self.anim_ib_in.setEndValue(1.0)
        self.anim_ib_in.setEasingCurve(QEasingCurve.OutCubic)
        self.anim_ib_in.start()
