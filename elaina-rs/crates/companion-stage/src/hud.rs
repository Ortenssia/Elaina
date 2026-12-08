//! Pure-Rust state, responsive layout geometry, hit-testing, IME text buffer,
//! and interaction model for the zero-WebView2 *Wandering Witch* native HUD.
//! Replicates the approved React companion design (`SpeechBubble`, `StarBroochArc`,
//! `HeaderBadges`, `ChatPanel`, integrated `WindowControls`, and draggable brooch).

#[derive(Debug, Clone, Copy, Default)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RectF {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn contains(self, px: f32, py: f32) -> bool {
        self.w > 0.0
            && self.h > 0.0
            && px >= self.x
            && px <= self.x + self.w
            && py >= self.y
            && py <= self.y + self.h
    }

    pub fn inset(self, d: f32) -> Self {
        Self {
            x: self.x + d,
            y: self.y + d,
            w: (self.w - 2.0 * d).max(0.0),
            h: (self.h - 2.0 * d).max(0.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BroochSide {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HudHit {
    None,
    Brooch,
    Bridge,
    FolioBg,
    FolioMic,
    FolioChat,
    FolioHandbook,
    FolioTheater,
    FolioDesktop,
    RitualVoice,
    RitualCloseEyes,
    RitualSettings,
    WinMinimize,
    WinMaximize,
    WinClose,
    BubbleBody,
    BubbleClose,
    HeaderBg,
    HeaderHandbook,
    HeaderLayoutEdit,
    HeaderTelemetry,
    ChatBg,
    ChatInput,
    ChatSend,
    ChatDesktop,
    ChatSelfie,
    WardrobeOutfit(usize),
    WardrobeMood(usize),
    WardrobeBg,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct TelemetrySnapshot {
    pub fps: f32,
    pub ws_mb: f32,
    pub private_mb: f32,
    pub cpu_pct: f32,
}

#[derive(Debug, Clone)]
pub struct HudLayout {
    pub scale: f32,
    pub char_rect: RectF,
    pub header_rect: RectF,
    pub header_handbook_rect: RectF,
    pub header_layout_rect: RectF,
    pub header_telemetry_rect: RectF,
    pub telemetry_popover_rect: RectF,
    pub bubble_rect: RectF,
    pub bubble_close_rect: RectF,
    pub brooch_rect: RectF,
    pub bridge_rect: RectF,
    pub folio_rect: RectF,
    pub folio_side: BroochSide,
    pub folio_rows: [RectF; 5],
    pub ritual_tiles: [RectF; 3],
    pub win_buttons: [RectF; 3],
    pub chat_rect: RectF,
    pub chat_input_rect: RectF,
    pub chat_send_rect: RectF,
    pub chat_desktop_rect: RectF,
    pub chat_selfie_rect: RectF,
    pub wardrobe_rect: RectF,
    pub outfit_chips: Vec<RectF>,
    pub mood_chips: Vec<RectF>,
}

pub const QUICK_MOODS: &[(&str, &str)] = &[
    ("Normal", "平常"),
    ("Happy", "愉悦"),
    ("Smug", "得意"),
    ("Shy", "害羞"),
    ("Curious", "好奇"),
    ("Angry", "气鼓鼓"),
    ("Sleepy", "微困"),
];

pub struct HudState {
    pub hover_mascot: bool,
    pub hover_hud: bool,
    pub hover_grace_secs: f32,
    pub hovered_hit: HudHit,
    pub brooch_open: bool,
    pub chat_open: bool,
    pub edit_mode: bool,
    pub telemetry_pinned: bool,
    pub settings_drawer_open: bool,
    pub mic_active: bool,
    pub voice_enabled: bool,
    pub close_eyes: bool,
    pub theater_open: bool,
    pub is_maximized: bool,
    pub intimacy: f32,
    pub status_label: String,
    pub action_badge: String,
    /// User-adjustable brooch offset in logical DIPs relative to Elaina's shoulder anchor.
    pub brooch_offset_dip: (f32, f32),
    /// Right-click summoned brooch coordinate in physical pixels (`None` uses resting shoulder anchor).
    pub pinned_brooch_px: Option<(f32, f32)>,
    // Speech bubble state
    pub bubble_visible: bool,
    pub bubble_jp: String,
    pub bubble_zh: String,
    pub bubble_revealed_chars: usize,
    pub bubble_char_accum: f32,
    pub bubble_scroll_px: f32,
    // Chat input + IME state
    pub input_text: String,
    pub ime_composition: String,
    pub caret_blink_secs: f32,
    // Outfit & mood metadata for quick interactive wardrobe drawer
    pub outfit_names: Vec<String>,
    pub active_outfit_idx: usize,
    pub active_mood: String,
    pub telemetry: TelemetrySnapshot,
}

impl HudState {
    pub fn new(outfit_names: Vec<String>, active_outfit_idx: usize) -> Self {
        let mut state = Self {
            hover_mascot: false,
            hover_hud: false,
            hover_grace_secs: 0.0,
            hovered_hit: HudHit::None,
            brooch_open: false,
            chat_open: false,
            edit_mode: false,
            telemetry_pinned: false,
            settings_drawer_open: false,
            mic_active: false,
            voice_enabled: true,
            close_eyes: false,
            theater_open: false,
            is_maximized: false,
            intimacy: 69.0,
            status_label: "魔力充沛".to_string(),
            action_badge: String::new(),
            brooch_offset_dip: (0.0, 0.0),
            pinned_brooch_px: None,
            bubble_visible: true,
            bubble_jp: String::new(),
            bubble_zh: String::new(),
            bubble_revealed_chars: 0,
            bubble_char_accum: 0.0,
            bubble_scroll_px: 0.0,
            input_text: String::new(),
            ime_composition: String::new(),
            caret_blink_secs: 0.0,
            outfit_names,
            active_outfit_idx,
            active_mood: "Normal".to_string(),
            telemetry: TelemetrySnapshot::default(),
        };
        state.say(
            "どこかの静かな場所で、静かな書斎の片隅で本を読んでいる一人の少女がいます。この知性と美しさを兼ね備えた、万に一つ少女は、いったい誰でしょう？——そう、私です。",
            "在某处安静的角落，有一位少女正坐在书屋角落静静看书。这位智慧与美貌并存、万中无一的天才旅人，任凭时间静静流淌。她究竟是谁呢？——没错，就是我。",
            "",
        );
        state
    }

    pub fn say(&mut self, jp: &str, zh: &str, action_badge: &str) {
        self.bubble_jp = jp.to_string();
        self.bubble_zh = zh.to_string();
        self.action_badge = action_badge.to_string();
        self.bubble_revealed_chars = 1.min(self.bubble_zh.chars().count());
        self.bubble_char_accum = 0.0;
        self.bubble_scroll_px = 0.0;
        self.bubble_visible = true;
    }

    pub fn controls_visible(&self) -> bool {
        self.hover_mascot
            || self.hover_hud
            || self.hover_grace_secs > 0.0
            || self.brooch_open
            || self.chat_open
            || self.edit_mode
    }

    pub fn header_visible(&self) -> bool {
        self.brooch_open || self.edit_mode
    }

    /// Bubble yields smoothly whenever the Grimoire Command Folio is open so they never overlap.
    pub fn bubble_effectively_visible(&self) -> bool {
        self.bubble_visible && !self.brooch_open && !self.bubble_zh.is_empty()
    }

    pub fn telemetry_visible(&self) -> bool {
        self.header_visible()
            && (self.telemetry_pinned || self.hovered_hit == HudHit::HeaderTelemetry)
    }

    pub fn any_hud_visible(&self) -> bool {
        self.controls_visible()
            || self.bubble_effectively_visible()
            || self.chat_open
            || self.header_visible()
            || self.settings_drawer_open
    }

    pub fn revealed_zh(&self) -> &str {
        if self.bubble_revealed_chars >= self.bubble_zh.chars().count() {
            return &self.bubble_zh;
        }
        let end = self
            .bubble_zh
            .char_indices()
            .nth(self.bubble_revealed_chars)
            .map(|(idx, _)| idx)
            .unwrap_or(self.bubble_zh.len());
        &self.bubble_zh[..end]
    }

    pub fn tick(&mut self, dt: f32) {
        self.caret_blink_secs = (self.caret_blink_secs + dt) % 1.1;
        if self.hover_mascot || self.hover_hud || self.brooch_open || self.edit_mode {
            self.hover_grace_secs = 0.55;
        } else if self.hover_grace_secs > 0.0 {
            self.hover_grace_secs = (self.hover_grace_secs - dt).max(0.0);
        }

        let total = self.bubble_zh.chars().count();
        if self.bubble_visible && self.bubble_revealed_chars < total {
            self.bubble_char_accum += dt * 30.0;
            let step = self.bubble_char_accum.floor() as usize;
            if step > 0 {
                self.bubble_char_accum -= step as f32;
                self.bubble_revealed_chars = (self.bubble_revealed_chars + step).min(total);
            }
        }
    }

    pub fn push_char(&mut self, ch: char) {
        if ch.is_control() {
            return;
        }
        if self.input_text.chars().count() < 160 {
            self.input_text.push(ch);
        }
        self.caret_blink_secs = 0.0;
    }

    pub fn backspace(&mut self) {
        self.input_text.pop();
        self.caret_blink_secs = 0.0;
    }

    pub fn take_submitted_text(&mut self) -> Option<String> {
        let trimmed = self.input_text.trim().to_string();
        self.input_text.clear();
        self.ime_composition.clear();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    }

    pub fn reset_brooch_pin_if_closed(&mut self) {
        if !self.brooch_open {
            self.pinned_brooch_px = None;
            self.settings_drawer_open = false;
        }
    }

    pub fn compute_layout(&self, width: u32, height: u32, dpi_scale: f32) -> HudLayout {
        let vw = (width.max(1)) as f32;
        let vh = (height.max(1)) as f32;
        let s = dpi_scale.clamp(1.0, 3.0);

        // Character sits on the right side matching CompanionStage's 330x500 logical band.
        let char_w = (330.0 * s).min(vw * 0.44);
        let char_h = (char_w * (500.0 / 330.0)).min(vh - 54.0 * s);
        let char_w = char_h * (330.0 / 500.0);
        let char_x = (vw - char_w - 18.0 * s).max(vw * 0.52);
        let char_y = (vh - char_h - 14.0 * s).max(46.0 * s);
        let char_rect = RectF::new(char_x, char_y, char_w, char_h);

        // Top gilded bookmark ribbon centered above Elaina (372x32 DIP), clamped cleanly inside viewport.
        let header_w = (372.0 * s).min(vw - 24.0 * s);
        let header_h = 32.0 * s;
        let header_x = (char_x + char_w * 0.5 - header_w * 0.5)
            .clamp(12.0 * s, (vw - header_w - 12.0 * s).max(12.0 * s));
        let header_y = 12.0 * s;
        let header_rect = RectF::new(header_x, header_y, header_w, header_h);

        // Right-side interactive buttons inside header ribbon: [✦ 手记] [Compass] [Orbit]
        let btn_icon_sz = 24.0 * s;
        let header_telemetry_rect = RectF::new(
            header_rect.right() - 8.0 * s - btn_icon_sz,
            header_rect.y + 4.0 * s,
            btn_icon_sz,
            btn_icon_sz,
        );
        let header_layout_rect = RectF::new(
            header_telemetry_rect.x - 4.0 * s - btn_icon_sz,
            header_rect.y + 4.0 * s,
            btn_icon_sz,
            btn_icon_sz,
        );
        let handbook_w = 54.0 * s;
        let header_handbook_rect = RectF::new(
            header_layout_rect.x - 5.0 * s - handbook_w,
            header_rect.y + 4.0 * s,
            handbook_w,
            btn_icon_sz,
        );

        let tel_w = 176.0 * s;
        let tel_h = 122.0 * s;
        let telemetry_popover_rect = RectF::new(
            (header_rect.right() - tel_w).clamp(12.0 * s, (vw - tel_w - 12.0 * s).max(12.0 * s)),
            header_rect.bottom() + 8.0 * s,
            tel_w,
            tel_h,
        );

        // Speech bubble left of Elaina, dynamically sized to text without dead blank area.
        let bubble_w = (416.0 * s).min((char_x - 24.0 * s).max(260.0 * s));
        let zh_chars = self.bubble_zh.chars().count().max(1);
        let chars_per_line = ((bubble_w / s - 56.0) / 15.5).max(12.0);
        let zh_lines = ((zh_chars as f32) / chars_per_line).ceil().clamp(2.0, 6.0);
        let jp_h = if self.bubble_jp.is_empty() { 0.0 } else { 54.0 * s };
        let bubble_h = (68.0 * s + jp_h + zh_lines * 28.0 * s).clamp(138.0 * s, 286.0 * s);
        let bubble_x = (char_x - bubble_w - 16.0 * s).max(14.0 * s);
        let bubble_y = (char_y + 16.0 * s).max(52.0 * s);
        let bubble_rect = RectF::new(bubble_x, bubble_y, bubble_w, bubble_h);
        let bubble_close_rect = RectF::new(
            bubble_rect.right() - 34.0 * s,
            bubble_rect.y + 12.0 * s,
            24.0 * s,
            24.0 * s,
        );

        // Star-Brooch Medallion (44x44 DIP): hugs Elaina's shoulder silhouette + user custom offset,
        // or pins directly at right-click coordinates.
        let brooch_sz = 44.0 * s;
        let folio_w = 224.0 * s;
        let folio_h = 408.0 * s;
        let (brooch_x, brooch_y) = if let Some((px, py)) = self.pinned_brooch_px {
            let bx = (px - brooch_sz * 0.5).clamp(16.0 * s, (vw - brooch_sz - 16.0 * s).max(16.0 * s));
            let by = (py - brooch_sz * 0.5).clamp(50.0 * s, (vh - brooch_sz - 16.0 * s).max(50.0 * s));
            (bx, by)
        } else {
            let bx = (char_x + 26.0 * s + self.brooch_offset_dip.0 * s)
                .clamp(12.0 * s, (vw - brooch_sz - 12.0 * s).max(12.0 * s));
            let by = (char_y + char_h * 0.24 + self.brooch_offset_dip.1 * s)
                .clamp(50.0 * s, (vh - brooch_sz - 16.0 * s).max(50.0 * s));
            (bx, by)
        };
        let brooch_rect = RectF::new(brooch_x, brooch_y, brooch_sz, brooch_sz);

        // Auto-flip folio side based on viewport clearance and position relative to Elaina's centerline.
        let gap = 14.0 * s;
        let left_space = brooch_rect.x;
        let right_space = vw - brooch_rect.right();
        let prefer_right = brooch_rect.x + brooch_sz * 0.5 > char_x + char_w * 0.5;
        let folio_side = if prefer_right {
            if right_space >= folio_w + gap + 8.0 * s {
                BroochSide::Right
            } else {
                BroochSide::Left
            }
        } else if left_space >= folio_w + gap + 8.0 * s {
            BroochSide::Left
        } else {
            BroochSide::Right
        };

        let folio_x = match folio_side {
            BroochSide::Left => (brooch_rect.x - gap - folio_w).max(10.0 * s),
            BroochSide::Right => (brooch_rect.right() + gap).min((vw - folio_w - 10.0 * s).max(10.0 * s)),
        };
        let folio_y = (brooch_rect.y - 24.0 * s).clamp(50.0 * s, (vh - folio_h - 14.0 * s).max(50.0 * s));
        let folio_rect = RectF::new(folio_x, folio_y, folio_w, folio_h);

        let bridge_rect = match folio_side {
            BroochSide::Left => RectF::new(folio_rect.right(), brooch_rect.y, (brooch_rect.x - folio_rect.right()).max(0.0), brooch_sz),
            BroochSide::Right => RectF::new(brooch_rect.right(), brooch_rect.y, (folio_rect.x - brooch_rect.right()).max(0.0), brooch_sz),
        };

        // 5 Primary Folio Rows
        let mut folio_rows = [RectF::default(); 5];
        let row_x = folio_rect.x + 11.0 * s;
        let row_w = folio_rect.w - 22.0 * s;
        let row_h = 42.0 * s;
        let row_gap = 3.0 * s;
        let rows_top = folio_rect.y + 46.0 * s;
        for (i, slot) in folio_rows.iter_mut().enumerate() {
            *slot = RectF::new(row_x, rows_top + (i as f32) * (row_h + row_gap), row_w, row_h);
        }

        // 3 Ritual Medallion Tiles
        let mut ritual_tiles = [RectF::default(); 3];
        let ritual_top = rows_top + 5.0 * (row_h + row_gap) + 16.0 * s;
        let tile_gap = 6.0 * s;
        let tile_w = (row_w - 2.0 * tile_gap) / 3.0;
        let tile_h = 48.0 * s;
        for (i, slot) in ritual_tiles.iter_mut().enumerate() {
            *slot = RectF::new(row_x + (i as f32) * (tile_w + tile_gap), ritual_top, tile_w, tile_h);
        }

        // 2A Integrated Window Controls Footer (3 circular 24x24 filigree buttons on right)
        let mut win_buttons = [RectF::default(); 3];
        let win_sz = 24.0 * s;
        let win_gap = 6.0 * s;
        let win_y = folio_rect.bottom() - 34.0 * s;
        let win_start_x = folio_rect.right() - 14.0 * s - (3.0 * win_sz + 2.0 * win_gap);
        for (i, slot) in win_buttons.iter_mut().enumerate() {
            *slot = RectF::new(win_start_x + (i as f32) * (win_sz + win_gap), win_y, win_sz, win_sz);
        }

        // Compact Settings/Wardrobe Drawer beside Folio when `设定` is toggled
        let drawer_w = 212.0 * s;
        let outfit_rows = ((self.outfit_names.len().max(1) + 2) / 3) as f32;
        let drawer_h = (74.0 + outfit_rows * 28.0 + 96.0) * s;
        let drawer_x = (folio_rect.x - drawer_w - 10.0 * s).max(10.0 * s);
        let drawer_y = folio_rect.y.clamp(50.0 * s, (vh - drawer_h - 14.0 * s).max(50.0 * s));
        let wardrobe_rect = RectF::new(drawer_x, drawer_y, drawer_w, drawer_h);

        let mut outfit_chips = Vec::with_capacity(self.outfit_names.len());
        let chip_gap = 5.0 * s;
        let chip_w = (drawer_w - 24.0 * s - 2.0 * chip_gap) / 3.0;
        let chip_h = 23.0 * s;
        for i in 0..self.outfit_names.len() {
            let col = (i % 3) as f32;
            let row = (i / 3) as f32;
            outfit_chips.push(RectF::new(
                drawer_x + 12.0 * s + col * (chip_w + chip_gap),
                drawer_y + 36.0 * s + row * (chip_h + chip_gap),
                chip_w,
                chip_h,
            ));
        }

        let mut mood_chips = Vec::with_capacity(QUICK_MOODS.len());
        let mood_top = drawer_y + 62.0 * s + outfit_rows * (chip_h + chip_gap);
        for i in 0..QUICK_MOODS.len() {
            let col = (i % 3) as f32;
            let row = (i / 3) as f32;
            mood_chips.push(RectF::new(
                drawer_x + 12.0 * s + col * (chip_w + chip_gap),
                mood_top + row * (chip_h + chip_gap),
                chip_w,
                chip_h,
            ));
        }

        // ChatPanel Input Bar (bottom-left of Elaina, matching CompanionStage)
        let chat_w = bubble_w;
        let chat_h = 94.0 * s;
        let chat_x = bubble_x;
        let chat_y = (vh - chat_h - 18.0 * s).max(bubble_rect.bottom() + 12.0 * s);
        let chat_rect = RectF::new(chat_x, chat_y, chat_w, chat_h);
        let chat_send_rect = RectF::new(
            chat_rect.right() - 68.0 * s,
            chat_rect.y + 12.0 * s,
            54.0 * s,
            26.0 * s,
        );
        let chat_input_rect = RectF::new(
            chat_rect.x + 36.0 * s,
            chat_rect.y + 11.0 * s,
            (chat_send_rect.x - chat_rect.x - 44.0 * s).max(80.0 * s),
            28.0 * s,
        );
        let chat_desktop_rect = RectF::new(chat_rect.x + 16.0 * s, chat_rect.bottom() - 32.0 * s, 82.0 * s, 22.0 * s);
        let chat_selfie_rect = RectF::new(chat_desktop_rect.right() + 8.0 * s, chat_rect.bottom() - 32.0 * s, 82.0 * s, 22.0 * s);

        HudLayout {
            scale: s,
            char_rect,
            header_rect,
            header_handbook_rect,
            header_layout_rect,
            header_telemetry_rect,
            telemetry_popover_rect,
            bubble_rect,
            bubble_close_rect,
            brooch_rect,
            bridge_rect,
            folio_rect,
            folio_side,
            folio_rows,
            ritual_tiles,
            win_buttons,
            chat_rect,
            chat_input_rect,
            chat_send_rect,
            chat_desktop_rect,
            chat_selfie_rect,
            wardrobe_rect,
            outfit_chips,
            mood_chips,
        }
    }

    pub fn hit_test(&self, layout: &HudLayout, px: f32, py: f32) -> HudHit {
        // Highest z-order: StarBrooch + Grimoire Command Folio + Wardrobe drawer
        if self.brooch_open && self.settings_drawer_open && layout.wardrobe_rect.contains(px, py) {
            for (i, r) in layout.outfit_chips.iter().enumerate() {
                if r.contains(px, py) {
                    return HudHit::WardrobeOutfit(i);
                }
            }
            for (i, r) in layout.mood_chips.iter().enumerate() {
                if r.contains(px, py) {
                    return HudHit::WardrobeMood(i);
                }
            }
            return HudHit::WardrobeBg;
        }

        if self.brooch_open && layout.folio_rect.contains(px, py) {
            let row_hits = [
                HudHit::FolioMic,
                HudHit::FolioChat,
                HudHit::FolioHandbook,
                HudHit::FolioTheater,
                HudHit::FolioDesktop,
            ];
            for (i, r) in layout.folio_rows.iter().enumerate() {
                if r.contains(px, py) {
                    return row_hits[i];
                }
            }
            let ritual_hits = [
                HudHit::RitualVoice,
                HudHit::RitualCloseEyes,
                HudHit::RitualSettings,
            ];
            for (i, r) in layout.ritual_tiles.iter().enumerate() {
                if r.contains(px, py) {
                    return ritual_hits[i];
                }
            }
            let win_hits = [HudHit::WinMinimize, HudHit::WinMaximize, HudHit::WinClose];
            for (i, r) in layout.win_buttons.iter().enumerate() {
                if r.contains(px, py) {
                    return win_hits[i];
                }
            }
            return HudHit::FolioBg;
        }

        if self.brooch_open && layout.bridge_rect.contains(px, py) {
            return HudHit::Bridge;
        }

        if self.controls_visible() && layout.brooch_rect.contains(px, py) {
            return HudHit::Brooch;
        }

        // Top gilded bookmark ribbon
        if self.header_visible() && layout.header_rect.contains(px, py) {
            if layout.header_telemetry_rect.contains(px, py) {
                return HudHit::HeaderTelemetry;
            }
            if layout.header_layout_rect.contains(px, py) {
                return HudHit::HeaderLayoutEdit;
            }
            if layout.header_handbook_rect.contains(px, py) {
                return HudHit::HeaderHandbook;
            }
            return HudHit::HeaderBg;
        }

        // ChatPanel Input Bar
        if self.chat_open && layout.chat_rect.contains(px, py) {
            if layout.chat_send_rect.contains(px, py) {
                return HudHit::ChatSend;
            }
            if layout.chat_desktop_rect.contains(px, py) {
                return HudHit::ChatDesktop;
            }
            if layout.chat_selfie_rect.contains(px, py) {
                return HudHit::ChatSelfie;
            }
            if layout.chat_input_rect.contains(px, py) {
                return HudHit::ChatInput;
            }
            return HudHit::ChatBg;
        }

        // SpeechBubble (yielded while brooch_open is true)
        if self.bubble_effectively_visible() && layout.bubble_rect.contains(px, py) {
            if layout.bubble_close_rect.contains(px, py) {
                return HudHit::BubbleClose;
            }
            return HudHit::BubbleBody;
        }

        HudHit::None
    }
}

/// Local preview dialogue responder for testing interactive chat, moods & lip-sync natively.
pub fn synthesize_preview_reply(input: &str) -> (&'static str, &'static str, &'static str, &'static str) {
    let lower = input.to_lowercase();
    if lower.contains("衣服") || lower.contains("换装") || lower.contains("好看") {
        (
            "ふふ、この旅装がお気に召しましたか？",
            "呼呼，很喜欢我这身行装吗？点开胸针里的「设定」就能随时替我换装哦。",
            "Smug",
            "得意",
        )
    } else if lower.contains("累") || lower.contains("困") || lower.contains("晚安") {
        (
            "お疲れ様です。少し休んでくださいね。",
            "辛苦啦。旅途再长也要记得歇歇脚，先休息一下吧。",
            "Gentle",
            "温柔",
        )
    } else if lower.contains("谁") || lower.contains("伊蕾娜") || lower.contains("魔女") {
        (
            "そう、灰の魔女イレイナです。",
            "没错，正是那位有着琉璃色眼眸与灰白长发的天才魔女——伊蕾娜。",
            "Happy",
            "微笑",
        )
    } else {
        (
            "なるほど……旅の記録に書き留めておきましょう。",
            "原来如此……你的话我已经记在旅途手记里了。继续聊聊吧？",
            "Curious",
            "倾听",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bubble_yields_when_folio_opens_and_brooch_hugs_silhouette() {
        let mut hud = HudState::new(vec!["私服".into(), "魔女服".into()], 0);
        let layout = hud.compute_layout(1320, 960, 1.5);
        assert!(hud.bubble_effectively_visible());
        // Brooch hugs Elaina's shoulder closely instead of floating outside char_rect.
        assert!(layout.brooch_rect.x > layout.char_rect.x);
        assert!(layout.brooch_rect.x < layout.char_rect.x + 60.0);

        hud.brooch_open = true;
        assert!(!hud.bubble_effectively_visible());
        let hit = hud.hit_test(
            &layout,
            layout.folio_rows[1].x + 12.0,
            layout.folio_rows[1].y + 12.0,
        );
        assert_eq!(hit, HudHit::FolioChat);

        let win_hit = hud.hit_test(
            &layout,
            layout.win_buttons[2].x + 6.0,
            layout.win_buttons[2].y + 6.0,
        );
        assert_eq!(win_hit, HudHit::WinClose);
    }

    #[test]
    fn ime_text_editing_and_typewriter_progress() {
        let mut hud = HudState::new(vec!["私服".into()], 0);
        hud.push_char('你');
        hud.push_char('好');
        hud.backspace();
        hud.push_char('呀');
        assert_eq!(hud.take_submitted_text().as_deref(), Some("你呀"));
        assert!(hud.input_text.is_empty());

        let before = hud.bubble_revealed_chars;
        hud.tick(0.5);
        assert!(hud.bubble_revealed_chars > before);
    }
}
