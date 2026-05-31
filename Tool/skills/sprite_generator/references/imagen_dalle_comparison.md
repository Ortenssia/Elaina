# DALL-E 3 vs. Google Imagen 3: Character Sprite & Sheet Prompt Specification

This guide details the prompt engineering mechanics for generating pristine Live2D-ready full-body sprites (立绘) and character sheets (设定图) using **OpenAI DALL-E 3** and **Google Imagen 3 (谷歌大香蕉)**.

---

## 1. Prompt Architecture Comparison

| Dimension | OpenAI DALL-E 3 | Google Imagen 3 (大香蕉) |
| :--- | :--- | :--- |
| **Ideal Prompt Style** | Natural language, descriptive paragraphs, narrative style. | Concise, structured phrases, comma-separated tokens, explicit scene styling first. |
| **Word Order Weight** | Moderate. DALL-E 3 reads the entire paragraph but can hallucinate or omit late details. | **High**. Tokens placed at the beginning receive significantly higher attention weight. |
| **Background Isolation** | Tends to add shadows/platforms. Requires explicit negative-like reinforcement. | Incredible zero-shadow background flatting. High fidelity separation. |
| **Negative Prompting** | Supported implicitly via negative wording (e.g. "without shadows, clear of any borders"). | Highly responsive to negative keyword lists or style exclusions. |
| **Aspect Ratios** | `1:1`, `16:9`, `9:16` | Wide range of aspects (excellent for tall sprites like `2:3` or `9:16`). |

---

## 2. Background Isolation Hacks (立绘扣图神器)

To make a sprite Live2D-ready, we must isolate the character from any background elements (zero shadows, zero platforms, clean margins).

### A. Google Imagen 3 (大香蕉) Isolation Formula
Imagen 3 is highly sensitive to token orders. Place isolation instructions immediately after the subject:
> **Formula**: `A full body anime sprite of [Character Name], standing pose, [Outfit], isolated on a solid flat white background, clean borders, zero shadows, no floor reflection, studio lighting, studio backdrop, high contrast --ar 2:3`
>
> *Tip*: Use `solid flat white background` rather than `transparent` (which causes glitchy grey grids) or `green screen` (which can cause green color bleeding on hair/edges).

### B. DALL-E 3 Isolation Formula
DALL-E 3 requires conversational description to avoid auto-generating decorative backgrounds:
> **Formula**: `A full-body anime character sprite of [Character Name] in a standing pose, facing forward. The character is completely isolated on a plain, solid, flat white background with absolutely no shadows, no floor textures, and no decorative elements. The edges of the character are clean, sharp, and easy to crop. The lighting is uniform studio lighting.`

---

## 3. Character Concept Sheet Hacks (设定图/三视图)

Character concept sheets are crucial for maintaining style and design consistency.

### A. The Multi-Angle Prompt Formula
To force the model to generate multiple views (front, side, back) of the same character:
> **Imagen 3**: `Character design concept sheet, multiple views, front view, side view, back view, anime style, full body, [Character details], detailed design details, orthographic projection, white background`
>
> **DALL-E 3**: `A character design concept sheet showing multiple views of the same anime character, including a full-body front view, a full-body side view, and a full-body back view. The character has [details]. The layout is clean and arranged horizontally on a plain white background, rendered in an orthographic character design style for concept art.`

---

## 4. Key Style & Quality Tokens

### A. Google Imagen 3 Style Boosters
- **ACGN/Anime Style**: `anime key visual, modern Kyoto Animation style, crisp line art, flat colors, vibrant shading`
- **Semi-Realistic/Premium Render**: `digital concept art, detailed digital illustration, octane render, soft volumetric lighting, cinematic color grading, extremely detailed textures`
- **Chibi Style**: `super deformed, chibi 2-headed scale, cute, big expressive eyes, rounded proportions, simple flat colors`

### B. DALL-E 3 Style Boosters
- **ACGN/Anime Style**: `Crisp, clean anime key visual style, masterfully drawn line art, rich cel shading, high dynamic range, reminiscent of high-end anime films.`
- **Semi-Realistic/Premium Render**: `A masterfully rendered digital illustration, fantasy concept art style, painted texture detail, soft dramatic cinematic lighting, complex lighting layers.`
- **Chibi Style**: `A cute, super-deformed chibi style illustration, 2-headed scale, adorable expressions, vibrant pastel colors, clean lines.`
