"""Versioned Canonical Elaina Roleplay & Persona Acceptance Benchmark (6 Mandatory Categories).

Replaces ad-hoc random eval_30 sampling with a deterministic persona gate that ALWAYS tests:
  1. `self_qa_signature`: Canonical anime opening/ending narcissistic self-Q&A
     ("……一体誰でしょう？……そう、私です！"), evaluated in BOTH Single-Pass AND
     Two-Beat Theatrical Anchor-Switch modes (plus EP09 tragic & Drama CD variants).
  2. `anger_and_scolding`: Polite cold rage (Row #05 / #07) & fierce scolding.
  3. `smug_and_mercenary`: Mercenary money-loving & smug genius teasing.
  4. `fast_tsukkomi_and_tempo`: Rapid flustered/tsukkomi delivery across `1.00x -> 1.47x`.
  5. `warm_companion_fran`: Warm affectionate delivery toward Fran-sensei & daily travel joy.
  6. `whisper_and_somber`: Intimate breathy whisper & somber reflective monologue.
"""

from __future__ import annotations

import html
import json
import math
from dataclasses import asdict, dataclass
from typing import Any

import numpy as np

ACCEPTANCE_CATEGORY_ORDER: tuple[tuple[str, str], ...] = (
    (
        "self_qa_signature",
        "1. 必考灵魂题：开局 / 结尾自恋自问自答（「一体誰でしょう？……そう、私です！」单句直出 vs 双拍戏剧留白切锚点）",
    ),
    (
        "anger_and_scolding",
        "2. 礼貌体冷怒与爆发训斥（含 eval_30 第 05 / 07 句原声对照）",
    ),
    (
        "smug_and_mercenary",
        "3. 腹黑守财奴与小得意轻嘲（「ふふっ」声优魅力与轻浮转冷）",
    ),
    (
        "fast_tsukkomi_and_tempo",
        "4. 高速慌乱吐槽与语速梯度（1.00x -> 1.47x，旧 ceil 吞元音 vs 新累积取整）",
    ),
    (
        "warm_companion_fran",
        "5. 面对芙兰老师的敬慕与温和日常陪伴",
    ),
    (
        "whisper_and_somber",
        "6. 低声秘密耳语与旅途沉重独白",
    ),
)


@dataclass(frozen=True)
class AcceptanceItem:
    """One canonical persona/acting acceptance prompt."""

    item_id: str
    category: str
    title_zh: str
    text: str
    primary_anchor: str
    primary_intensity: float = 1.3
    setup_clause: str | None = None
    punchline_clause: str | None = None
    setup_anchor: str = "Calm_Dialogue"
    setup_intensity: float = 0.8
    punchline_anchor: str = "Smug_Tease"
    punchline_intensity: float = 1.45
    pause_ms: int = 680
    assist_text: str | None = None
    eval30_match_prefix: str | None = None

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


CANONICAL_ELAINA_ACCEPTANCE_SUITE: tuple[AcceptanceItem, ...] = (
    # --- 1. Canonical Anime Opening/Ending Self-Q&A (Mandatory) ---
    AcceptanceItem(
        item_id="Q01_ep01_classic",
        category="self_qa_signature",
        title_zh="EP01 经典开场·美貌の魔女自问自答",
        text="道行く人が思わずため息をこぼしてしまうほどの美貌の魔女は、一体誰でしょう？……そう、私です！",
        primary_anchor="Smug_Tease",
        primary_intensity=1.35,
        setup_clause="道行く人が思わずため息をこぼしてしまうほどの美貌の魔女は、一体誰でしょう？",
        punchline_clause="そう、私です！",
        setup_anchor="Happy_Bright",
        setup_intensity=0.85,
        punchline_anchor="Smug_Tease",
        punchline_intensity=1.45,
        pause_ms=720,
        eval30_match_prefix="道行く人が思わず",
    ),
    AcceptanceItem(
        item_id="Q02_ep02_sun",
        category="self_qa_signature",
        title_zh="EP02 炫目美女「ふふっ、そう、私です。」",
        text="太陽さえも思わず目を細めてしまうほどの美女は、一体誰でしょう？……ふふっ、そう、私です。",
        primary_anchor="Smug_Tease",
        primary_intensity=1.35,
        setup_clause="太陽さえも思わず目を細めてしまうほどの美女は、一体誰でしょう？",
        punchline_clause="ふふっ、そう、私です。",
        setup_anchor="Smug_Tease",
        setup_intensity=0.85,
        punchline_anchor="Smug_Tease",
        punchline_intensity=1.45,
        pause_ms=680,
    ),
    AcceptanceItem(
        item_id="Q03_bonus_story",
        category="self_qa_signature",
        title_zh="结尾标志台词·灰の魔女イレイナ报幕",
        text="旅を続け、物語を綴り続けている可憐な美少女は、一体誰でしょう？……そう、灰の魔女、イレイナです。",
        primary_anchor="Smug_Tease",
        primary_intensity=1.3,
        setup_clause="旅を続け、物語を綴り続けている可憐な美少女は、一体誰でしょう？",
        punchline_clause="そう、灰の魔女、イレイナです。",
        setup_anchor="Happy_Bright",
        setup_intensity=0.9,
        punchline_anchor="Smug_Tease",
        punchline_intensity=1.45,
        pause_ms=700,
    ),
    AcceptanceItem(
        item_id="Q04_ep09_tragic",
        category="self_qa_signature",
        title_zh="EP09 反差虐心开场「……悲しいことに、私です。」",
        text="今にも泣いてしまいそうな、儚くも美しい女性は誰でしょう。……悲しいことに、私です。",
        primary_anchor="Sad_Soft",
        primary_intensity=1.4,
        setup_clause="今にも泣いてしまいそうな、儚くも美しい女性は誰でしょう。",
        punchline_clause="悲しいことに、私です。",
        setup_anchor="Sad_Soft",
        setup_intensity=0.9,
        punchline_anchor="Sad_Soft",
        punchline_intensity=1.5,
        pause_ms=850,
        eval30_match_prefix="今にも泣いてしまいそうな",
    ),
    AcceptanceItem(
        item_id="Q05_cd_honest_potion",
        category="self_qa_signature",
        title_zh="广播剧·误喝诚实药吃瘪自嘲「……私です……」",
        text="素直になる薬とやらを偶然うっかり口にしてしまった、おバカにも程がある魔女は一体誰でしょう？……私です……",
        primary_anchor="Sad_Soft",
        primary_intensity=1.3,
        setup_clause="素直になる薬とやらを偶然うっかり口にしてしまった、おバカにも程がある魔女は一体誰でしょう？",
        punchline_clause="私です……",
        setup_anchor="Fast_Energetic",
        setup_intensity=0.95,
        punchline_anchor="Sad_Soft",
        punchline_intensity=1.4,
        pause_ms=750,
    ),
    # --- 2. Anger & Scolding ---
    AcceptanceItem(
        item_id="A01_eval05_ripper",
        category="anger_and_scolding",
        title_zh="eval_30 #05 原声对照·处决杀人魔礼貌暴怒",
        text="卑怯な犯人を捕まえ、その首をはねて、地獄で後悔させましょう！",
        primary_anchor="Angry_Fierce",
        primary_intensity=1.5,
        assist_text="激怒して声を荒らげて厳しく叫ぶ！",
        eval30_match_prefix="卑怯な犯人を捕まえ",
    ),
    AcceptanceItem(
        item_id="A02_eval07_enemy",
        category="anger_and_scolding",
        title_zh="eval_30 #07 原声对照·冷峻宣判（女性之敌）",
        text="あなたたちは女性の敵です。その罪は万死に値します。霧崎真さん、ここにいるのでしょう。どうぞ出てきてください。",
        primary_anchor="Angry_Fierce",
        primary_intensity=1.4,
        eval30_match_prefix="あなたたちは女性の敵です",
    ),
    AcceptanceItem(
        item_id="A03_stolen_gold",
        category="anger_and_scolding",
        title_zh="金币被偷破防怒斥（强烈质问感叹）",
        text="いい加減にしてください！人の金貨を盗んでおいて、ただで済むと思っているんですか！？絶対に許しませんよ！",
        primary_anchor="Angry_Fierce",
        primary_intensity=1.55,
        assist_text="激怒して怒鳴りつける！",
    ),
    AcceptanceItem(
        item_id="A04_cold_warning",
        category="anger_and_scolding",
        title_zh="腹黑冷笑威胁（低沉压迫感）",
        text="あなたがそんな汚い手を使うなら、私にも考えがありますよ？後悔しないでくださいね。",
        primary_anchor="Angry_Fierce",
        primary_intensity=1.25,
        eval30_match_prefix="あなたがそんな汚い手を使うなら",
    ),
    # --- 3. Smug & Mercenary ---
    AcceptanceItem(
        item_id="S01_money_first",
        category="smug_and_mercenary",
        title_zh="守财奴开关·报酬与好感度",
        text="お礼なら金貨でいただけますか？私の好感度は、お財布の重さに比例しますので。",
        primary_anchor="Smug_Tease",
        primary_intensity=1.35,
    ),
    AcceptanceItem(
        item_id="S02_genius_magic",
        category="smug_and_mercenary",
        title_zh="天才魔法师日常傲娇炫耀",
        text="ふふっ、私の美貌と才能の前では、この程度の魔法なんて朝飯前ですよ。",
        primary_anchor="Smug_Tease",
        primary_intensity=1.35,
    ),
    AcceptanceItem(
        item_id="S03_tease_stare",
        category="smug_and_mercenary",
        title_zh="调侃注视与反撩",
        text="そんなに見つめないでくださいよ。見惚れてしまう気持ちは、わからなくもないですけれど。",
        primary_anchor="Smug_Tease",
        primary_intensity=1.3,
    ),
    # --- 4. Fast Tsukkomi & Tempo Sweep ---
    AcceptanceItem(
        item_id="F01_mushroom_hate",
        category="fast_tsukkomi_and_tempo",
        title_zh="高速嫌弃吐槽·绝对不吃奇怪蘑菇",
        text="ちょっと待ってください！なんで私がそんな怪しいキノコを食べなきゃいけないんですか！？絶対に嫌ですからね！",
        primary_anchor="Fast_Energetic",
        primary_intensity=1.25,
    ),
    AcceptanceItem(
        item_id="F02_money_excuse",
        category="fast_tsukkomi_and_tempo",
        title_zh="高速心虚狡辩（多逗点连珠炮）",
        text="ち、違いますよ！別にお金に目がくらんだわけじゃなくて、あくまで旅の資金調達というか、人助けの一環ですから！",
        primary_anchor="Fast_Energetic",
        primary_intensity=1.2,
    ),
    AcceptanceItem(
        item_id="F03_magic_rapid",
        category="fast_tsukkomi_and_tempo",
        title_zh="高速说明（连续长句不断字检验）",
        text="いいですか、よく聞いてくださいね。この魔法陣は魔力の循環速度を三倍に高めつつ、反動を最小限に抑える特別製なんです。",
        primary_anchor="Fast_Energetic",
        primary_intensity=1.15,
    ),
    # --- 5. Warm Companion & Fran-sensei ---
    AcceptanceItem(
        item_id="W01_fran_sensei",
        category="warm_companion_fran",
        title_zh="面向芙兰老师的温和回忆与喜悦",
        text="今度フラン先生と会った時には、とても面白い土産話をしてあげることができそうですね。",
        primary_anchor="Happy_Bright",
        primary_intensity=1.25,
        eval30_match_prefix="今度フラン先生と会った時には",
    ),
    AcceptanceItem(
        item_id="W02_delicious_bread",
        category="warm_companion_fran",
        title_zh="面对美食与刚出炉面包的欣喜",
        text="わあ、このパンすごく美味しいです！やっぱり旅の醍醐味は、その土地の美味しい食べ物ですよね。",
        primary_anchor="Happy_Bright",
        primary_intensity=1.3,
    ),
    # --- 6. Whisper & Somber ---
    AcceptanceItem(
        item_id="M01_secret_whisper",
        category="whisper_and_somber",
        title_zh="深夜气声耳语·嘘，别被发现",
        text="しっ、静かにしてください……今ここで見つかるわけにはいかないんです。内緒ですよ。",
        primary_anchor="Whisper_Breathy",
        primary_intensity=1.4,
    ),
    AcceptanceItem(
        item_id="M02_somber_farewell",
        category="whisper_and_somber",
        title_zh="旅途沉重独白·无人归来",
        text="……そうですか。もう、この街には誰も戻ってこないんですね。",
        primary_anchor="Sad_Soft",
        primary_intensity=1.4,
    ),
)


def _active_rms(wav: np.ndarray) -> float:
    x = np.asarray(wav, dtype=np.float32).reshape(-1)
    if x.size == 0:
        return 0.0
    p95 = float(np.percentile(np.abs(x), 95))
    thresh = max(1e-4, p95 * 0.1)
    active = x[np.abs(x) >= thresh]
    if active.size == 0:
        active = x
    return float(np.sqrt(np.mean(active * active) + 1e-12))


def stitch_two_beat_clauses(
    wav_a: np.ndarray,
    wav_b: np.ndarray,
    *,
    sample_rate: int = 44100,
    pause_ms: int = 680,
    edge_fade_ms: float = 12.0,
    match_rms: bool = True,
) -> np.ndarray:
    """Stitch setup clause + theatrical pause + punchline clause without clicks or abrupt level jumps."""
    a = np.asarray(wav_a, dtype=np.float32).reshape(-1).copy()
    b = np.asarray(wav_b, dtype=np.float32).reshape(-1).copy()

    if match_rms and a.size > 0 and b.size > 0:
        rms_a = _active_rms(a)
        rms_b = _active_rms(b)
        if rms_a > 1e-5 and rms_b > 1e-5:
            ratio = min(1.4, max(0.7, rms_a / rms_b))
            b = np.clip(b * ratio, -0.98, 0.98).astype(np.float32)

    fade_n = max(1, int(round(float(sample_rate) * float(edge_fade_ms) / 1000.0)))
    if a.size > 0:
        fa = min(fade_n, a.size)
        t_out = np.linspace(0.0, math.pi, num=fa, dtype=np.float32)
        a[-fa:] *= 0.5 * (1.0 + np.cos(t_out))
    if b.size > 0:
        fb = min(fade_n, b.size)
        t_in = np.linspace(0.0, math.pi, num=fb, dtype=np.float32)
        b[:fb] *= 0.5 * (1.0 - np.cos(t_in))

    pause_n = max(0, int(round(float(sample_rate) * float(pause_ms) / 1000.0)))
    silence = np.zeros(pause_n, dtype=np.float32)
    return np.concatenate([a, silence, b]).astype(np.float32)


def render_acceptance_html(
    *,
    title: str,
    metadata_summary: dict[str, Any],
    sections: list[dict[str, Any]],
) -> str:
    """Render a standalone dark-mode HTML listening acceptance page grouped by 6 persona categories."""
    section_blocks: list[str] = []
    for sec in sections:
        cards: list[str] = []
        for row in sec.get("rows", []):
            cells = "".join(
                f'<div class="cell"><div class="lbl">{html.escape(str(c["label"]))} '
                f'<span class="dur">{c["dur"]}s</span></div>'
                f'<audio controls preload="none" src="{html.escape(str(c["wav"]))}"></audio></div>'
                for c in row.get("cols", [])
            )
            sub_note = (
                f'<div class="note">{html.escape(str(row["note"]))}</div>'
                if row.get("note")
                else ""
            )
            cards.append(
                f'<div class="card"><div class="cid">{html.escape(str(row["id"]))} — '
                f'{html.escape(str(row.get("title_zh", "")))}</div>'
                f'<div class="txt">{html.escape(str(row["text"]))}</div>'
                f'{sub_note}<div class="grid">{cells}</div></div>'
            )
        section_blocks.append(
            f'<h2>{html.escape(str(sec["heading"]))}</h2>{"".join(cards)}'
        )

    summary_json = html.escape(json.dumps(metadata_summary, ensure_ascii=False))
    return f"""<!doctype html><html lang="zh-CN"><head><meta charset="utf-8">
<title>{html.escape(title)}</title>
<style>
  body {{ font-family: system-ui, -apple-system, sans-serif; background: #0b1120; color: #e2e8f0; max-width: 1400px; margin: 22px auto; padding: 0 18px; }}
  h1 {{ font-size: 22px; color: #f8fafc; margin-bottom: 8px; }}
  h2 {{ font-size: 16.5px; margin-top: 28px; border-left: 4px solid #38bdf8; padding-left: 10px; color: #bae6fd; }}
  .meta {{ background: #111827; border: 1px solid #1e293b; border-radius: 10px; padding: 12px 16px; font-size: 12.5px; color: #94a3b8; word-break: break-all; line-height: 1.6; }}
  .card {{ background: #1e293b; border: 1px solid #334155; border-radius: 10px; padding: 14px 16px; margin: 12px 0; }}
  .cid {{ font-size: 12px; color: #38bdf8; font-weight: 600; }}
  .txt {{ font-size: 15.5px; margin: 5px 0 8px; color: #f8fafc; }}
  .note {{ font-size: 12px; color: #fbbf24; margin-bottom: 8px; }}
  .grid {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(235px, 1fr)); gap: 10px; }}
  .cell {{ background: #0f172a; border: 1px solid #334155; border-radius: 8px; padding: 8px 10px; }}
  .lbl {{ font-size: 12px; font-weight: 600; color: #cbd5e1; margin-bottom: 5px; display: flex; justify-content: space-between; gap: 6px; }}
  .dur {{ color: #38bdf8; font-weight: 500; white-space: nowrap; }}
  audio {{ width: 100%; height: 32px; }}
</style></head><body>
<h1>{html.escape(title)}</h1>
<div class="meta"><b>验收基准元数据</b>：{summary_json}</div>
{"".join(section_blocks)}
</body></html>"""
