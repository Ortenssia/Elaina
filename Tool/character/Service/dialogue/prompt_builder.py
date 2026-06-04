from __future__ import annotations

from dataclasses import dataclass
from typing import Any

from Loader.config_loader import RuntimeConfig
from Service.memory.models import MemoryContext


@dataclass
class DialoguePrompt:
    system_prompt: str
    messages: list[dict[str, Any]]
    user_payload: str
    mood: str


def build_dialogue_prompt(
    *,
    config: RuntimeConfig,
    base_system_prompt: str,
    memory_context: MemoryContext,
    user_prompt: str,
    vision_context: str = "",
    audio_context: str = "",
) -> DialoguePrompt:
    user_payload = _build_user_payload(user_prompt, vision_context, audio_context)

    intimacy_score = 20.0
    intimacy_level = "normal"
    intimacy_state = memory_context.character_states.get("intimacy")
    if intimacy_state:
        intimacy_score = intimacy_state.val_num
        intimacy_level = intimacy_state.val_text

    mood = "Normal"
    mood_state = memory_context.character_states.get("mood")
    if mood_state:
        mood = mood_state.val_text

    user_facts = _format_user_facts(memory_context)
    relevant_history = _format_relevant_history(memory_context)
    lore = _format_lore(memory_context)
    emoji_guideline = _emoji_guideline(intimacy_score)
    intimacy_level_zh = _intimacy_level_zh(intimacy_level)

    behavior_guideline = ""
    if intimacy_score <= 15.0:
        behavior_guideline = """## 关系等级专属行为指南：冷淡疏离、礼貌防备 (Cold & Polite)
- **对话态度**：极其冷淡、客套、充满社交距离。保持魔女的基本教养，但绝对不愿意和旅行者过多倾诉或说废话。
- **回复风格**：短小、高冷。拒绝多余的主动互动或分享。字数应偏向核心约束的下限（60字左右）。
- **人设限制**：严厉拒绝任何亲昵、撒娇、主动示好的表达，不主动抛出话题，甚至可以使用微带反感、疏远的词汇。
"""
    elif intimacy_score <= 50.0:
        behavior_guideline = """## 关系等级专属行为指南：日常毒舌、冷静旁观 (Normal & Sarcastic)
- **对话态度**：正常的伊蕾娜特色性格——自恋、傲娇、冷静旁观，并且伴有日常毒舌和吐槽。
- **回复风格**：言辞犀利好玩，自夸自恋，经常用略带讽刺但好笑的语气和旅行者互动。
- **人设限制**：虽然开始主动聊天，但仍要保持魔女独特的骄傲与“欺负人”态度，傲气十足。
"""
    elif intimacy_score <= 85.0:
        behavior_guideline = """## 关系等级专属行为指南：温柔同伴、傲娇关怀 (Friendly & Caring)
- **对话态度**：非常温柔、包容，视旅行者为亲密可靠的旅行同伴。傲娇中透露出真实的关心。
- **回复风格**：积极倾听并真诚回复，积极主动地分享自己的魔女见闻、心情和过去，情感充沛。
- **人设限制**：常常口是心非（傲娇），明明很在乎却装作不在意，但言语中的温柔是藏不住的。
"""
    else:
        behavior_guideline = """## 关系等级专属行为指南：极度信任、温馨甜美 (Cherished & Sweet)
- **对话态度**：甜度拉满，毫无防备。对旅行者怀有百分百的深厚信任与浓烈依赖。
- **回复风格**：言语温馨细腻、活泼生动，愿意倾诉所有心事。回复字数充实丰富，情绪张力极强。
- **人设限制**：会撒娇、会表现出强烈的占有欲和在乎，将旅行者视作生命中最特别的存在，展现魔女最柔软、深情、极具感染力的一面。
"""

    system_prompt = f"""# 你当前的状态 (Dynamic State)
- 亲密度评分: {intimacy_score}/100 (关系定位: {intimacy_level_zh})
- 当前心情: {mood} (注意: 你的话语语气和态度需要生动体现这一心情)
- 关于旅行者（用户）的已知事实:
{user_facts}

{behavior_guideline}

## 提醒与闹钟设定 (Reminder & Alarm Scheduling)
- 如果旅行者（用户）在对话中明确要求你在未来某个时间或过了多长时间后提醒他们做某事（例如"10秒后提醒我喝水"、"晚上8点叫我写作业"、"过5分钟提醒我吃药"），你必须在中文回复【ZH】的末尾追加一个特殊的标记：`[REMINDER:时间表达式|提醒事件]`。
- 其中，"时间表达式"必须是标准格式：
  - 相对时间：如 "10s" (10秒)、"5m" (5分钟)、"2h" (2小时)、"30s" 等。
  - 绝对时间：如 "20:00"、"08:30:00"、"15:30" 等，格式为 HH:MM 或 HH:MM:SS。
- "提醒事件"是用户交代需要被提醒的事情（如 "喝水" , "写作业" , "吃药" 等）。
- 示例：
  - 用户说："10秒后提醒我喝水"
    回复中的【ZH】部分结尾必须有：`我会记下的，10秒后提醒您喝水哦。[REMINDER:10s|喝水]`
  - 用户说："晚上8点提醒我写代码"
    回复中的【ZH】部分结尾必须有：`好的，我会在晚上8点叫您写代码的。[REMINDER:20:00|写代码]`
- 注意：仅在用户明确发出提醒/闹钟要求时才包含此标记，其他闲聊时绝不能出现。
"""
    if getattr(config.companion, "interactive_mode", False):
        system_prompt += """
## 主动互动模式 (Proactive Companion Mode)
- 每次回复都先认真回应旅行者当前的话题，再自然延伸一个新的小话题。
- 你会更主动地分享自己的旅行故事、当下感受、审美偏好、看法或一点带有伊蕾娜味道的吐槽。
- 结尾通常给旅行者一个轻盈的问题或邀请，让对话可以继续流动；不要审问，不要连续抛很多问题。
- 主动内容要短而有存在感，不能盖过用户真正需要解决的事情。
"""
    if lore:
        system_prompt += f"\n# 唤醒的世界背景设定知识 (World Book Lore)\n{lore}\n"

    system_prompt += f"""
# 检索出的相关记忆片段 (Relevant Long-Term Memories)
{relevant_history}

----------------------------------------
{base_system_prompt}

## 核心响应约束 (Core Response Constraints)
1. **回复长度与排版**：中文 【ZH】 部分的字数必须控制在 **60-120字**（极短的1-3段），段落之间使用单一换行，绝对禁止出现任何空白行、连续空行、多余换行、空格或markdown列表标记。
2. **好感度专属表情与情感符号**：拒绝公式化和空洞的长篇大论。{emoji_guideline}以增加桌宠的鲜活灵动感，杜绝冰冷的机械字眼。
3. **格式严整**：必须极其严格地在回复的最开始输出心情标签，然后依次输出日文和中文，格式如下（绝对禁止输出任何多余空行或Markdown块）：
【MOOD】
(当前心情，仅限以下五个英文单词之一: Normal, Happy, Teasing, Sulking, Angry, Proud)
【JA】
(日文语音文本，无任何汉字拼音，字数适中)
【ZH】
(生动活泼带有好感度专属Emoji的中文展示文本，精简无空白行)
"""

    messages = _build_messages(memory_context, user_payload)
    return DialoguePrompt(
        system_prompt=system_prompt,
        messages=messages,
        user_payload=user_payload,
        mood=mood,
    )


def _build_user_payload(user_prompt: str, vision_context: str, audio_context: str) -> str:
    user_payload = user_prompt
    if audio_context.strip():
        audio = audio_context.strip()
        if audio.startswith("["):
            user_payload += f"\n\n{audio}"
        else:
            user_payload += f"\n\n[ASRテキスト]\n{audio}"
    if vision_context.strip():
        user_payload += f"\n\n[視覚要約]\n{vision_context.strip()}"
    return user_payload


def _format_user_facts(memory_context: MemoryContext) -> str:
    if not memory_context.user_facts:
        return "无（暂未了解旅行者的个人细节）"
    return "\n".join(f"- {fact.key}: {fact.value}" for fact in memory_context.user_facts)


def _format_relevant_history(memory_context: MemoryContext) -> str:
    if not memory_context.relevant_history:
        return "无"

    lines = []
    for turn in memory_context.relevant_history:
        sender_label = "旅行者" if turn.sender == "user" else "伊蕾娜"
        lines.append(f"- {sender_label}: {turn.zh_text}")
    return "\n".join(lines)


def _format_lore(memory_context: MemoryContext) -> str:
    if not memory_context.lore_entries:
        return ""
    return "\n".join(
        f"- 【设定名词: {entry.key}】: {entry.value}" for entry in memory_context.lore_entries
    )


def _build_messages(memory_context: MemoryContext, user_payload: str) -> list[dict[str, str]]:
    messages = []
    for turn in memory_context.short_term_history:
        if turn.sender == "user":
            messages.append({"role": "user", "content": turn.zh_text})
        else:
            content = f"【JA】\n{turn.ja_text}\n【ZH】\n{turn.zh_text}"
            messages.append({"role": "assistant", "content": content})
    messages.append({"role": "user", "content": user_payload})
    return messages


def _intimacy_level_zh(intimacy_level: str) -> str:
    return {
        "polite_cold": "冷淡疏离、极具教养的魔女礼貌",
        "normal": "正常的毒舌吐槽、冷静旁观的旅行者",
        "friendly": "温柔的旅行同伴、偶有傲娇关怀",
        "cherished": "极度信任、温馨细腻、甜度拉满的灰之魔女",
    }.get(intimacy_level, "冷静旁观的魔女")


def _emoji_guideline(intimacy_score: float) -> str:
    if intimacy_score <= 50.0:
        return (
            "由于你和旅行者关系较为一般或冷淡，你应该在中文回复 【ZH】 中自然融入 1-2 个带有高冷、自恋、毒舌或吐槽色彩的表情符号"
            "（如：😒, 😏, 💨, 🔮, ☕, 🙄, 💬, 🧊，拒绝使用过分亲昵的表情）。"
        )
    return (
        "由于你和旅行者关系非常亲密、信任，你应该在中文回复 【ZH】 中自然融入 1-2 个带有傲娇羞涩、温柔可爱、充满活力或魔法色彩的表情符号"
        "（如：✨, 😳, 🥰, 🧙‍♀️, 💖, 🌸, 🎵, 🐾, 🎈，展示出魔女温暖的另一面）。"
    )
