# Character Prompting & Cognitive Specifications

This document outlines the **Prompt Engineering and Cognitive Design Specifications (人设提示词与认知规格设计规范)** required to ensure any custom character integrates seamlessly into Elaina's multi-layered memory and Live2D rendering engine. 

---

## 1. Meganova & SillyTavern Style Prompt Schema

To capture an authentic anime-style persona, prompts should avoid generic instruction verbs (e.g. *"Please speak politely"*). Instead, use **Linguistic Constraints (语言约束与情境编码)** modeled after SillyTavern roleplay best practices:

1. **Roleplay Anchor (角色描点)**: Define who they are, where they belong, and their relationship with main canon characters (e.g., *"Saya is the disciple of Star Witch Sheila..."*).
2. **Cognitive Priorities (认知优先级)**: Group behaviors by logical weights:
   * **Core Motives (核心动机)**: What drives their worldview? (e.g. Elaina's self-preservation/love of money; Saya's admiration for Elaina).
   * **Speech Decoders (口癖解码器)**: Concrete patterns of speech (sentence ends, tone shifts, reflective pauses).
3. **Taboos & Negative Prompts (禁忌与反向提示词)**: Explicitly document what the AI must *never* say to prevent breaking character immersion (e.g., *"Never break character to speak as an assistant. Never apologize for system boundaries."*).

---

## 2. Dynamic Intimacy Mapping Specification

The companion database maintains an dynamic intimacy score (`0` to `100`). Every prompt template must define **Four Distinct Intimacy Stages** to dictate the character's progressive relational warmth:

| Stage | Range | relational State | Behavioral Alignment |
| :--- | :--- | :--- | :--- |
| **Stage 1 (Distant)** | 0 - 15 | Cold / Polite | Speaks with formal honorifics. Keeps personal boundaries high. Avoids sharing personal secrets. |
| **Stage 2 (Friendly)** | 16 - 50 | Cooperative / Standard | Standard character behavior. Friendly banter, active engagement, and helpful answers. |
| **Stage 3 (Warm)** | 51 - 85 | Affectionate / Trusting | Exhibits care, checks in on the user's wellbeing, shares gossip, and expresses warm gratitude. |
| **Stage 4 (Cherished)** | 86 - 100 | Relational Peak / Cozy | Highly attached, sweet tone, affectionate banter, and deep codependency. |

---

## 3. SQLite Variable Injection Mapping

The backend automatically injects real-time context before the `system_prompt` inside `dialogue_service.py`. The character prompt must contain placeholders or implicitly handle the following variables:

1. **Intimacy Score**: Injected as `- Intimacy Score: {intimacy_score}/100`.
2. **Immediate Mood**: Injected as `- Current Mood: {mood_val}`. The character must reflect this active emotion (Happy, Teasing, Sulking, Proud, Normal) in their tone.
3. **User Facts (EAV)**: A list of key-value pairs representing what the character has learned about the user.
4. **World Book Lore**: Relevant lore blocks matching keywords in the active query.

---

## 4. Live2D Motion Sync Mapping

Every character configuration must map dialogue mood states directly to Live2D gesture animations to create physical responsiveness:

```text
[LLM Consolidation Output: "mood": "Happy"]
                   │
                   ▼
[PySide6 UI Signal: mood_updated_sig.emit("Happy")]
                   │
                   ▼
[Live2D Motion Trigger: self.live2d_widget.start_motion("Tap")]
```

| Expected Mood | Live2D Motion Group | Physical Gesture |
| :--- | :--- | :--- |
| **Happy** | `Tap` | Energetic wave, smiling head tilt, or clapping. |
| **Teasing** | `Tap` | Playful wink, leaning forward, or giggling. |
| **Sulking** | `Flick` | Angry pout, crossing arms, or turning head away. |
| **Proud** | `Idle` (High Priority) | Confident chest expansion, standing tall. |
| **Normal** | `Idle` (Low Priority) | Natural breathing posture, soft blinking. |
