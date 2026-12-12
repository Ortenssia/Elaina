use crate::layout::{
    BoneKind, DeformerSpec, EyeVariantMode, LayerSide, LoadedOutfit, PreparedLayer, SoftChannel,
    VariantSprite,
};
use std::f32::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AmbientPosture {
    IdleCalm,
    FocusedAccompany,
    MusicSway,
    LateNightDrowsy,
    EyesClosed,
    Listening,
    CuriouslyWatching,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouthVowel {
    Closed,
    A,
    I,
    U,
    E,
    O,
}

impl MouthVowel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Closed => "closed",
            Self::A => "a",
            Self::I => "i",
            Self::U => "u",
            Self::E => "e",
            Self::O => "o",
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct MouthShapeFrame {
    pub open: f32,
    pub form: f32,
}

pub fn classify_mouth_vowel(open: f32, form: f32) -> MouthVowel {
    if open <= 0.05 {
        return MouthVowel::Closed;
    }
    if form <= -0.35 {
        return if open > 0.46 {
            MouthVowel::O
        } else {
            MouthVowel::U
        };
    }
    if form >= 0.35 {
        return if open > 0.44 {
            MouthVowel::E
        } else {
            MouthVowel::I
        };
    }
    MouthVowel::A
}

pub fn resolve_mouth_variant_key(vowel: MouthVowel, open: f32, smile: f32) -> &'static str {
    if open < 0.045 {
        if smile >= 0.58 {
            return "smile";
        }
        if smile <= -0.42 {
            return "pout";
        }
        return "closed";
    }
    vowel.as_str()
}

#[derive(Debug, Clone, Copy)]
pub struct ExpressionPose {
    pub brow_left_y: f32,
    pub brow_right_y: f32,
    pub brow_left_tilt: f32,
    pub brow_right_tilt: f32,
    pub eye_left_open: f32,
    pub eye_right_open: f32,
}

impl Default for ExpressionPose {
    fn default() -> Self {
        Self {
            brow_left_y: 0.0,
            brow_right_y: 0.0,
            brow_left_tilt: 0.0,
            brow_right_tilt: 0.0,
            eye_left_open: 1.0,
            eye_right_open: 1.0,
        }
    }
}

pub fn expression_pose_for_mood(mood: &str) -> ExpressionPose {
    let base = ExpressionPose::default();
    match mood {
        "Happy" => ExpressionPose { brow_left_y: -0.022, brow_right_y: -0.022, eye_left_open: 0.94, eye_right_open: 0.94, ..base },
        "Gentle" => ExpressionPose { brow_left_y: -0.014, brow_right_y: -0.014, eye_left_open: 0.92, eye_right_open: 0.92, ..base },
        "Proud" => ExpressionPose { brow_left_y: -0.024, brow_right_y: -0.006, brow_left_tilt: -0.095, eye_left_open: 0.90, ..base },
        "Smug" => ExpressionPose { brow_left_y: -0.028, brow_right_y: 0.008, brow_left_tilt: -0.115, eye_left_open: 0.82, eye_right_open: 0.86, ..base },
        "Teasing" => ExpressionPose { brow_left_y: -0.026, brow_right_y: 0.006, brow_left_tilt: -0.105, eye_left_open: 0.84, ..base },
        "Deadpan" => ExpressionPose { brow_left_y: 0.010, brow_right_y: 0.010, brow_left_tilt: 0.032, brow_right_tilt: -0.032, eye_left_open: 0.64, eye_right_open: 0.64 },
        "Angry" => ExpressionPose { brow_left_y: 0.018, brow_right_y: 0.018, brow_left_tilt: 0.145, brow_right_tilt: -0.145, eye_left_open: 0.88, eye_right_open: 0.88 },
        "Annoyed" => ExpressionPose { brow_left_y: 0.014, brow_right_y: 0.014, brow_left_tilt: 0.095, brow_right_tilt: -0.095, eye_left_open: 0.68, eye_right_open: 0.68 },
        "Sigh" => ExpressionPose { brow_left_y: -0.010, brow_right_y: -0.010, brow_left_tilt: -0.075, brow_right_tilt: 0.075, eye_left_open: 0.58, eye_right_open: 0.58 },
        "Sad" => ExpressionPose { brow_left_y: -0.014, brow_right_y: -0.014, brow_left_tilt: -0.115, brow_right_tilt: 0.115, eye_left_open: 0.86, eye_right_open: 0.86 },
        "Depressed" => ExpressionPose { brow_left_y: 0.012, brow_right_y: 0.012, eye_left_open: 0.76, eye_right_open: 0.76, ..base },
        "Sulking" => ExpressionPose { brow_left_y: 0.012, brow_right_y: 0.012, eye_left_open: 0.78, eye_right_open: 0.78, ..base },
        "Surprised" => ExpressionPose { brow_left_y: -0.036, brow_right_y: -0.036, eye_left_open: 1.06, eye_right_open: 1.06, ..base },
        "Embarrassed" => ExpressionPose { brow_left_y: -0.012, brow_right_y: -0.012, brow_left_tilt: -0.110, brow_right_tilt: 0.110, eye_left_open: 0.88, eye_right_open: 0.88 },
        "Confused" => ExpressionPose { brow_left_y: -0.024, brow_right_y: 0.008, brow_left_tilt: -0.090, eye_left_open: 0.98, eye_right_open: 0.86, ..base },
        "Curious" => ExpressionPose { brow_left_y: -0.026, brow_right_y: -0.016, eye_left_open: 1.05, eye_right_open: 1.05, ..base },
        "Excited" => ExpressionPose { brow_left_y: -0.030, brow_right_y: -0.030, eye_left_open: 1.06, eye_right_open: 1.06, ..base },
        "Tired" => ExpressionPose { brow_left_y: 0.012, brow_right_y: 0.012, eye_left_open: 0.74, eye_right_open: 0.74, ..base },
        _ => base,
    }
}

fn is_happy_mood(mood: &str) -> bool {
    matches!(mood, "Happy" | "Gentle" | "Proud" | "Smug" | "Teasing" | "Excited")
}

fn mouth_smile_for_mood(mood: &str) -> f32 {
    match mood {
        "Happy" => 0.84,
        "Gentle" => 0.78,
        "Proud" => 0.74,
        "Smug" => 0.78,
        "Teasing" => 0.76,
        "Excited" => 0.86,
        "Normal" => 0.18,
        "Curious" => 0.20,
        "Surprised" => -0.05,
        "Embarrassed" | "Confused" => -0.18,
        "Sigh" => -0.25,
        "Deadpan" => -0.32,
        "Tired" => -0.22,
        "Sad" => -0.58,
        "Depressed" => -0.62,
        "Sulking" => -0.56,
        "Annoyed" => -0.52,
        "Angry" => -0.72,
        _ => 0.18,
    }
}

fn mouth_form_bias_for_mood(mood: &str) -> f32 {
    match mood {
        "Happy" => 0.24,
        "Gentle" => 0.16,
        "Proud" => 0.18,
        "Smug" => 0.28,
        "Teasing" => 0.22,
        "Excited" => 0.26,
        "Surprised" => -0.48,
        "Curious" => -0.22,
        "Sigh" => -0.24,
        "Deadpan" => 0.08,
        "Sulking" => -0.30,
        "Sad" => -0.16,
        _ => 0.0,
    }
}

fn mood_hold_duration_sec(mood: &str) -> f32 {
    match mood {
        "Embarrassed" => 35.0,
        "Deadpan" | "Annoyed" => 30.0,
        "Smug" => 7.5,
        "Proud" | "Teasing" => 25.0,
        "Normal" | "" => 0.0,
        _ => 20.0,
    }
}

pub fn resolve_eye_variant_for_mood(mood: &str) -> &'static str {
    match mood {
        "Deadpan" | "Annoyed" | "Sulking" => "jitome",
        "Curious" | "Excited" => "starry",
        "Embarrassed" => "avert",
        "Smug" => "closed_smug",
        _ => "normal",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IdleBeatKind {
    None,
    HeadTiltCurious,
    GentleSighSettle,
    LookAroundGlance,
    HappySwayHum,
    ArmAdjust,
    WinkTease,
}

#[derive(Debug, Clone, Copy)]
struct TextSyllable {
    open: f32,
    form: f32,
    duration: f32,
}

fn build_text_syllables(text: &str) -> Vec<TextSyllable> {
    let mut out = Vec::new();
    let mut total_dur = 0.0f32;
    for ch in text.trim().chars() {
        if total_dur >= 4.2 {
            break;
        }
        if ch.is_whitespace() {
            continue;
        }
        if matches!(
            ch,
            '，' | '。' | '！' | '？' | '、' | '；' | '：' | '…' | ',' | '.' | '!' | '?' | ';' | ':' | '~' | '～' | '—' | '-'
        ) {
            let pause = if matches!(ch, '。' | '！' | '？' | '!' | '?' | '.' | '…') {
                0.22
            } else {
                0.13
            };
            out.push(TextSyllable { open: 0.0, form: 0.0, duration: pause });
            total_dur += pause;
            continue;
        }
        let code = ch as u32;
        let low = ch.to_ascii_lowercase();
        let (open, form) = if matches!(low, 'o' | 'u') || matches!(ch, 'お' | 'う' | '哦' | '唔') {
            (if low == 'u' || ch == 'う' { 0.30 } else { 0.48 }, -0.68)
        } else if matches!(low, 'i' | 'e') || matches!(ch, 'い' | 'え' | '咦' | '呢') {
            (if low == 'i' || ch == 'い' { 0.28 } else { 0.42 }, 0.62)
        } else if low == 'a' || matches!(ch, 'あ' | '啊' | '哈') {
            (0.56, 0.04)
        } else {
            match code % 5 {
                0 => (0.52, 0.02),
                1 => (0.30, 0.58),
                2 => (0.28, -0.56),
                3 => (0.42, 0.44),
                _ => (0.46, -0.52),
            }
        };
        let dur = 0.105 + (code % 3) as f32 * 0.015;
        out.push(TextSyllable { open, form, duration: dur });
        total_dur += dur;
    }
    out
}

/// Deterministic fast PRNG (xorshift32) for natural idle variation without pulling `rand`.
struct SimpleRng(u32);
impl SimpleRng {
    fn next_f32(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x as f32) / (u32::MAX as f32)
    }
}


/// Lingering emotional posture sustained for several seconds after tactile interaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TouchAfterglow {
    None,
    ShyGuarded,
    PoutySulking,
    WarmContent,
}

/// Full Stage P1 companion motion state machine (ported from `MotionController.ts`).
pub struct StageMotion {
    time: f32,
    rng: SimpleRng,
    posture: AmbientPosture,
    incoming_mood: String,
    active_mood: String,
    mood_hold_until: f32,
    residual_blush: f32,
    stage_zoom: f32,
    expression: ExpressionPose,

    // Cursor & fixation gaze
    gaze_x: f32,
    gaze_y: f32,
    target_gaze_x: f32,
    target_gaze_y: f32,
    fixation_x: f32,
    fixation_y: f32,
    fixation_next_at: f32,
    cursor_active: bool,

    // Breath & blinks
    breath_progress: f32,
    blink_start: f32,
    blink_duration: f32,
    blink_next_at: f32,
    eye_close_blend: f32,

    // One-shot gesture
    active_motion: String,
    motion_start: f32,
    motion_duration: f32,

    // Autonomous idle life-beat
    beat_kind: IdleBeatKind,
    beat_start: f32,
    beat_duration: f32,
    beat_next_at: f32,
    beat_dir: f32,
    beat_last_kind: IdleBeatKind,

    // Hierarchical kinematics & second-order springs
    head_angle: f32,
    prev_head_angle: f32,
    body_angle: f32,
    prev_body_angle: f32,
    head_turn_x: f32,
    head_turn_y: f32,
    arm_left: f32,
    prev_arm_left: f32,
    arm_right: f32,
    prev_arm_right: f32,
    object_angle: f32,
    hair_pos: f32,
    hair_vel: f32,
    skirt_pos: f32,
    skirt_vel: f32,
    cloak_pos: f32,
    cloak_vel: f32,
    ribbon_pos: f32,
    ribbon_vel: f32,
    sleeve_l_pos: f32,
    sleeve_l_vel: f32,
    sleeve_r_pos: f32,
    sleeve_r_vel: f32,

    // Continuous living presence: post-touch afterglow & window drag inertia
    afterglow_kind: TouchAfterglow,
    afterglow_remaining: f32,
    afterglow_duration: f32,
    drag_sway_x: f32,
    drag_crouch_y: f32,
    was_dragging: bool,
    // Mouth & lip-sync
    mouth_open: f32,
    mouth_form: f32,
    mouth_smile: f32,
    speech_energy: f32,
    syllables: Vec<TextSyllable>,
    syllable_cursor: usize,
    syllable_elapsed: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct MotionFrame {
    pub breath_expand: f32,
    pub body_angle: f32,
    pub head_angle: f32,
    pub head_turn_x: f32,
    pub head_turn_y: f32,
    pub head_y: f32,
    pub body_y: f32,
    pub blink_left: f32,
    pub blink_right: f32,
    pub gaze_x: f32,
    pub gaze_y: f32,
    pub hair_sway_front: f32,
    pub hair_sway_back: f32,
    pub skirt_sway: f32,
    pub cloak_sway: f32,
    pub ribbon_sway: f32,
    pub sleeve_sway_left: f32,
    pub sleeve_sway_right: f32,
    pub arm_left_angle: f32,
    pub arm_right_angle: f32,
    pub object_angle: f32,
    pub expression: ExpressionPose,
    pub mouth_open: f32,
    pub mouth_form: f32,
    pub mouth_smile: f32,
    pub mouth_vowel: MouthVowel,
    pub eye_variant: &'static str,
    pub blush_intensity: f32,
    pub stage_zoom: f32,
    pub time: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct Mat2D {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub tx: f32,
    pub ty: f32,
}

impl Mat2D {
    pub const IDENTITY: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        tx: 0.0,
        ty: 0.0,
    };

    pub fn mul(self, rhs: Self) -> Self {
        Self {
            a: self.a * rhs.a + self.c * rhs.b,
            b: self.b * rhs.a + self.d * rhs.b,
            c: self.a * rhs.c + self.c * rhs.d,
            d: self.b * rhs.c + self.d * rhs.d,
            tx: self.a * rhs.tx + self.c * rhs.ty + self.tx,
            ty: self.b * rhs.tx + self.d * rhs.ty + self.ty,
        }
    }

    pub fn translate(x: f32, y: f32) -> Self {
        Self { tx: x, ty: y, ..Self::IDENTITY }
    }

    pub fn rotate_around(px: f32, py: f32, rad: f32) -> Self {
        let (s, c) = rad.sin_cos();
        Self::translate(px, py)
            .mul(Self { a: c, b: s, c: -s, d: c, tx: 0.0, ty: 0.0 })
            .mul(Self::translate(-px, -py))
    }

    pub fn scale_around(px: f32, py: f32, sx: f32, sy: f32) -> Self {
        Self::translate(px, py)
            .mul(Self { a: sx, b: 0.0, c: 0.0, d: sy, tx: 0.0, ty: 0.0 })
            .mul(Self::translate(-px, -py))
    }
}

#[derive(Debug, Clone, Copy)]
pub struct MouthOverlayDraw {
    pub variant_key: &'static str,
    pub matrix: Mat2D,
    pub rect: [f32; 4],
    pub alpha: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct LayerDrawParams {
    pub matrix: Mat2D,
    pub rect: [f32; 4],
    pub alpha: f32,
    pub soft_bend: f32,
    pub wind_phase: f32,
    pub pin_top_v: f32,
    pub flutter_gain: f32,
    pub mouth_overlay: Option<MouthOverlayDraw>,
    pub eye_override_key: Option<(&'static str, bool)>, // (variant, is_left)
}

impl Default for StageMotion {
    fn default() -> Self {
        Self {
            time: 0.0,
            rng: SimpleRng(0xE1A1_4A01),
            posture: AmbientPosture::IdleCalm,
            incoming_mood: "Normal".into(),
            active_mood: "Normal".into(),
            mood_hold_until: 0.0,
            residual_blush: 0.0,
            stage_zoom: 1.0,
            expression: ExpressionPose::default(),
            gaze_x: 0.0,
            gaze_y: 0.0,
            target_gaze_x: 0.0,
            target_gaze_y: 0.0,
            fixation_x: 0.0,
            fixation_y: 0.0,
            fixation_next_at: 2.0,
            cursor_active: false,
            breath_progress: 0.15,
            blink_start: 0.0,
            blink_duration: 0.18,
            blink_next_at: 2.2,
            eye_close_blend: 0.0,
            active_motion: "Idle".into(),
            motion_start: 0.0,
            motion_duration: 0.9,
            beat_kind: IdleBeatKind::None,
            beat_start: 0.0,
            beat_duration: 3.0,
            beat_next_at: 2.6,
            beat_dir: 1.0,
            beat_last_kind: IdleBeatKind::None,
            head_angle: 0.0,
            prev_head_angle: 0.0,
            body_angle: 0.0,
            prev_body_angle: 0.0,
            head_turn_x: 0.0,
            head_turn_y: 0.0,
            arm_left: 0.0,
            prev_arm_left: 0.0,
            arm_right: 0.0,
            prev_arm_right: 0.0,
            object_angle: 0.0,
            hair_pos: 0.0,
            hair_vel: 0.0,
            skirt_pos: 0.0,
            skirt_vel: 0.0,
            cloak_pos: 0.0,
            cloak_vel: 0.0,
            ribbon_pos: 0.0,
            ribbon_vel: 0.0,
            sleeve_l_pos: 0.0,
            sleeve_l_vel: 0.0,
            sleeve_r_pos: 0.0,
            sleeve_r_vel: 0.0,
            afterglow_kind: TouchAfterglow::None,
            afterglow_remaining: 0.0,
            afterglow_duration: 1.0,
            drag_sway_x: 0.0,
            drag_crouch_y: 0.0,
            was_dragging: false,
            mouth_open: 0.0,
            mouth_form: 0.0,
            mouth_smile: 0.18,
            speech_energy: 0.0,
            syllables: Vec::new(),
            syllable_cursor: 0,
            syllable_elapsed: 0.0,
        }
    }
}

impl StageMotion {
    pub fn set_mood(&mut self, mood: &str) {
        self.incoming_mood = if mood.is_empty() {
            "Normal".into()
        } else {
            mood.into()
        };
        if self.incoming_mood != "Normal" {
            self.active_mood = self.incoming_mood.clone();
            self.mood_hold_until = self.time + mood_hold_duration_sec(&self.active_mood);
        }
    }

    pub fn active_mood(&self) -> &str {
        &self.active_mood
    }

    pub fn set_posture(&mut self, posture: AmbientPosture) {
        self.posture = posture;
    }

    pub fn trigger_motion(&mut self, motion_group: &str) {
        let base = motion_group.split('#').next().unwrap_or(motion_group);
        self.active_motion = base.into();
        self.motion_start = self.time;
        self.motion_duration = match base {
            "Tap" => 0.82,
            "touch_head" => 0.96,
            "touch_head_rub" => 1.38,
            "touch_cheek" => 1.02,
            "touch_chest" => 1.18,
            "touch_skirt" => 1.12,
            "touch_hand" => 1.00,
            "touch_thigh" | "touch_foot" => 0.96,
            mg if mg.starts_with("action_") => 1.25,
            _ => 0.90,
        };
        // Direct spring & blush impulses so tactile pokes/rubs immediately move hair & skirt.
        match base {
            "touch_head" => {
                self.hair_vel = self.hair_vel * 0.35 + 0.30;
                self.ribbon_vel = self.ribbon_vel * 0.35 + 0.42;
                self.residual_blush = self.residual_blush.max(0.24);
                self.afterglow_kind = TouchAfterglow::WarmContent;
                self.afterglow_duration = 6.5;
                self.afterglow_remaining = 6.5;
            }
            "touch_head_rub" => {
                self.hair_vel = self.hair_vel * 0.35 + 0.38;
                self.ribbon_vel = self.ribbon_vel * 0.35 + 0.52;
                self.residual_blush = self.residual_blush.max(0.42);
                self.afterglow_kind = TouchAfterglow::WarmContent;
                self.afterglow_duration = 7.5;
                self.afterglow_remaining = 7.5;
            }
            "touch_cheek" => {
                self.hair_vel = self.hair_vel * 0.35 - 0.46;
                self.ribbon_vel = self.ribbon_vel * 0.35 - 0.54;
                self.residual_blush = self.residual_blush.max(0.54);
                self.afterglow_kind = TouchAfterglow::PoutySulking;
                self.afterglow_duration = 6.0;
                self.afterglow_remaining = 6.0;
            }
            "touch_chest" => {
                self.hair_vel = self.hair_vel * 0.25 + 0.74;
                self.ribbon_vel = self.ribbon_vel * 0.25 + 0.68;
                self.skirt_vel = self.skirt_vel * 0.25 - 0.38;
                self.cloak_vel = self.cloak_vel * 0.25 - 0.48;
                self.residual_blush = self.residual_blush.max(0.88);
                self.afterglow_kind = TouchAfterglow::ShyGuarded;
                self.afterglow_duration = 7.5;
                self.afterglow_remaining = 7.5;
            }
            "touch_skirt" => {
                self.skirt_vel = self.skirt_vel * 0.25 + 0.86;
                self.cloak_vel = self.cloak_vel * 0.25 + 0.96;
                self.hair_vel = self.hair_vel * 0.25 - 0.42;
                self.residual_blush = self.residual_blush.max(0.76);
                self.afterglow_kind = TouchAfterglow::ShyGuarded;
                self.afterglow_duration = 7.0;
                self.afterglow_remaining = 7.0;
            }
            "touch_hand" => {
                self.hair_vel = self.hair_vel * 0.35 + 0.18;
                self.sleeve_l_vel = self.sleeve_l_vel * 0.35 + 0.40;
                self.sleeve_r_vel = self.sleeve_r_vel * 0.35 - 0.30;
                self.residual_blush = self.residual_blush.max(0.30);
                self.afterglow_kind = TouchAfterglow::WarmContent;
                self.afterglow_duration = 6.0;
                self.afterglow_remaining = 6.0;
            }
            "touch_thigh" | "touch_foot" => {
                self.skirt_vel = self.skirt_vel * 0.25 - 0.62;
                self.cloak_vel = self.cloak_vel * 0.25 - 0.78;
                self.hair_vel = self.hair_vel * 0.25 + 0.50;
                self.residual_blush = self.residual_blush.max(0.58);
                self.afterglow_kind = TouchAfterglow::ShyGuarded;
                self.afterglow_duration = 6.5;
                self.afterglow_remaining = 6.5;
            }
            _ => {}
        }
    }

    /// Apply subtle continuous air-brush perturbation when the cursor sweeps across hair or skirt.
    pub fn apply_cursor_brush(&mut self, vx_norm: f32, vy_norm: f32, norm_v: f32) {
        let vx = vx_norm.clamp(-2.0, 2.0);
        let vy = vy_norm.clamp(-2.0, 2.0);
        if vx.abs() + vy.abs() < 0.04 {
            return;
        }
        if (0.0..=0.35).contains(&norm_v) {
            self.hair_vel = (self.hair_vel + vx * 0.14).clamp(-1.1, 1.1);
            self.ribbon_vel = (self.ribbon_vel + vx * 0.22).clamp(-1.3, 1.3);
        }
        if (0.28..=0.62).contains(&norm_v) {
            self.skirt_vel = (self.skirt_vel + vx * 0.20 + vy * 0.06).clamp(-1.2, 1.2);
            self.sleeve_l_vel = (self.sleeve_l_vel + vx * 0.14).clamp(-1.1, 1.1);
            self.sleeve_r_vel = (self.sleeve_r_vel + vx * 0.14).clamp(-1.1, 1.1);
        }
        if (0.30..=0.84).contains(&norm_v) {
            self.cloak_vel = (self.cloak_vel + vx * 0.24 + vy * 0.07).clamp(-1.3, 1.3);
        }
    }

    /// Feed window drag velocity (`vx_norm`, `vy_norm` in ~[-2, 2]) into body inertia, hair/skirt
    /// springs, and a soft landing crouch bounce upon release.
    pub fn apply_drag_velocity(&mut self, vx_norm: f32, vy_norm: f32, dt: f32) {
        let vx = vx_norm.clamp(-2.5, 2.5);
        let vy = vy_norm.clamp(-2.5, 2.5);
        let speed = vx.hypot(vy);
        let target_sway = (-vx * 0.045).clamp(-0.085, 0.085);
        let k = 1.0 - (-dt.clamp(0.001, 0.1) / 0.14).exp();
        self.drag_sway_x += (target_sway - self.drag_sway_x) * k;
        if speed > 0.18 {
            self.was_dragging = true;
            self.hair_vel = (self.hair_vel - vx * 0.34).clamp(-1.35, 1.35);
            self.ribbon_vel = (self.ribbon_vel - vx * 0.44).clamp(-1.45, 1.45);
            self.skirt_vel = (self.skirt_vel - vx * 0.42 + vy * 0.12).clamp(-1.45, 1.45);
            self.cloak_vel = (self.cloak_vel - vx * 0.54 + vy * 0.14).clamp(-1.55, 1.55);
            self.sleeve_l_vel = (self.sleeve_l_vel - vx * 0.32).clamp(-1.25, 1.25);
            self.sleeve_r_vel = (self.sleeve_r_vel - vx * 0.32).clamp(-1.25, 1.25);
        } else if self.was_dragging && speed < 0.04 {
            self.was_dragging = false;
            self.drag_crouch_y = 5.4;
        }
    }

    /// True whenever the character has visually fast motion (hovering, dragging, active gesture,
    /// idle life-beat, speaking/lip-sync, blinking, or energetic hair/skirt spring recoil).
    /// False only during quiet breathing standby where 30 FPS is visually indistinguishable from
    /// 144/165Hz and cuts idle GPU/CPU usage by 60-80%.
    pub fn needs_high_refresh(&self, audio_mouth_open: f32) -> bool {
        let motion_elapsed = self.time - self.motion_start;
        let motion_active = motion_elapsed >= 0.0
            && motion_elapsed < self.motion_duration
            && self.active_motion != "Idle";
        let blink_elapsed = self.time - self.blink_start;
        let blinking = blink_elapsed >= 0.0 && blink_elapsed < self.blink_duration + 0.05;
        self.cursor_active
            || self.was_dragging
            || motion_active
            || self.beat_kind != IdleBeatKind::None
            || blinking
            || audio_mouth_open > 0.01
            || self.speech_energy > 0.02
            || self.syllable_cursor < self.syllables.len()
            || self.hair_vel.abs() > 0.03
            || self.skirt_vel.abs() > 0.03
            || self.cloak_vel.abs() > 0.025
            || self.ribbon_vel.abs() > 0.03
            || self.sleeve_l_vel.abs() > 0.03
            || self.sleeve_r_vel.abs() > 0.03
            || self.drag_sway_x.abs() > 0.004
            || self.drag_crouch_y > 0.05
    }

    pub fn push_speech_text(&mut self, text: &str) {
        let next = build_text_syllables(text);
        if next.is_empty() {
            return;
        }
        self.syllables = next;
        self.syllable_cursor = 0;
        self.syllable_elapsed = 0.0;
    }

    pub fn set_cursor_normalized(&mut self, nx: f32, ny: f32, hovering: bool) {
        self.target_gaze_x = nx.clamp(-1.0, 1.0);
        self.target_gaze_y = ny.clamp(-1.0, 1.0);
        self.cursor_active = hovering;
    }

    pub fn step(&mut self, dt: f32) -> MotionFrame {
        self.step_with_audio_state(dt, MouthShapeFrame::default(), false)
    }

    pub fn step_with_audio(&mut self, dt: f32, audio_mouth: MouthShapeFrame) -> MotionFrame {
        self.step_with_audio_state(dt, audio_mouth, audio_mouth.open > 0.02)
    }

    pub fn step_with_audio_state(
        &mut self,
        dt: f32,
        audio_mouth: MouthShapeFrame,
        audio_active: bool,
    ) -> MotionFrame {
        let dt = dt.clamp(0.001, 0.05);
        self.time += dt;
        let now = self.time;

        // Mood inertia & residual blush: auto-decay back to Normal once mood_hold_until expires
        // even if the caller never explicitly resets incoming_mood (prevents closed_smug eye lock).
        if self.active_mood != "Normal" && now >= self.mood_hold_until {
            self.active_mood.clear();
            self.active_mood.push_str("Normal");
        }
        self.residual_blush *= (-dt / 22.0).exp();
        let blush_target = match self.active_mood.as_str() {
            "Embarrassed" => 0.75,
            "Happy" | "Gentle" | "Teasing" => 0.30,
            _ => 0.0,
        };
        if blush_target > self.residual_blush {
            self.residual_blush += (blush_target - self.residual_blush) * (1.0 - (-dt / 0.25).exp());
        }
        let zoom_target = if matches!(self.active_mood.as_str(), "Curious" | "Excited") {
            1.05
        } else {
            1.0
        };
        self.stage_zoom += (zoom_target - self.stage_zoom) * (1.0 - (-dt / 0.28).exp());

        // Audio vs silent text syllable lip-sync
        let mut text_mouth = 0.0f32;
        let mut text_form = 0.0f32;
        let audio_authoritative = audio_active || audio_mouth.open > 0.02;
        if audio_authoritative {
            self.syllables.clear();
            self.syllable_cursor = 0;
            self.syllable_elapsed = 0.0;
        } else if self.syllable_cursor < self.syllables.len() {
            self.syllable_elapsed += dt;
            while self.syllable_cursor < self.syllables.len()
                && self.syllable_elapsed >= self.syllables[self.syllable_cursor].duration
            {
                self.syllable_elapsed -= self.syllables[self.syllable_cursor].duration;
                self.syllable_cursor += 1;
            }
            if self.syllable_cursor < self.syllables.len() {
                let syl = self.syllables[self.syllable_cursor];
                let p = (self.syllable_elapsed / syl.duration.max(0.01)).clamp(0.0, 1.0);
                let env = (PI * p).sin().max(0.0).powf(1.35);
                text_mouth = syl.open * env;
                text_form = syl.form;
            } else {
                self.syllables.clear();
                self.syllable_cursor = 0;
                self.syllable_elapsed = 0.0;
            }
        }

        let audio_dainty = if audio_mouth.open > 0.015 {
            (audio_mouth.open.powf(0.86) * 0.90).clamp(0.0, 0.92)
        } else {
            0.0
        };
        let active_speech_mouth = if audio_authoritative {
            audio_dainty
        } else {
            text_mouth
        };
        let active_speech_form = if audio_authoritative {
            audio_mouth.form
        } else {
            text_form
        };
        let target_energy = if active_speech_mouth > 0.04 {
            (0.35 + active_speech_mouth * 0.95).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let speech_tau = if target_energy > self.speech_energy { 0.14 } else { 0.55 };
        self.speech_energy += (target_energy - self.speech_energy) * (1.0 - (-dt / speech_tau).exp());
        let speech_energy = self.speech_energy;

        // One-shot interaction gesture
        let motion_elapsed = now - self.motion_start;
        let motion_active =
            motion_elapsed >= 0.0 && motion_elapsed < self.motion_duration && self.active_motion != "Idle";

        // Autonomous idle life-beat
        if self.posture == AmbientPosture::EyesClosed || motion_active || speech_energy > 0.25 {
            if self.beat_kind != IdleBeatKind::None {
                self.beat_kind = IdleBeatKind::None;
                self.beat_next_at = now + 3.8 + self.rng.next_f32() * 3.5;
            }
        } else if self.beat_kind == IdleBeatKind::None && now >= self.beat_next_at {
            let (kind, dur) = self.pick_next_idle_beat();
            self.beat_kind = kind;
            self.beat_start = now;
            self.beat_duration = dur;
            self.beat_dir = if self.rng.next_f32() < 0.5 { -1.0 } else { 1.0 };
            self.beat_last_kind = kind;
        }

        let mut beat_env = 0.0f32;
        let mut beat_progress = 0.0f32;
        let mut beat_active = false;
        if self.beat_kind != IdleBeatKind::None {
            beat_progress = (now - self.beat_start) / self.beat_duration.max(0.1);
            if beat_progress >= 1.0 {
                self.beat_kind = IdleBeatKind::None;
                self.beat_next_at = now + 4.2 + self.rng.next_f32() * 4.4;
            } else {
                beat_active = true;
                beat_env = smooth_bell(beat_progress, 0.24, 0.28);
            }
        }

        let (
            mut beat_head_angle,
            mut beat_body_angle,
            mut beat_head_y,
            mut beat_turn_x,
            mut beat_turn_y,
            mut beat_breath_boost,
            mut beat_arm_l,
            mut beat_arm_r,
            mut beat_brow_l,
            mut beat_brow_r,
            mut beat_wink_l,
            mut beat_eye_soft,
        ) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);

        if beat_active {
            let d = self.beat_dir;
            match self.beat_kind {
                IdleBeatKind::HeadTiltCurious => {
                    beat_head_angle = d * 0.068 * beat_env;
                    beat_body_angle = d * 0.015 * beat_env;
                    beat_turn_x = d * 0.52 * beat_env;
                    beat_turn_y = -0.18 * beat_env;
                    beat_brow_l = (if d > 0.0 { -0.012 } else { -0.005 }) * beat_env;
                    beat_brow_r = (if d < 0.0 { -0.012 } else { -0.005 }) * beat_env;
                    beat_arm_l = -d * 0.032 * beat_env;
                    beat_arm_r = d * 0.022 * beat_env;
                }
                IdleBeatKind::GentleSighSettle => {
                    let inhale = (PI * (beat_progress * 1.35).min(1.0)).sin();
                    let exhale = (PI * ((beat_progress - 0.35) / 0.65).max(0.0)).sin().max(0.0);
                    beat_breath_boost = 0.55 * inhale;
                    beat_head_y = -1.6 * inhale + 2.2 * exhale;
                    beat_head_angle = d * 0.028 * exhale;
                    beat_turn_y = 0.24 * exhale;
                    beat_eye_soft = 0.52 * exhale;
                    beat_arm_l = -0.026 * inhale + 0.014 * exhale;
                    beat_arm_r = 0.026 * inhale - 0.014 * exhale;
                }
                IdleBeatKind::LookAroundGlance => {
                    let sweep = (PI * 2.0 * beat_progress).sin() * beat_env;
                    beat_turn_x = d * 0.85 * sweep;
                    beat_turn_y = -0.22 * (PI * beat_progress).sin() * beat_env;
                    beat_head_angle = d * 0.046 * sweep;
                    beat_body_angle = d * 0.012 * sweep;
                    beat_arm_l = d * 0.024 * sweep;
                    beat_arm_r = d * 0.020 * sweep;
                }
                IdleBeatKind::HappySwayHum => {
                    let wave = (PI * 4.0 * beat_progress).sin() * beat_env;
                    let wave_lag = (PI * 4.0 * beat_progress - 0.45).sin() * beat_env;
                    beat_body_angle = 0.018 * wave;
                    beat_head_angle = 0.048 * wave_lag;
                    beat_head_y = -1.4 * wave.abs();
                    beat_turn_x = 0.32 * wave_lag;
                    beat_arm_l = -0.044 * wave;
                    beat_arm_r = -0.044 * wave;
                    beat_brow_l = -0.008 * beat_env;
                    beat_brow_r = -0.008 * beat_env;
                }
                IdleBeatKind::ArmAdjust => {
                    let lift = (PI * beat_progress).sin() * beat_env;
                    beat_arm_l = if d > 0.0 { -0.062 * lift } else { 0.022 * lift };
                    beat_arm_r = if d > 0.0 { -0.022 * lift } else { 0.062 * lift };
                    beat_head_angle = d * 0.032 * lift;
                    beat_turn_x = d * 0.36 * lift;
                    beat_body_angle = -d * 0.009 * lift;
                }
                IdleBeatKind::WinkTease => {
                    let wink = smooth_bell(beat_progress, 0.22, 0.30);
                    beat_wink_l = wink;
                    beat_head_angle = -0.056 * wink;
                    beat_turn_x = -0.28 * wink;
                    beat_brow_l = -0.012 * wink;
                    beat_brow_r = -0.006 * wink;
                    beat_arm_l = -0.038 * wink;
                    beat_arm_r = 0.028 * wink;
                }
                IdleBeatKind::None => {}
            }
        }

        // Smooth expression pose blend
        let expr_k = 1.0 - (-dt / 0.20).exp();
        let base_expr = expression_pose_for_mood(&self.active_mood);
        let brow_talk = -speech_energy * (0.009 + 0.006 * (now * 6.4).sin());
        let target_expr = ExpressionPose {
            brow_left_y: base_expr.brow_left_y + beat_brow_l + brow_talk,
            brow_right_y: base_expr.brow_right_y + beat_brow_r + brow_talk * 0.9,
            brow_left_tilt: base_expr.brow_left_tilt,
            brow_right_tilt: base_expr.brow_right_tilt,
            eye_left_open: if self.posture == AmbientPosture::LateNightDrowsy {
                base_expr.eye_left_open.min(0.85)
            } else {
                base_expr.eye_left_open
            },
            eye_right_open: if self.posture == AmbientPosture::LateNightDrowsy {
                base_expr.eye_right_open.min(0.85)
            } else {
                base_expr.eye_right_open
            },
        };
        self.expression.brow_left_y += (target_expr.brow_left_y - self.expression.brow_left_y) * expr_k;
        self.expression.brow_right_y += (target_expr.brow_right_y - self.expression.brow_right_y) * expr_k;
        self.expression.brow_left_tilt += (target_expr.brow_left_tilt - self.expression.brow_left_tilt) * expr_k;
        self.expression.brow_right_tilt += (target_expr.brow_right_tilt - self.expression.brow_right_tilt) * expr_k;
        self.expression.eye_left_open += (target_expr.eye_left_open - self.expression.eye_left_open) * expr_k;
        self.expression.eye_right_open += (target_expr.eye_right_open - self.expression.eye_right_open) * expr_k;

        // Gaze fixation + cursor tracking
        if now >= self.fixation_next_at {
            let bias_x = match self.posture {
                AmbientPosture::FocusedAccompany => -0.35,
                AmbientPosture::CuriouslyWatching => -0.48,
                _ => 0.0,
            };
            let bias_y = match self.posture {
                AmbientPosture::LateNightDrowsy => 0.26,
                AmbientPosture::FocusedAccompany => 0.12,
                _ => 0.0,
            };
            self.fixation_x = (bias_x + (self.rng.next_f32() - 0.5) * 0.58).clamp(-0.85, 0.85);
            self.fixation_y = (bias_y + (self.rng.next_f32() - 0.5) * 0.34).clamp(-0.55, 0.55);
            self.fixation_next_at = now + 1.8 + self.rng.next_f32() * 2.4;
        }
        let gaze_tx = if self.posture == AmbientPosture::EyesClosed {
            0.0
        } else if self.active_mood == "Embarrassed" && !self.cursor_active {
            0.65
        } else if self.cursor_active {
            self.target_gaze_x
        } else if beat_active && beat_turn_x.abs() > 0.05 {
            (beat_turn_x * 1.12).clamp(-0.9, 0.9)
        } else {
            self.fixation_x
        };
        let gaze_ty = if self.posture == AmbientPosture::EyesClosed {
            0.14
        } else if self.active_mood == "Embarrassed" && !self.cursor_active {
            0.24
        } else if self.cursor_active {
            self.target_gaze_y
        } else if beat_active && beat_turn_y.abs() > 0.04 {
            (beat_turn_y * 1.1).clamp(-0.6, 0.6)
        } else {
            self.fixation_y
        };
        let gaze_k = 1.0 - (-dt / 0.095).exp();
        self.gaze_x += (gaze_tx - self.gaze_x) * gaze_k;
        self.gaze_y += (gaze_ty - self.gaze_y) * gaze_k;

        // Organic breath curve
        let breath_period = match self.posture {
            AmbientPosture::LateNightDrowsy | AmbientPosture::EyesClosed => 5.2,
            AmbientPosture::FocusedAccompany => 4.4,
            _ => 3.9,
        };
        self.breath_progress = (self.breath_progress + dt / breath_period) % 1.0;
        let breath_expand = (organic_breath_wave(self.breath_progress) + beat_breath_boost).clamp(0.0, 1.45);

        // Asymmetric natural blink + double-blink
        let mut transient_blink = 0.0f32;
        if self.posture != AmbientPosture::EyesClosed {
            if self.blink_start == 0.0 && now >= self.blink_next_at {
                self.blink_start = now;
                self.blink_duration = if self.posture == AmbientPosture::LateNightDrowsy {
                    0.25 + self.rng.next_f32() * 0.06
                } else {
                    0.17 + self.rng.next_f32() * 0.04
                };
            }
            if self.blink_start > 0.0 {
                let p = (now - self.blink_start) / self.blink_duration.max(0.01);
                if p < 1.0 {
                    transient_blink = if p < 0.36 {
                        ((p / 0.36) * (PI * 0.5)).sin()
                    } else {
                        (((p - 0.36) / 0.64) * (PI * 0.5)).cos()
                    };
                } else {
                    self.blink_start = 0.0;
                    let double_blink = self.rng.next_f32() < 0.16;
                    self.blink_next_at = now
                        + if double_blink {
                            0.18 + self.rng.next_f32() * 0.1
                        } else {
                            2.6 + self.rng.next_f32() * 3.0
                        };
                }
            }
        }
        let target_closed = if self.posture == AmbientPosture::EyesClosed { 1.0 } else { 0.0 };
        self.eye_close_blend += (target_closed - self.eye_close_blend) * (1.0 - (-dt / 0.14).exp());

        // One-shot gestures
        let (mut g_head_a, mut g_body_a, mut g_head_y, mut g_body_y, mut g_arm_l, mut g_arm_r, mut g_squint) =
            (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        if motion_active {
            let progress = motion_elapsed / self.motion_duration.max(0.01);
            let env = (PI * progress).sin() * (-progress * 0.95).exp();
            match self.active_motion.as_str() {
                "Tap" | "touch_head" => {
                    // Gentle crown press down then springy bounce up + happy eye squint.
                    let press = if progress < 0.30 {
                        (PI * (progress / 0.30)).sin()
                    } else {
                        0.0
                    };
                    g_head_y = 4.6 * press - 4.8 * env;
                    g_body_y = 1.4 * press - 1.6 * env;
                    g_head_a = 0.062 * (PI * 2.0 * progress).sin() * env;
                    g_body_a = 0.016 * (PI * 2.0 * progress).sin() * env;
                    g_arm_l = -0.056 * env;
                    g_arm_r = 0.056 * env;
                    g_squint = 0.88 * (PI * progress).sin();
                }
                "touch_head_rub" => {
                    let sway = (PI * 3.0 * progress).sin() * env;
                    g_head_y = 3.2 * (PI * progress).sin() - 1.8 * sway.abs();
                    g_head_a = 0.088 * sway;
                    g_body_a = 0.022 * sway;
                    g_arm_l = -0.045 * env;
                    g_arm_r = 0.045 * env;
                    g_squint = 0.94 * (PI * progress).sin();
                }
                "touch_cheek" => {
                    let dodge = (PI * progress).sin();
                    g_head_a = -0.118 * dodge;
                    g_body_a = -0.022 * env;
                    g_head_y = -2.2 * env;
                    g_arm_l = 0.048 * env;
                    g_arm_r = -0.030 * env;
                }
                "touch_chest" => {
                    // Startled recoil + rapid shudder + defensive arms pulled inward.
                    let shudder = if progress < 0.34 {
                        (progress * PI * 14.0).sin()
                    } else {
                        0.0
                    };
                    let recoil = (PI * (progress * 1.15).min(1.0)).sin();
                    g_body_y = -7.8 * env + 2.8 * recoil;
                    g_head_y = -9.2 * env + 3.4 * recoil;
                    g_head_a = 0.095 * shudder - 0.052 * env;
                    g_body_a = -0.032 * env;
                    g_arm_l = 0.074 * recoil;
                    g_arm_r = -0.074 * recoil;
                }
                "touch_skirt" => {
                    // Quick defensive lean + arm press down to hold skirt hem.
                    let guard = (PI * progress).sin();
                    let shake = if progress < 0.30 {
                        (progress * PI * 10.0).sin()
                    } else {
                        0.0
                    };
                    g_body_y = 5.4 * guard;
                    g_head_y = 4.2 * guard;
                    g_body_a = 0.036 * guard;
                    g_head_a = -0.072 * guard + 0.050 * shake;
                    g_arm_l = 0.068 * guard;
                    g_arm_r = -0.068 * guard;
                }
                "touch_hand" => {
                    let lift = (PI * progress).sin();
                    g_head_y = 2.4 * (PI * 2.0 * progress).sin() * env;
                    g_head_a = 0.056 * lift;
                    g_body_a = 0.018 * lift;
                    g_arm_l = -0.072 * lift;
                    g_arm_r = 0.042 * lift;
                    g_squint = 0.48 * lift;
                }
                "touch_thigh" | "touch_foot" => {
                    // Cute startled mini-hop + quick recoil.
                    let hop = (PI * (progress * 1.4).min(1.0)).sin();
                    g_body_y = -8.5 * hop * env;
                    g_head_y = -10.5 * hop * env;
                    g_head_a = 0.082 * (PI * 2.5 * progress).sin() * env;
                    g_body_a = -0.024 * hop;
                    g_arm_l = -0.058 * hop;
                    g_arm_r = 0.058 * hop;
                }
                mg if mg == "Flick" || mg.starts_with("action_shake") => {
                    g_head_a = 0.064 * (PI * 3.0 * progress).sin() * env;
                    g_arm_l = -0.032 * (PI * 3.0 * progress).sin() * env;
                    g_arm_r = -0.032 * (PI * 3.0 * progress).sin() * env;
                }
                mg if mg.starts_with("action_nod") => {
                    g_head_y = 3.6 * (PI * 2.0 * progress).sin() * env;
                    g_head_a = 0.028 * (PI * 2.0 * progress).sin() * env;
                }
                "action_puff_proud" | "smile_proud" => {
                    g_head_y = -9.0 * env;
                    g_body_y = -4.5 * env;
                    g_head_a = 0.070 * env;
                    g_arm_l = -0.072 * env;
                    g_arm_r = 0.072 * env;
                    g_squint = 0.92 * env;
                }
                "action_head_tilt" | "deadpan_tilt" => {
                    g_head_a = 0.148 * (PI * (progress * 1.1).min(1.0)).sin();
                    g_body_a = 0.020 * env;
                }
                "action_sigh_sink" | "sigh" => {
                    let inhale = if progress < 0.4 { (PI * (progress * 2.2).min(1.0)).sin() } else { 0.0 };
                    let sink = if progress >= 0.3 { (PI * ((progress - 0.3) / 0.7)).sin() } else { 0.0 };
                    g_head_y = -3.0 * inhale + 12.0 * sink;
                    g_body_y = -1.2 * inhale + 5.5 * sink;
                    g_head_a = 0.042 * sink;
                    g_squint = 0.65 * sink;
                }
                "action_flinch" | "flustered" => {
                    let shudder = if progress < 0.28 { (progress * PI * 12.0).sin() } else { 0.0 };
                    g_body_y = 3.2 * env;
                    g_head_y = 4.0 * env;
                    g_head_a = 0.055 * shudder;
                    g_arm_l = 0.055 * env;
                    g_arm_r = -0.055 * env;
                }
                mg if mg.starts_with("action_wave") => {
                    g_head_a = 0.048 * (PI * 2.0 * progress).sin() * env;
                    g_head_y = -2.0 * env;
                    g_arm_l = -0.068 * (PI * 3.0 * progress).sin() * env;
                    g_arm_r = 0.045 * env;
                    g_squint = 0.55 * env;
                }
                _ => {
                    g_head_y = -1.6 * env;
                    g_arm_l = -0.025 * env;
                    g_arm_r = 0.025 * env;
                }
            }
        }

        let blink_right = transient_blink
            .max(self.eye_close_blend)
            .max(beat_eye_soft)
            .max(g_squint)
            .clamp(0.0, 1.0);
        let blink_left = blink_right.max(beat_wink_l).clamp(0.0, 1.0);

        // Conversational speech gestures
        let talk_head_a = speech_energy * (0.036 * (now * 3.1).sin() + 0.018 * (now * 5.3).sin());
        let talk_head_y = speech_energy * (1.8 * (now * 6.2).sin());
        let talk_body_a = speech_energy * (0.009 * (now * 2.4 - 0.4).sin());
        let talk_arm_l = speech_energy * (-0.042 * (now * 2.8).sin() - 0.018 * (now * 4.7).sin());
        let talk_arm_r = speech_energy * (0.038 * (now * 2.8 + 0.8).sin() + 0.015 * (now * 4.3).sin());

        // Post-touch lingering posture (smooth 6–7.5s decay after tactile reaction)
        let mut ag_head_a = 0.0f32;
        let mut ag_body_a = 0.0f32;
        let mut ag_arm_l = 0.0f32;
        let mut ag_arm_r = 0.0f32;
        let mut ag_turn_x = 0.0f32;
        let mut ag_turn_y = 0.0f32;
        let mut ag_smile = 0.0f32;
        if self.afterglow_remaining > 0.0 {
            self.afterglow_remaining = (self.afterglow_remaining - dt).max(0.0);
            let ratio = (self.afterglow_remaining / self.afterglow_duration.max(0.1)).clamp(0.0, 1.0);
            let ag = ratio * ratio * (3.0 - 2.0 * ratio);
            match self.afterglow_kind {
                TouchAfterglow::ShyGuarded => {
                    ag_head_a = -0.042 * ag;
                    ag_body_a = 0.014 * ag;
                    ag_arm_l = 0.032 * ag;
                    ag_arm_r = -0.032 * ag;
                    ag_turn_x = -0.36 * ag;
                    ag_turn_y = 0.22 * ag;
                    self.residual_blush = self.residual_blush.max(0.38 * ag);
                }
                TouchAfterglow::PoutySulking => {
                    ag_head_a = 0.048 * ag;
                    ag_turn_x = 0.42 * ag;
                    ag_smile = -0.35 * ag;
                    self.residual_blush = self.residual_blush.max(0.24 * ag);
                }
                TouchAfterglow::WarmContent => {
                    ag_head_a = 0.034 * ag;
                    ag_body_a = 0.008 * ag;
                    ag_smile = 0.28 * ag;
                    self.residual_blush = self.residual_blush.max(0.18 * ag);
                }
                TouchAfterglow::None => {}
            }
            if self.afterglow_remaining == 0.0 {
                self.afterglow_kind = TouchAfterglow::None;
            }
        }
        self.drag_crouch_y *= (-dt / 0.22).exp();
        if self.drag_crouch_y < 0.02 {
            self.drag_crouch_y = 0.0;
        }

        let cursor_tilt_x = if self.cursor_active { self.target_gaze_x } else { 0.0 };
        let mut target_head_a =
            cursor_tilt_x * 0.048 + g_head_a + beat_head_angle + talk_head_a + ag_head_a + self.drag_sway_x * 1.15;
        let mut target_body_a =
            cursor_tilt_x * 0.012 + g_body_a + beat_body_angle + talk_body_a + ag_body_a + self.drag_sway_x;
        let mut head_y = g_head_y + beat_head_y + talk_head_y + self.drag_crouch_y;
        let body_y = g_body_y + self.drag_crouch_y * 0.85;
        match self.posture {
            AmbientPosture::MusicSway => {
                target_head_a += 0.046 * (now * 2.0).sin();
                target_body_a += 0.014 * (now * 2.0 - 0.35).sin();
                head_y += 1.2 * (now * 4.0).sin();
            }
            AmbientPosture::LateNightDrowsy => {
                target_head_a += 0.024 * (now * 0.55).sin();
                head_y += 1.8 + 0.7 * (now * 0.6).sin();
            }
            AmbientPosture::CuriouslyWatching => {
                target_head_a += -0.042 + 0.012 * (now * 0.9).sin();
            }
            AmbientPosture::FocusedAccompany => {
                target_head_a += -0.018 + 0.008 * (now * 0.5).sin();
            }
            _ => {
                target_head_a += 0.020 * (now * 0.68).sin() + 0.009 * (now * 1.19).sin();
                target_body_a += 0.007 * (now * 0.48).sin() + 0.003 * (now * 0.87).sin();
            }
        }

        let head_k = 1.0 - (-dt / 0.18).exp();
        self.prev_head_angle = self.head_angle;
        self.prev_body_angle = self.body_angle;
        self.head_angle += (target_head_a - self.head_angle) * head_k;
        self.body_angle += (target_body_a - self.body_angle) * head_k;

        let target_turn_x = if self.cursor_active {
            (self.target_gaze_x + ag_turn_x * 0.55).clamp(-1.0, 1.0)
        } else {
            (beat_turn_x + self.gaze_x * 0.42 + speech_energy * 0.22 * (now * 2.1).sin() + ag_turn_x)
                .clamp(-1.0, 1.0)
        };
        let target_turn_y = if self.cursor_active {
            (self.target_gaze_y + ag_turn_y * 0.55).clamp(-1.0, 1.0)
        } else {
            (beat_turn_y + self.gaze_y * 0.36 + speech_energy * 0.14 * (now * 4.8).sin() + ag_turn_y)
                .clamp(-1.0, 1.0)
        };
        let turn_k = 1.0 - (-dt / 0.22).exp();
        self.head_turn_x += (target_turn_x - self.head_turn_x) * turn_k;
        self.head_turn_y += (target_turn_y - self.head_turn_y) * turn_k;

        let breath_shoulder = (breath_expand - 0.5) * 0.016;
        let idle_arm_l = -0.016 * (now * 0.72 + 0.3).sin() - breath_shoulder;
        let idle_arm_r = 0.015 * (now * 0.64 + 1.5).sin() + breath_shoulder;
        let arm_k = 1.0 - (-dt / 0.19).exp();
        self.prev_arm_left = self.arm_left;
        self.prev_arm_right = self.arm_right;
        self.arm_left += ((idle_arm_l + beat_arm_l + talk_arm_l + g_arm_l + ag_arm_l).clamp(-0.085, 0.085) - self.arm_left) * arm_k;
        self.arm_right += ((idle_arm_r + beat_arm_r + talk_arm_r + g_arm_r + ag_arm_r).clamp(-0.085, 0.085) - self.arm_right) * arm_k;
        // Second-order spring physics for hair, skirt, cloak, ribbon, and wide sleeves
        let head_ang_vel = (self.head_angle - self.prev_head_angle) / dt;
        let body_ang_vel = (self.body_angle - self.prev_body_angle) / dt;
        let arm_l_vel = (self.arm_left - self.prev_arm_left) / dt;
        let arm_r_vel = (self.arm_right - self.prev_arm_right) / dt;
        let breeze = 0.011 * (now * 1.12).sin() + 0.0055 * (now * 2.15 + 0.9).sin() + 0.003 * (now * 0.47 + 2.1).sin();
        let cloak_breeze = 0.016 * (now * 0.78 - 0.4).sin() + 0.0085 * (now * 1.54 + 0.6).sin() + 0.004 * (now * 0.36 + 1.8).sin();
        let fast_breeze = 0.013 * (now * 1.75 + 0.5).sin() + 0.0065 * (now * 3.10 + 1.2).sin();

        let hair_target = -self.head_angle * 0.48 - head_ang_vel * 0.045 + breeze;
        let hair_acc = (hair_target - self.hair_pos) * 34.0 - self.hair_vel * 7.6;
        self.hair_vel += hair_acc * dt;
        self.hair_pos += self.hair_vel * dt;

        let skirt_target = -self.body_angle * 0.55 - body_ang_vel * 0.06 + breeze * 0.85;
        let skirt_acc = (skirt_target - self.skirt_pos) * 26.0 - self.skirt_vel * 6.2;
        self.skirt_vel += skirt_acc * dt;
        self.skirt_pos += self.skirt_vel * dt;

        // Heavy witch cloak / robe: slower, deeper pendulum inertia and richer air drift
        let cloak_target = -self.body_angle * 0.72 - body_ang_vel * 0.085 + cloak_breeze;
        let cloak_acc = (cloak_target - self.cloak_pos) * 16.5 - self.cloak_vel * 4.4;
        self.cloak_vel += cloak_acc * dt;
        self.cloak_pos += self.cloak_vel * dt;

        // Light ribbons / ties: snappier flutter trailing head & upper torso
        let ribbon_target = -self.head_angle * 0.58 - head_ang_vel * 0.065 + fast_breeze;
        let ribbon_acc = (ribbon_target - self.ribbon_pos) * 44.0 - self.ribbon_vel * 6.4;
        self.ribbon_vel += ribbon_acc * dt;
        self.ribbon_pos += self.ribbon_vel * dt;

        // Wide sleeves trail their respective shoulder bone swing
        let sleeve_l_target = -arm_l_vel * 0.075 - body_ang_vel * 0.035 + breeze * 0.7;
        let sleeve_l_acc = (sleeve_l_target - self.sleeve_l_pos) * 30.0 - self.sleeve_l_vel * 6.8;
        self.sleeve_l_vel += sleeve_l_acc * dt;
        self.sleeve_l_pos += self.sleeve_l_vel * dt;

        let sleeve_r_target = -arm_r_vel * 0.075 - body_ang_vel * 0.035 + breeze * 0.7;
        let sleeve_r_acc = (sleeve_r_target - self.sleeve_r_pos) * 30.0 - self.sleeve_r_vel * 6.8;
        self.sleeve_r_vel += sleeve_r_acc * dt;
        self.sleeve_r_pos += self.sleeve_r_vel * dt;

        let obj_target = (self.skirt_pos * 0.95 + self.body_angle * 0.35).clamp(-0.045, 0.045);
        self.object_angle += (obj_target - self.object_angle) * (1.0 - (-dt / 0.24).exp());

        // Mouth smoothing: snappy & authoritative when driven by live audio; smooth pulse for muted text fallback
        let target_open = active_speech_mouth.clamp(0.0, 0.92);
        let mouth_tau = if audio_authoritative {
            if target_open > self.mouth_open { 0.014 } else { 0.030 }
        } else if target_open > self.mouth_open {
            0.034
        } else {
            0.064
        };
        self.mouth_open += (target_open - self.mouth_open) * (1.0 - (-dt / mouth_tau).exp());

        let mood_bias = mouth_form_bias_for_mood(&self.active_mood);
        let target_form = if active_speech_mouth > 0.03 {
            (active_speech_form * 0.88 + mood_bias * 0.20).clamp(-1.0, 1.0)
        } else {
            mood_bias.clamp(-1.0, 1.0)
        };
        let form_tau = if audio_authoritative { 0.032 } else { 0.070 };
        self.mouth_form += (target_form - self.mouth_form) * (1.0 - (-dt / form_tau).exp());

        let target_smile = (mouth_smile_for_mood(&self.active_mood)
            + if g_squint > 0.1 { 0.45 } else { 0.0 }
            + ag_smile)
        .clamp(-1.0, 1.0);
        self.mouth_smile += (target_smile - self.mouth_smile) * (1.0 - (-dt / 0.18).exp());

        let mouth_vowel = classify_mouth_vowel(self.mouth_open, self.mouth_form);

        MotionFrame {
            breath_expand,
            body_angle: self.body_angle,
            head_angle: self.head_angle,
            head_turn_x: self.head_turn_x,
            head_turn_y: self.head_turn_y,
            head_y,
            body_y,
            blink_left,
            blink_right,
            gaze_x: self.gaze_x,
            gaze_y: self.gaze_y,
            hair_sway_front: (self.hair_pos * 0.78).clamp(-0.048, 0.048),
            hair_sway_back: (self.hair_pos * 1.32).clamp(-0.072, 0.072),
            skirt_sway: self.skirt_pos.clamp(-0.032, 0.032),
            cloak_sway: self.cloak_pos.clamp(-0.064, 0.064),
            ribbon_sway: self.ribbon_pos.clamp(-0.078, 0.078),
            sleeve_sway_left: self.sleeve_l_pos.clamp(-0.042, 0.042),
            sleeve_sway_right: self.sleeve_r_pos.clamp(-0.042, 0.042),
            arm_left_angle: self.arm_left,
            arm_right_angle: self.arm_right,
            object_angle: self.object_angle,
            expression: self.expression,
            mouth_open: self.mouth_open,
            mouth_form: self.mouth_form,
            mouth_smile: self.mouth_smile,
            mouth_vowel,
            eye_variant: resolve_eye_variant_for_mood(&self.active_mood),
            blush_intensity: self.residual_blush,
            stage_zoom: self.stage_zoom,
            time: now,
        }
    }

    fn pick_next_idle_beat(&mut self) -> (IdleBeatKind, f32) {
        let mut pool: Vec<(IdleBeatKind, f32)> = match self.posture {
            AmbientPosture::LateNightDrowsy => vec![
                (IdleBeatKind::GentleSighSettle, 4.0),
                (IdleBeatKind::HeadTiltCurious, 3.6),
            ],
            AmbientPosture::FocusedAccompany => vec![
                (IdleBeatKind::HeadTiltCurious, 3.2),
                (IdleBeatKind::GentleSighSettle, 3.5),
                (IdleBeatKind::ArmAdjust, 2.8),
            ],
            _ => vec![
                (IdleBeatKind::HeadTiltCurious, 3.2),
                (IdleBeatKind::GentleSighSettle, 3.6),
                (IdleBeatKind::LookAroundGlance, 3.8),
                (IdleBeatKind::HappySwayHum, 4.2),
                (IdleBeatKind::ArmAdjust, 2.9),
                (IdleBeatKind::WinkTease, 1.9),
            ],
        };
        if is_happy_mood(&self.active_mood) {
            pool.push((IdleBeatKind::WinkTease, 1.9));
            pool.push((IdleBeatKind::HappySwayHum, 4.2));
        }
        let filtered: Vec<_> = pool
            .iter()
            .copied()
            .filter(|(k, _)| *k != self.beat_last_kind)
            .collect();
        let choices = if filtered.is_empty() { &pool } else { &filtered };
        let idx = ((self.rng.next_f32() * choices.len() as f32) as usize).min(choices.len() - 1);
        choices[idx]
    }
}

fn organic_breath_wave(phase01: f32) -> f32 {
    let u = ((phase01 % 1.0) + 1.0) % 1.0;
    if u < 0.38 {
        let t = u / 0.38;
        return 0.5 - 0.5 * (PI * t.powf(0.92)).cos();
    }
    if u < 0.48 {
        let t = (u - 0.38) / 0.10;
        return 1.0 - 0.04 * (t * t);
    }
    let t = (u - 0.48) / 0.52;
    0.96 * (0.5 + 0.5 * (PI * t.powf(0.88)).cos())
}

fn smooth_bell(progress01: f32, attack: f32, release: f32) -> f32 {
    let p = progress01.clamp(0.0, 1.0);
    if p < attack {
        let t = p / attack;
        return t * t * (3.0 - 2.0 * t);
    }
    if p > 1.0 - release {
        let t = (1.0 - p) / release;
        return t * t * (3.0 - 2.0 * t);
    }
    1.0
}

pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(0.0001)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Evaluate world-space 2D affine transforms for every bone into a caller-provided scratch buffer
/// (zero heap allocations on steady-state frames).
pub fn evaluate_bone_world_matrices_into(
    outfit: &LoadedOutfit,
    motion: &MotionFrame,
    offset_x: f32,
    offset_y: f32,
    scale: f32,
    viewport_h: f32,
    world: &mut Vec<Mat2D>,
) {
    let feet_pivot_x = offset_x + outfit.bounds.center_x * scale;
    let feet_pivot_y = offset_y + outfit.bounds.max_y * scale;
    let (neck_pivot_x, _neck_pivot_y) = if let Some([fx, fy, fw, fh]) = outfit.face_rect {
        (offset_x + (fx + fw * 0.5) * scale, offset_y + (fy + fh * 0.96) * scale)
    } else {
        (feet_pivot_x, offset_y + (outfit.bounds.min_y + outfit.bounds.height * 0.24) * scale)
    };

    let zoom_mat = if (motion.stage_zoom - 1.0).abs() > 0.002 {
        let cam_y = outfit
            .face_rect
            .map(|[_, fy, _, fh]| offset_y + (fy + fh * 0.65) * scale)
            .unwrap_or(viewport_h * 0.38);
        Mat2D::scale_around(neck_pivot_x, cam_y, motion.stage_zoom, motion.stage_zoom)
    } else {
        Mat2D::IDENTITY
    };

    let breath_scale_y = 1.0 + motion.breath_expand * 0.0068;
    let breath_scale_x = 1.0 + motion.breath_expand * 0.0028;
    let rel_head_y = (motion.head_y - motion.body_y)
        .clamp(-outfit.face_height * 0.009, outfit.face_height * 0.045);

    world.clear();
    if world.capacity() < outfit.bones.len() {
        world.reserve(outfit.bones.len() - world.capacity());
    }
    for bone in &outfit.bones {
        let parent_mat = match bone.parent_idx {
            Some(pidx) if pidx < world.len() => world[pidx],
            _ => zoom_mat,
        };
        let px = offset_x + bone.pivot[0] * scale;
        let py = offset_y + bone.pivot[1] * scale;
        let local = match bone.kind {
            BoneKind::Root => Mat2D::rotate_around(px, py, motion.body_angle),
            BoneKind::Torso => Mat2D::scale_around(feet_pivot_x, feet_pivot_y, breath_scale_x, breath_scale_y)
                .mul(Mat2D::translate(0.0, motion.body_y * scale)),
            BoneKind::Waist => Mat2D::rotate_around(px, py, motion.skirt_sway * 0.55),
            BoneKind::Neck => Mat2D::translate(0.0, rel_head_y * scale)
                .mul(Mat2D::rotate_around(px, py, motion.head_angle)),
            BoneKind::Head => Mat2D::IDENTITY,
            BoneKind::ArmLeft => Mat2D::rotate_around(px, py, motion.arm_left_angle),
            BoneKind::ArmRight => Mat2D::rotate_around(px, py, motion.arm_right_angle),
            BoneKind::ForearmLeft | BoneKind::ForearmRight => Mat2D::IDENTITY,
            BoneKind::Prop | BoneKind::Accessory | BoneKind::Custom => {
                Mat2D::rotate_around(px, py, motion.object_angle)
            }
        };
        world.push(parent_mat.mul(local));
    }
}

/// Evaluate world-space 2D affine transforms for every bone in topological (parent-before-child) order.
pub fn evaluate_bone_world_matrices(
    outfit: &LoadedOutfit,
    motion: &MotionFrame,
    offset_x: f32,
    offset_y: f32,
    scale: f32,
    viewport_h: f32,
) -> Vec<Mat2D> {
    let mut world = Vec::with_capacity(outfit.bones.len());
    evaluate_bone_world_matrices_into(
        outfit, motion, offset_x, offset_y, scale, viewport_h, &mut world,
    );
    world
}

/// Compute `(scale, offset_x, offset_y)` for placing `outfit` inside `char_viewport = [vx, vy, vw, vh]`.
pub fn compute_stage_viewport_layout(
    outfit: &LoadedOutfit,
    char_viewport: [f32; 4],
) -> (f32, f32, f32) {
    let [vx, vy, viewport_w, viewport_h] = char_viewport;
    let padding = 0.04;
    let scale = ((viewport_w * (1.0 - padding)) / outfit.bounds.width.max(1.0))
        .min((viewport_h * (1.0 - padding)) / outfit.bounds.height.max(1.0));
    let offset_x = vx + viewport_w * 0.5 - outfit.bounds.center_x * scale;
    let offset_y = vy + viewport_h * 0.5 - outfit.bounds.center_y * scale;
    (scale, offset_x, offset_y)
}

fn find_eye_variant_zero_alloc<'a>(
    outfit: &'a LoadedOutfit,
    variant: &str,
    is_left: bool,
) -> Option<&'a crate::layout::VariantSprite> {
    let side = if is_left { "left" } else { "right" };
    for (k, v) in &outfit.eye_variants {
        if let Some(rest) = k.strip_prefix(variant) {
            if rest.as_bytes().first() == Some(&b':') && &rest[1..] == side {
                return Some(v);
            }
        }
    }
    None
}

/// Compute hierarchical FK transform, expression adjustments, mouth/eye/blush variant swap & soft-mesh bend
/// inside a character sub-rectangle `[vx, vy, vw, vh]` of the render target.
pub fn compute_layer_draw(
    outfit: &LoadedOutfit,
    layer: &PreparedLayer,
    motion: &MotionFrame,
    char_viewport: [f32; 4],
) -> LayerDrawParams {
    let (scale, offset_x, offset_y) = compute_stage_viewport_layout(outfit, char_viewport);
    let bone_world = evaluate_bone_world_matrices(
        outfit,
        motion,
        offset_x,
        offset_y,
        scale,
        char_viewport[3],
    );
    compute_layer_draw_with_bones(outfit, layer, motion, &bone_world, scale, offset_x, offset_y)
}

/// Zero-allocation per-layer draw computation reusing pre-evaluated frame `bone_world` matrices.
pub fn compute_layer_draw_with_bones(
    outfit: &LoadedOutfit,
    layer: &PreparedLayer,
    motion: &MotionFrame,
    bone_world: &[Mat2D],
    scale: f32,
    offset_x: f32,
    offset_y: f32,
) -> LayerDrawParams {

    let f = &layer.flags;
    let focus_depth = 0.55;
    let shift_x = (focus_depth - layer.shift_depth) * 4.5 * (motion.gaze_x * 0.65);
    let shift_y = (focus_depth - layer.shift_depth) * 3.0 * (motion.gaze_y * 0.65);

    let (turn_px, turn_py) = if f.is_face_feature {
        (motion.head_turn_x * 3.4 * scale, motion.head_turn_y * 2.1 * scale)
    } else if f.is_front_hair || f.is_headwear {
        (motion.head_turn_x * 4.2 * scale, motion.head_turn_y * 2.4 * scale)
    } else if f.is_ear || f.is_back_hair {
        (-motion.head_turn_x * 2.4 * scale, -motion.head_turn_y * 1.2 * scale)
    } else {
        (0.0, 0.0)
    };

    let mut dx = offset_x + (layer.x + shift_x) * scale + turn_px;
    let mut dy = offset_y + (layer.y + shift_y) * scale + turn_py;
    let mut dw = layer.width * scale;
    let mut dh = layer.height * scale;

    let eye_close = if f.is_left { motion.blink_left } else { motion.blink_right };
    if f.is_eyebrow {
        let brow_y = if f.is_left {
            motion.expression.brow_left_y
        } else {
            motion.expression.brow_right_y
        };
        dy += brow_y * outfit.face_height * scale;
        dy += eye_close * outfit.face_height * 0.014 * scale;
    }

    let active_eye_variant_sprite = if f.is_eye && motion.eye_variant != "normal" {
        find_eye_variant_zero_alloc(outfit, motion.eye_variant, f.is_left)
    } else {
        None
    };

    let mut alpha = if layer.is_blush_variant {
        (motion.blush_intensity * outfit.blush_max_opacity).clamp(0.0, 1.0)
    } else if !layer.visible_by_default {
        0.0
    } else {
        layer.opacity
    };

    if f.is_eye {
        let open_ratio = if f.is_left {
            motion.expression.eye_left_open
        } else {
            motion.expression.eye_right_open
        };
        let close = eye_close.clamp(0.0, 1.0);
        let orig_dy = dy;
        let orig_dh = dh;
        if let Some(variant_sprite) = active_eye_variant_sprite {
            match outfit.eye_variant_mode {
                EyeVariantMode::Composite => {
                    if f.is_iris || f.is_eye_white {
                        alpha = 0.0;
                    } else if f.is_eyelash {
                        let cx = dx + dw * 0.5;
                        let cy = orig_dy + orig_dh * 0.5;
                        dw = variant_sprite.crop_w * scale;
                        let var_h = variant_sprite.crop_h * scale;
                        dx = cx - dw * 0.5;
                        if motion.eye_variant == "closed_smug" {
                            dh = var_h;
                            dy = cy - dh * 0.5;
                        } else {
                            let base_top = cy - var_h * 0.5;
                            let lash_scale = (open_ratio * (1.0 - close * 0.68)).max(0.22);
                            dh = var_h * lash_scale;
                            dy = base_top + (var_h - dh) * 0.62;
                        }
                    }
                }
                EyeVariantMode::IrisOnly => {
                    if f.is_iris || f.is_eye_white {
                        alpha = layer.opacity * (1.0 - smoothstep(0.32, 0.78, close));
                        let lid_scale = (open_ratio * (1.0 - close * 0.42)).max(0.55);
                        let anchor_y = orig_dy + orig_dh * 0.62;
                        dh = orig_dh * lid_scale;
                        dy = anchor_y - dh * 0.62;
                        if f.is_iris {
                            dx += motion.gaze_x * (dw * 0.085).min(2.5 * scale);
                            dy += motion.gaze_y * (dh * 0.075).min(1.4 * scale);
                        }
                    } else if f.is_eyelash {
                        let lash_scale = (open_ratio * (1.0 - close * 0.68)).max(0.22);
                        let anchor_y = orig_dy + orig_dh * 0.68;
                        dh = orig_dh * lash_scale;
                        dy = anchor_y - dh * 0.52;
                    }
                }
            }
        } else if f.is_iris || f.is_eye_white {
            alpha = layer.opacity * (1.0 - smoothstep(0.32, 0.78, close));
            let lid_scale = (open_ratio * (1.0 - close * 0.42)).max(0.55);
            let anchor_y = orig_dy + orig_dh * 0.62;
            dh = orig_dh * lid_scale;
            dy = anchor_y - dh * 0.62;
            if f.is_iris {
                dx += motion.gaze_x * (dw * 0.085).min(2.5 * scale);
                dy += motion.gaze_y * (dh * 0.075).min(1.4 * scale);
            }
        } else if f.is_eyelash {
            let lash_scale = (open_ratio * (1.0 - close * 0.68)).max(0.22);
            let anchor_y = orig_dy + orig_dh * 0.68;
            dh = orig_dh * lash_scale;
            dy = anchor_y - dh * 0.52;
        }
    }

    let mut mat = bone_world
        .get(layer.bone_idx)
        .copied()
        .unwrap_or(Mat2D::IDENTITY);

    // Local eyebrow expression tilt around the eyebrow center
    if f.is_eyebrow {
        let tilt = if f.is_left {
            motion.expression.brow_left_tilt
        } else {
            motion.expression.brow_right_tilt
        };
        if tilt.abs() > 0.001 {
            mat = mat.mul(Mat2D::rotate_around(dx + dw * 0.5, dy + dh * 0.5, tilt));
        }
    }

    let mut mouth_overlay = None;
    if f.is_mouth && motion.mouth_open >= 0.045 {
        let variant_key = resolve_mouth_variant_key(motion.mouth_vowel, motion.mouth_open, motion.mouth_smile);
        if let Some(sprite) = outfit.mouth_variants.get(variant_key) {
            let blend = smoothstep(0.045, 0.20, motion.mouth_open);
            alpha = layer.opacity * (1.0 - blend);
            mouth_overlay = Some(build_mouth_overlay(
                variant_key,
                sprite,
                dx,
                dy,
                dw,
                dh,
                scale * 0.84,
                mat,
                outfit.face_rest_roll,
                blend * layer.opacity,
            ));
        }
    }

    let eye_override_key = if active_eye_variant_sprite.is_some() {
        match outfit.eye_variant_mode {
            EyeVariantMode::Composite if f.is_eyelash => Some((motion.eye_variant, f.is_left)),
            EyeVariantMode::IrisOnly if f.is_iris => Some((motion.eye_variant, f.is_left)),
            _ => None,
        }
    } else {
        None
    };

    let (soft_bend, pin_top_v, flutter_gain) = match layer.deformer {
        DeformerSpec::SoftStrip {
            channel,
            pin_top_v,
            sway_gain,
            flutter_gain,
        } => {
            let base = match channel {
                SoftChannel::HairFront | SoftChannel::Headwear => motion.hair_sway_front,
                SoftChannel::HairBack => motion.hair_sway_back,
                SoftChannel::Skirt => motion.skirt_sway,
                SoftChannel::Cloak => motion.cloak_sway,
                SoftChannel::Sleeve => match layer.side {
                    LayerSide::Left => motion.sleeve_sway_left,
                    LayerSide::Right => motion.sleeve_sway_right,
                    LayerSide::Center => (motion.sleeve_sway_left + motion.sleeve_sway_right) * 0.5,
                },
                SoftChannel::Ribbon => motion.ribbon_sway,
            };
            (
                base * sway_gain,
                pin_top_v.clamp(0.0, 0.95),
                flutter_gain.clamp(0.0, 3.0),
            )
        }
        _ => (0.0, 0.0, 0.0),
    };

    LayerDrawParams {
        matrix: mat,
        rect: [dx, dy, dw, dh],
        alpha,
        soft_bend,
        wind_phase: motion.time * 2.1 + layer.z_index as f32 * 0.37,
        pin_top_v,
        flutter_gain,
        mouth_overlay,
        eye_override_key,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_mouth_overlay(
    variant_key: &'static str,
    sprite: &VariantSprite,
    dx: f32,
    dy: f32,
    dw: f32,
    dh: f32,
    scale: f32,
    head_mat: Mat2D,
    face_rest_roll: f32,
    alpha: f32,
) -> MouthOverlayDraw {
    let full_w = sprite.natural_width * scale;
    let full_h = sprite.natural_height * scale;
    let cx = dx + dw * 0.5;
    let cy = dy + dh * 0.5;
    let ox = cx - full_w * 0.5 + sprite.crop_x * scale;
    let oy = cy - full_h * 0.5 + sprite.crop_y * scale;
    let ow = sprite.crop_w * scale;
    let oh = sprite.crop_h * scale;
    let matrix = if face_rest_roll.abs() > 0.001 {
        head_mat.mul(Mat2D::rotate_around(cx, cy, face_rest_roll))
    } else {
        head_mat
    };
    MouthOverlayDraw {
        variant_key,
        matrix,
        rect: [ox, oy, ow, oh],
        alpha,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motion_steps_stay_bounded_trigger_blink_and_mood_inertia() {
        let mut motion = StageMotion::default();
        motion.set_mood("Embarrassed");
        motion.trigger_motion("Tap");
        motion.push_speech_text("你好呀，我是灰之魔女伊蕾娜！");
        motion.set_cursor_normalized(0.5, -0.3, true);
        let mut max_blink = 0.0f32;
        let mut max_mouth = 0.0f32;
        for _ in 0..300 {
            let f = motion.step(1.0 / 60.0);
            assert!(f.breath_expand.is_finite());
            assert!(f.hair_sway_back.abs() < 0.25);
            max_blink = max_blink.max(f.blink_left.max(f.blink_right));
            max_mouth = max_mouth.max(f.mouth_open);
        }
        assert_eq!(motion.active_mood(), "Embarrassed");
        assert!(max_blink > 0.80, "expected natural blink within 5 seconds");
        assert!(max_mouth > 0.20, "expected text syllable lip-sync mouth movement");
    }

    #[test]
    fn mouth_variant_resolution_handles_smile_pout_and_vowels() {
        assert_eq!(resolve_mouth_variant_key(MouthVowel::Closed, 0.0, 0.8), "smile");
        assert_eq!(resolve_mouth_variant_key(MouthVowel::Closed, 0.0, -0.6), "pout");
        assert_eq!(resolve_mouth_variant_key(MouthVowel::Closed, 0.0, 0.1), "closed");
        assert_eq!(resolve_mouth_variant_key(MouthVowel::A, 0.4, 0.2), "a");
        assert_eq!(resolve_mouth_variant_key(MouthVowel::O, 0.6, 0.0), "o");
    }

    #[test]
    fn zone_touch_motions_inject_distinct_spring_impulses_and_retrigger_with_nonce() {
        let mut m = StageMotion::default();
        m.trigger_motion("touch_skirt#1");
        assert_eq!(m.active_motion, "touch_skirt");
        assert!(m.skirt_vel.abs() > 0.5, "skirt touch must kick skirt spring velocity");
        assert!(m.residual_blush >= 0.7);

        let frame = m.step(1.0 / 30.0);
        assert!(frame.skirt_sway.abs() > 0.005);

        m.trigger_motion("touch_chest#2");
        assert_eq!(m.active_motion, "touch_chest");
        assert!(m.residual_blush >= 0.85);
        assert!(m.hair_vel.abs() > 0.5);
    }

    #[test]
    fn living_physics_supports_cursor_brush_drag_inertia_and_post_touch_afterglow() {
        let mut m = StageMotion::default();
        m.apply_cursor_brush(1.2, 0.0, 0.45);
        assert!(m.skirt_vel > 0.15, "skirt brush should move skirt spring");

        m.apply_drag_velocity(1.4, 0.0, 1.0 / 60.0);
        assert!(m.drag_sway_x.abs() > 0.002);
        m.apply_drag_velocity(0.0, 0.0, 1.0 / 60.0);
        assert!(m.drag_crouch_y > 4.0, "releasing drag should trigger soft landing crouch");

        m.trigger_motion("touch_skirt#1");
        for _ in 0..120 {
            m.step(1.0 / 60.0);
        }
        assert_eq!(m.afterglow_kind, TouchAfterglow::ShyGuarded);
        assert!(m.afterglow_remaining > 4.0);
        // Quiet-idle adaptive frame pacing: active during hover/touch, settles cleanly.
        let mut quiet = StageMotion::default();
        for _ in 0..180 {
            quiet.step(1.0 / 60.0);
        }
        quiet.set_cursor_normalized(0.0, 0.0, true);
        assert!(quiet.needs_high_refresh(0.0), "hovering must demand full refresh rate");
        quiet.set_cursor_normalized(0.0, 0.0, false);
        quiet.trigger_motion("touch_head#1");
        assert!(quiet.needs_high_refresh(0.0), "active touch gesture must demand full refresh rate");
        assert!(m.residual_blush > 0.25);
    }

    #[test]
    fn full_eye_variants_swap_eyelash_and_hide_sclera_and_iris_without_ghosting() {
        use crate::layout::{
            BlendMode, BoneKind, CharacterBounds, DeformerSpec, EyeVariantMode, HitZoneKind,
            LayerFlags, LayerRole, LayerSide, LoadedOutfit, PreparedLayer, RigBone, VariantSprite,
        };
        use std::collections::HashMap;

        let bones = vec![
            RigBone { id: "feet".into(), parent_idx: None, pivot: [832.0, 2496.0], kind: BoneKind::Root },
            RigBone { id: "torso".into(), parent_idx: Some(0), pivot: [832.0, 900.0], kind: BoneKind::Torso },
            RigBone { id: "neck".into(), parent_idx: Some(1), pivot: [833.0, 616.0], kind: BoneKind::Neck },
            RigBone { id: "head".into(), parent_idx: Some(2), pivot: [833.0, 616.0], kind: BoneKind::Head },
            RigBone { id: "shoulder_l".into(), parent_idx: Some(1), pivot: [1028.0, 728.0], kind: BoneKind::ArmLeft },
        ];

        let mk_layer = |id: &str,
                        role: LayerRole,
                        side: LayerSide,
                        bone_idx: usize,
                        x: f32,
                        y: f32,
                        w: f32,
                        h: f32,
                        z: i32,
                        visible: bool,
                        is_blush: bool| PreparedLayer {
            id: id.into(),
            name: id.into(),
            filename: format!("{id}.png"),
            x,
            y,
            width: w,
            height: h,
            z_index: z,
            shift_depth: 0.35,
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            role,
            side,
            bone_idx,
            hit_zone: HitZoneKind::Cheek,
            deformer: DeformerSpec::None,
            visible_by_default: visible,
            is_blush_variant: is_blush,
            flags: LayerFlags::from_rig(role, side, &DeformerSpec::None),
            mips: Vec::new(),
        };

        let eyewhite = mk_layer("eyewhite-l", LayerRole::Eyewhite, LayerSide::Left, 3, 853.0, 459.0, 88.0, 69.0, 28, true, false);
        let irides = mk_layer("irides-l", LayerRole::Iris, LayerSide::Left, 3, 860.0, 456.0, 70.0, 72.0, 30, true, false);
        let highlight = mk_layer("irides_highlight-l", LayerRole::IrisHighlight, LayerSide::Left, 3, 859.0, 468.0, 44.0, 40.0, 32, true, false);
        let eyelash = mk_layer("eyelash-l", LayerRole::Eyelash, LayerSide::Left, 3, 846.0, 447.0, 111.0, 81.0, 34, true, false);
        let blush = mk_layer("blush", LayerRole::Blush, LayerSide::Center, 3, 719.0, 482.0, 237.0, 98.0, 26, false, true);
        let arm_hand = mk_layer("arm_hand_l", LayerRole::Arm, LayerSide::Left, 4, 932.0, 656.0, 532.0, 806.0, 9, true, false);
        let sleeve_front = mk_layer("arm_sleeve_front_l", LayerRole::Sleeve, LayerSide::Left, 4, 950.0, 684.0, 472.0, 840.0, 17, true, false);
        let sleeve_back = mk_layer("arm_sleeve_back_l", LayerRole::Sleeve, LayerSide::Left, 4, 1086.0, 1144.0, 336.0, 380.0, 5, true, false);

        let mut eye_variants = HashMap::new();
        eye_variants.insert(
            "closed_smug:left".to_string(),
            VariantSprite {
                filename: "assets/eye/closed_smug_left.png".to_string(),
                natural_width: 107.0,
                natural_height: 55.0,
                crop_x: 0.0,
                crop_y: 0.0,
                crop_w: 107.0,
                crop_h: 55.0,
                mips: Vec::new(),
            },
        );

        let outfit = LoadedOutfit {
            avatar_id: "classic".to_string(),
            model_name: "经典".to_string(),
            canvas_width: 1664.0,
            canvas_height: 2496.0,
            bounds: CharacterBounds {
                min_x: 157.0,
                max_x: 1508.0,
                min_y: 0.0,
                max_y: 2496.0,
                width: 1351.0,
                height: 2496.0,
                center_x: 832.5,
                center_y: 1248.0,
            },
            face_rect: Some([700.0, 301.0, 267.0, 329.0]),
            face_height: 329.0,
            face_rest_roll: 0.0,
            bones,
            layers: vec![
                eyewhite.clone(),
                irides.clone(),
                highlight.clone(),
                eyelash.clone(),
                blush.clone(),
                arm_hand.clone(),
                sleeve_front.clone(),
                sleeve_back.clone(),
            ],
            mouth_variants: HashMap::new(),
            eye_variant_mode: EyeVariantMode::Composite,
            eye_variants,
            blush_max_opacity: 0.9,
            total_texture_bytes: 0,
        };

        let mut frame = StageMotion::default().step(1.0 / 60.0);
        frame.eye_variant = "closed_smug";
        frame.blink_left = 0.0;
        frame.arm_left_angle = 0.08;
        frame.blush_intensity = 0.75;
        let vp = [0.0, 0.0, 1000.0, 1000.0];

        let ew_draw = compute_layer_draw(&outfit, &eyewhite, &frame, vp);
        let ir_draw = compute_layer_draw(&outfit, &irides, &frame, vp);
        let hl_draw = compute_layer_draw(&outfit, &highlight, &frame, vp);
        let el_draw = compute_layer_draw(&outfit, &eyelash, &frame, vp);
        let bl_draw = compute_layer_draw(&outfit, &blush, &frame, vp);

        assert_eq!(ew_draw.alpha, 0.0, "eyewhite must hide under full-eye variant");
        assert_eq!(ir_draw.alpha, 0.0, "irides must hide under full-eye variant");
        assert_eq!(hl_draw.alpha, 0.0, "irides_highlight must hide under full-eye variant");
        assert_eq!(el_draw.eye_override_key, Some(("closed_smug", true)));
        assert!(el_draw.alpha > 0.99);
        assert!((bl_draw.alpha - 0.675).abs() < 0.01, "artist blush must track blush_intensity");
        let aspect = el_draw.rect[2] / el_draw.rect[3];
        assert!((aspect - (107.0 / 55.0)).abs() < 0.02, "unexpected aspect {aspect}");

        // Shared shoulder FK invariant: arm_hand, sleeve_front, and sleeve_back MUST share the
        // exact same world transform matrix so sleeves never tear away from cuffs!
        let hand_draw = compute_layer_draw(&outfit, &arm_hand, &frame, vp);
        let sf_draw = compute_layer_draw(&outfit, &sleeve_front, &frame, vp);
        let sb_draw = compute_layer_draw(&outfit, &sleeve_back, &frame, vp);
        assert!((hand_draw.matrix.tx - sf_draw.matrix.tx).abs() < 1e-4);
        assert!((hand_draw.matrix.ty - sf_draw.matrix.ty).abs() < 1e-4);
        assert!((hand_draw.matrix.tx - sb_draw.matrix.tx).abs() < 1e-4);
        assert!((hand_draw.matrix.ty - sb_draw.matrix.ty).abs() < 1e-4);
        assert!((hand_draw.matrix.a - sb_draw.matrix.a).abs() < 1e-5);
    }

    #[test]
    fn audio_lip_sync_responds_rapidly_tracks_vowel_form_and_suppresses_text_fallback() {
        let mut m = StageMotion::default();
        // Queue synthetic text syllables, then immediately switch to active audio
        m.push_speech_text("こんにちは、灰の魔女イレイナです");
        assert!(!m.syllables.is_empty());

        // Even during an inter-word silence (open = 0) while audio_active = true, text must NOT hijack the mouth
        let paused = m.step_with_audio_state(1.0 / 60.0, MouthShapeFrame { open: 0.0, form: 0.0 }, true);
        assert!(m.syllables.is_empty(), "active audio must clear synthetic text syllables");
        assert!(paused.mouth_open < 0.02, "mouth should stay closed during active audio pause");

        // Rapid audio attack: within 2 frames (33ms) of a loud vowel, mouth_open should already exceed 0.65
        let mut frame = paused;
        for _ in 0..2 {
            frame = m.step_with_audio_state(
                1.0 / 60.0,
                MouthShapeFrame { open: 0.85, form: -0.75 },
                true,
            );
        }
        assert!(
            frame.mouth_open > 0.65,
            "audio attack must be snappy (got {})",
            frame.mouth_open
        );
        assert!(
            frame.mouth_form < -0.35,
            "rounded o/u vowel form should propagate quickly (got {})",
            frame.mouth_form
        );
        assert_eq!(frame.mouth_vowel, MouthVowel::O);

        // Rapid release: within 4 frames (66ms) of silence, mouth should close sharply
        for _ in 0..4 {
            frame = m.step_with_audio_state(1.0 / 60.0, MouthShapeFrame { open: 0.0, form: 0.0 }, true);
        }
        assert!(
            frame.mouth_open < 0.15,
            "audio release must not lag open (got {})",
            frame.mouth_open
        );
    }

    #[test]
    fn partitioned_soft_strip_channels_and_pin_top_v_propagate_for_cloak_and_ribbon() {
        use crate::layout::{
            BlendMode, BoneKind, CharacterBounds, DeformerSpec, EyeVariantMode, HitZoneKind,
            LayerFlags, LayerRole, LayerSide, LoadedOutfit, PreparedLayer, RigBone, SoftChannel,
        };
        use std::collections::HashMap;

        let bones = vec![
            RigBone { id: "feet".into(), parent_idx: None, pivot: [832.0, 2496.0], kind: BoneKind::Root },
            RigBone { id: "torso".into(), parent_idx: Some(0), pivot: [832.0, 900.0], kind: BoneKind::Torso },
        ];
        let cloak_def = DeformerSpec::SoftStrip {
            channel: SoftChannel::Cloak,
            pin_top_v: 0.34,
            sway_gain: 0.90,
            flutter_gain: 0.80,
        };
        let ribbon_def = DeformerSpec::SoftStrip {
            channel: SoftChannel::Ribbon,
            pin_top_v: 0.08,
            sway_gain: 1.15,
            flutter_gain: 0.95,
        };
        let cloak_layer = PreparedLayer {
            id: "topwear_robe_front".into(),
            name: "topwear_robe_front".into(),
            filename: "cloak.png".into(),
            x: 300.0,
            y: 650.0,
            width: 1050.0,
            height: 1500.0,
            z_index: 12,
            shift_depth: 0.5,
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            role: LayerRole::Cloak,
            side: LayerSide::Center,
            bone_idx: 1,
            hit_zone: HitZoneKind::Chest,
            deformer: cloak_def.clone(),
            visible_by_default: true,
            is_blush_variant: false,
            flags: LayerFlags::from_rig(LayerRole::Cloak, LayerSide::Center, &cloak_def),
            mips: Vec::new(),
        };
        let ribbon_layer = PreparedLayer {
            id: "hat_ribbon".into(),
            name: "hat_ribbon".into(),
            filename: "ribbon.png".into(),
            x: 600.0,
            y: 200.0,
            width: 240.0,
            height: 360.0,
            z_index: 40,
            shift_depth: 0.4,
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            role: LayerRole::Accessory,
            side: LayerSide::Center,
            bone_idx: 1,
            hit_zone: HitZoneKind::Head,
            deformer: ribbon_def.clone(),
            visible_by_default: true,
            is_blush_variant: false,
            flags: LayerFlags::from_rig(LayerRole::Accessory, LayerSide::Center, &ribbon_def),
            mips: Vec::new(),
        };
        let outfit = LoadedOutfit {
            avatar_id: "classic".into(),
            model_name: "经典".into(),
            canvas_width: 1664.0,
            canvas_height: 2496.0,
            bounds: CharacterBounds {
                min_x: 157.0,
                max_x: 1508.0,
                min_y: 0.0,
                max_y: 2496.0,
                width: 1351.0,
                height: 2496.0,
                center_x: 832.5,
                center_y: 1248.0,
            },
            face_rect: Some([700.0, 301.0, 267.0, 329.0]),
            face_height: 329.0,
            face_rest_roll: 0.0,
            bones,
            layers: vec![cloak_layer.clone(), ribbon_layer.clone()],
            mouth_variants: HashMap::new(),
            eye_variant_mode: EyeVariantMode::Composite,
            eye_variants: HashMap::new(),
            blush_max_opacity: 0.9,
            total_texture_bytes: 0,
        };

        let mut m = StageMotion::default();
        m.trigger_motion("touch_skirt");
        let mut frame = m.step(1.0 / 60.0);
        for _ in 0..8 {
            frame = m.step(1.0 / 60.0);
        }
        assert!(
            (frame.cloak_sway - frame.skirt_sway).abs() > 1e-4,
            "cloak spring should evolve independently from skirt spring"
        );
        let vp = [0.0, 0.0, 1000.0, 1000.0];
        let cloak_draw = compute_layer_draw(&outfit, &cloak_layer, &frame, vp);
        let ribbon_draw = compute_layer_draw(&outfit, &ribbon_layer, &frame, vp);
        assert!((cloak_draw.pin_top_v - 0.34).abs() < 1e-5);
        assert!((cloak_draw.flutter_gain - 0.80).abs() < 1e-5);
        assert!((cloak_draw.soft_bend - frame.cloak_sway * 0.90).abs() < 1e-5);
        assert!((ribbon_draw.pin_top_v - 0.08).abs() < 1e-5);
        assert!((ribbon_draw.flutter_gain - 0.95).abs() < 1e-5);
    }

    #[test]
    fn fk_head_never_detaches_from_neck_under_peak_breath_and_upward_gestures() {
        use crate::layout::{
            BlendMode, BoneKind, CharacterBounds, DeformerSpec, EyeVariantMode, HitZoneKind,
            LayerFlags, LayerRole, LayerSide, LoadedOutfit, PreparedLayer, RigBone,
        };
        use std::collections::HashMap;

        let bones = vec![
            RigBone { id: "feet".into(), parent_idx: None, pivot: [832.5, 2488.0], kind: BoneKind::Root },
            RigBone { id: "torso".into(), parent_idx: Some(0), pivot: [839.0, 888.0], kind: BoneKind::Torso },
            RigBone { id: "neck".into(), parent_idx: Some(1), pivot: [833.5, 616.84], kind: BoneKind::Neck },
            RigBone { id: "head".into(), parent_idx: Some(2), pivot: [833.5, 616.84], kind: BoneKind::Head },
        ];
        let mk = |id: &str, role: LayerRole, bone_idx: usize, y: f32, h: f32| PreparedLayer {
            id: id.into(),
            name: id.into(),
            filename: format!("{id}.png"),
            x: 700.0,
            y,
            width: 267.0,
            height: h,
            z_index: 10,
            shift_depth: 0.4,
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            role,
            side: LayerSide::Center,
            bone_idx,
            hit_zone: HitZoneKind::Cheek,
            deformer: DeformerSpec::None,
            visible_by_default: true,
            is_blush_variant: false,
            flags: LayerFlags::from_rig(role, LayerSide::Center, &DeformerSpec::None),
            mips: Vec::new(),
        };
        let neck_layer = mk("neck", LayerRole::Neck, 1, 578.0, 161.0);
        let face_layer = mk("face", LayerRole::Face, 3, 301.0, 329.0);
        let outfit = LoadedOutfit {
            avatar_id: "classic".into(),
            model_name: "经典".into(),
            canvas_width: 1664.0,
            canvas_height: 2496.0,
            bounds: CharacterBounds {
                min_x: 157.0,
                max_x: 1508.0,
                min_y: 0.0,
                max_y: 2488.0,
                width: 1351.0,
                height: 2488.0,
                center_x: 832.5,
                center_y: 1244.0,
            },
            face_rect: Some([700.0, 301.0, 267.0, 329.0]),
            face_height: 329.0,
            face_rest_roll: 0.0,
            bones,
            layers: vec![neck_layer.clone(), face_layer.clone()],
            mouth_variants: HashMap::new(),
            eye_variant_mode: EyeVariantMode::Composite,
            eye_variants: HashMap::new(),
            blush_max_opacity: 0.9,
            total_texture_bytes: 0,
        };

        let mut frame = StageMotion::default().step(1.0 / 60.0);
        frame.breath_expand = 1.45;
        frame.body_y = -8.5;
        frame.head_y = -18.0; // Extreme upward gesture pull
        frame.head_angle = 0.0;
        frame.body_angle = 0.0;
        frame.head_turn_y = 0.0;
        frame.gaze_y = 0.0;

        let vp = [0.0, 0.0, 2000.0, 2591.6667]; // scale = 1.0
        let face_draw = compute_layer_draw(&outfit, &face_layer, &frame, vp);
        let neck_draw = compute_layer_draw(&outfit, &neck_layer, &frame, vp);

        let transform_y = |m: Mat2D, x: f32, y: f32| m.b * x + m.d * y + m.ty;
        let face_bottom_y = transform_y(
            face_draw.matrix,
            face_draw.rect[0] + face_draw.rect[2] * 0.5,
            face_draw.rect[1] + face_draw.rect[3],
        );
        let neck_top_y = transform_y(
            neck_draw.matrix,
            neck_draw.rect[0] + neck_draw.rect[2] * 0.5,
            neck_draw.rect[1],
        );
        // Rest overlap is 630 - 578 = 52px; even at peak breath + extreme upward gesture,
        // face bottom must stay firmly overlapped over neck top (>= 48px, never detaching).
        let overlap = face_bottom_y - neck_top_y;
        assert!(
            overlap >= 48.0,
            "head detached from neck: overlap={overlap:.2}px (face_bottom={face_bottom_y:.2}, neck_top={neck_top_y:.2})"
        );
    }

    #[test]
    fn smug_closed_eyes_auto_decay_back_to_normal_without_explicit_reset() {
        let mut m = StageMotion::default();
        m.set_mood("Smug");
        let early = m.step(0.05);
        assert_eq!(early.eye_variant, "closed_smug");

        // Advance past Smug hold (7.5s) WITHOUT ever calling set_mood("Normal").
        let mut frame = early;
        for _ in 0..180 {
            frame = m.step(0.05);
        }
        assert_eq!(
            m.active_mood(),
            "Normal",
            "Smug mood must auto-decay back to Normal so eyes do not stay permanently closed"
        );
        assert_eq!(frame.eye_variant, "normal");
    }
}
