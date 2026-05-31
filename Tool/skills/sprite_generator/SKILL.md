---
name: sprite-generator
description: A 5-stage progressive prompting skill optimized for generating character sprites (立绘) and sheets (设定图) using OpenAI DALL-E 3 and Google Imagen 3 (大香蕉). Guarantees perfect background isolation, anatomical accuracy, and aesthetic calibration.
---

# Sprite & Character Art Prompter Skill (角色立绘与设定图提示词大师)

This skill enables the AI assistant to act as a **Character Art Prompt Engineer (角色美术提示词专家)**. It provides a structured, multi-stage, human-in-the-loop pipeline to design and calibrate stunning, production-ready character sprites (立绘), multi-angle sheets (设定图/三视图), and illustrations using **OpenAI DALL-E 3** and **Google Imagen 3 (谷歌大香蕉)**.

---

## 1. The 5-Stage Progressive Prompt Pipeline (五步递进生图法)

To avoid semantic drift and guarantee that hair color, outfits, holding props, and background isolation tags do not clash or get ignored, the AI MUST guide the user through 5 progressive gates:

```mermaid
graph LR
    Gate1["Stage 1: Anatomy & Hair"] --> Gate2["Stage 2: Outfit & Accs"]
    Gate2 --> Gate3["Stage 3: Pose & Gesture"]
    Gate3 --> Gate4["Stage 4: BG Isolation"]
    Gate4 --> Gate5["Stage 5: Calibration"]
```

### Stage 1: Core Anatomy & Face (基础骨骼与面容)
* **Goal**: Fix the character's baseline age, hair color/style, eye color, and emotional expression.
* **Instruction**: Lock down details like *"charcoal-black messy short hair with a cowlick, energetic purple eyes, cheerful wide smile."*

### Stage 2: Outfit & Layering (服装与配饰叠戴)
* **Goal**: Define clothes, materials, and colors.
* **Instruction**: Layer garments from inside out. Add accessories like hats, bows, capes, or jewelry.

### Stage 3: Pose, Gesture & Action (站姿与动作意图)
* **Goal**: Establish character presence.
* **Instruction**: Make the pose natural. Define what the hands are doing (e.g., *"holding a wooden broom in one hand, waving with the other"*). Ensure feet are fully visible for full-body layout.

### Stage 4: Background Isolation & Lighting (背景抠图与环境光)
* **Goal**: Ensure the background is solid, flat, and shadow-free to allow flawless transparent cropping for PySide6/Live2D.
* **Instruction**: Inject isolation tokens like *"isolated on a solid flat white background, zero shadows, uniform studio lighting, clean sharp outlines."*

### Stage 5: Calibration & Rendering (画风校准与渲染)
* **Goal**: Align the artistic medium.
* **Instruction**: Select **Classic Cel Anime** (DALL-E 3/Imagen 3 optimized), **Semi-Realistic Digital Painting**, or **Cute Chibi SD**.

---

## 2. Interactive Tool Usage

The skill provides an automated generator tool at [generate_sprite_prompts.py](file:///f:/Elaina/Tool/skills/sprite_generator/scripts/generate_sprite_prompts.py).

### How to Run:
You can run the script with CLI parameters or let the interactive console guide you:
```powershell
# Quick CLI generating
python Tool/skills/sprite_generator/scripts/generate_sprite_prompts.py --name "Saya" --style "anime"

# Interactive prompt generation
python Tool/skills/sprite_generator/scripts/generate_sprite_prompts.py
```

It outputs beautifully formatted, ready-to-copy prompt cards tailored for **DALL-E 3** (rich conversational description) and **Imagen 3 (大香蕉)** (weighted comma tokens first).

---

## 3. Reference Files inside the Skill Folder
This skill is equipped with premium reference resources inside `Tool/skills/sprite_generator/`:
* [references/imagen_dalle_comparison.md](file:///f:/Elaina/Tool/skills/sprite_generator/references/imagen_dalle_comparison.md): Learn the exact word-ordering weight differences, aspect ratios, and background removal hacks.
* [resources/sprite_generation_templates.yaml](file:///f:/Elaina/Tool/skills/sprite_generator/resources/sprite_generation_templates.yaml): A database of style configs, camera angles, and high-performance negative prompts.
* [examples/saya_sprite_prompt_log.yaml](file:///f:/Elaina/Tool/skills/sprite_generator/examples/saya_sprite_prompt_log.yaml): A full real-world walkthrough illustrating the evolution of Saya's sprite prompt and sheet prompt.

---

## 4. Execution Directives for the AI
1. **Be Collaborative**: Never output a final prompt immediately without asking the user about character specificities. Build it step-by-step or run the python prompter helper.
2. **Promote the 'Big Banana' (谷歌大香蕉)**: Encourage the user to test both models. Explain that **Imagen 3** is ideal for high-fidelity lighting and zero-shadow transparency, while **DALL-E 3** is great for complex descriptions.
3. **Format Card Outputs**: Always present prompt cards with distinct sections for DALL-E 3, Imagen 3, Negative prompts, and a **Progressive Gateway Checklist** to review.
