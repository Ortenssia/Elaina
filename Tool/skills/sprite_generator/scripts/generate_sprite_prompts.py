#!/usr/bin/env python3
# -*- coding: utf-8 -*-

"""
Progressive Character Art & Sprite Prompt Generator
Optimized for OpenAI DALL-E 3 and Google Imagen 3 (大香蕉)
"""

import sys
import os
import argparse
from pathlib import Path

# Force UTF-8 encoding on Windows terminal stdout to support emojis and Chinese characters
if sys.platform.startswith('win'):
    import io
    try:
        sys.stdout = io.TextIOWrapper(sys.stdout.buffer, encoding='utf-8')
        sys.stderr = io.TextIOWrapper(sys.stderr.buffer, encoding='utf-8')
    except AttributeError:
        pass

# Try importing PyYAML, fallback to a basic manual parser if not present (unlikely)
try:
    import yaml
except ImportError:
    yaml = None

def load_templates():
    default_templates = {
        "styles": {
            "anime": {
                "name": "Classic Anime Sprite (经典日式立绘)",
                "aspect_ratio": "2:3",
                "imagen_tags": "anime key visual, crisp clean line art, vibrant flat colors, cell shading, highly detailed hair and eyes, studio lighting",
                "dalle_desc": "Crisp and clean anime key visual style, masterfully drawn line art, rich cel shading, highly detailed hair and eyes, uniform studio lighting, vibrant color palette.",
                "isolation_tags": "isolated on a solid flat white background, zero shadows, no floor textures, clean edges, easy to crop",
                "negative_prompt": "realistic, 3d, rendering, sketch, draft, blurry, lowres, dark background, shadows on wall, platform, ground textures"
            },
            "semi_realistic": {
                "name": "Semi-Realistic Digital Art (半写实数码厚涂)",
                "aspect_ratio": "2:3",
                "imagen_tags": "semi-realistic fantasy digital painting, high-end concept art, soft volumetric lighting, intricate fabric textures, smooth skin shading",
                "dalle_desc": "A stunning semi-realistic digital illustration, detailed concept art painting, soft volumetric lighting, intricate details on outfits, delicate skin and hair rendering.",
                "isolation_tags": "isolated on a solid flat neutral gray background, studio lighting, zero floor reflection, sharp clean margins",
                "negative_prompt": "flat cartoon, anime cel shading, sketch, photorealistic, 3d model, shadows on wall, messy borders"
            },
            "chibi": {
                "name": "Chibi SD Character (Cute Q版二头身)",
                "aspect_ratio": "1:1",
                "imagen_tags": "chibi style, 2-headed scale, super deformed, cute adorable expression, big shiny eyes, rounded soft shapes, simple flat colors",
                "dalle_desc": "An adorable chibi style illustration, super-deformed 2-headed scale, extremely cute facial expression, large sparkling eyes, soft shapes, clean outline.",
                "isolation_tags": "isolated on a plain white background, solid background, zero shadows, clean borders",
                "negative_prompt": "tall proportions, realistic, complex textures, complex shading, dark background, shadows"
            },
            "character_sheet": {
                "name": "Concept Art Character Sheet (多视角/三视图)",
                "aspect_ratio": "16:9",
                "imagen_tags": "character design concept sheet, multi-angle view, front view, side view, back view, standing full body, orthographic projection, detailed design turnarounds",
                "dalle_desc": "A character design concept sheet showing multiple views of the same character, including a full-body front view, a full-body side view, and a full-body back view. Arranged in an orthographic character design style.",
                "isolation_tags": "arranged horizontally on a solid flat white background, zero shadows, clean margins",
                "negative_prompt": "perspective view, dynamic poses, background decorations, shadows, realistic photo, sketch"
            }
        }
    }
    
    path = Path(__file__).resolve().parent.parent / "resources" / "sprite_generation_templates.yaml"
    if path.exists() and yaml:
        try:
            with open(path, "r", encoding="utf-8") as f:
                data = yaml.safe_load(f)
                if data and "styles" in data:
                    return data
        except Exception as e:
            print(f"[Warning] Failed to load templates from yaml: {e}. Using built-in defaults.")
            
    return default_templates

def generate_prompts(char_name, appearance, outfit, pose, style_key, templates):
    style = templates["styles"].get(style_key, templates["styles"]["anime"])
    
    # 1. DALL-E 3 Progressive Assembly
    dalle_base = f"A full-body illustration of {char_name}. {appearance}. {outfit}."
    if pose:
        dalle_base += f" Standing in a {pose}."
    else:
        dalle_base += " Standing in a natural pose."
        
    dalle_sprite = f"A masterfully drawn full-body sprite of {char_name}. {appearance}. {outfit}. "
    if pose:
        dalle_sprite += f"The character is in a {pose}. "
    else:
        dalle_sprite += "The character is standing in a standard forward-facing pose. "
    
    dalle_sprite += f"Style: {style['dalle_desc']} "
    dalle_sprite += f"Background: The character is completely {style['isolation_tags']}."
    
    # 2. Google Imagen 3 (大香蕉) Progressive Assembly (Tokens matter first!)
    if style_key == "character_sheet":
        imagen_sprite = f"character design concept sheet, multi-angle view, front view, side view, back view, standing full body, orthographic turnaround, {char_name}, {appearance}, {outfit}, {style['imagen_tags']}, {style['isolation_tags']} --ar {style['aspect_ratio']}"
    else:
        imagen_sprite = f"full body sprite, {char_name}, {appearance}, {outfit}, {pose if pose else 'standing pose'}, {style['imagen_tags']}, {style['isolation_tags']} --ar {style['aspect_ratio']}"

    return {
        "dalle_base": dalle_base,
        "dalle_sprite": dalle_sprite,
        "imagen_sprite": imagen_sprite,
        "style_name": style["name"],
        "negative": style["negative_prompt"],
        "aspect_ratio": style["aspect_ratio"]
    }

def main():
    parser = argparse.ArgumentParser(description="Progressive AI Sprite & Character Art Prompter")
    parser.add_argument("--name", type=str, default="Saya", help="Name of the character")
    parser.add_argument("--appearance", type=str, default="short messy charcoal-black hair, energetic purple eyes, cheerful expression", help="Character appearance/anatomy details")
    parser.add_argument("--outfit", type=str, default="dark grey witch robe, large bright yellow collar bow, pointed black witch hat with ribbon", help="Character clothing layers and accessories")
    parser.add_argument("--pose", type=str, default="holding a wooden magic broom in one hand, waving happily with the other", help="Character pose or action")
    parser.add_argument("--style", type=str, choices=["anime", "semi_realistic", "chibi", "character_sheet"], default="anime", help="Aesthetic style category")
    
    args = parser.parse_args()
    templates = load_templates()
    
    # Check if run interactively with no arguments
    if len(sys.argv) == 1:
        print("="*60)
        print("     🌟 PROGRESSIVE CHARACTER ART & SPRITE PROMPTER 🌟")
        print("="*60)
        args.name = input("1. Character Name (角色名称) [Saya]: ").strip() or "Saya"
        args.appearance = input("2. Appearance/Anatomy (外貌/眼睛/发色) \n   [short messy charcoal-black hair, energetic purple eyes]: ").strip() or "short messy charcoal-black hair, energetic purple eyes"
        args.outfit = input("3. Outfit & Clothes (服装/服饰) \n   [dark grey witch robe, large bright yellow collar bow, pointed black hat]: ").strip() or "dark grey witch robe, large bright yellow collar bow, pointed black hat"
        args.pose = input("4. Pose/Action (站姿/动作) \n   [holding a wooden magic broom in one hand, waving happily]: ").strip() or "holding a wooden magic broom in one hand, waving happily"
        
        print("\nStyles available:")
        for idx, (k, v) in enumerate(templates["styles"].items(), 1):
            print(f"  [{idx}] {k} - {v['name']}")
        style_choice = input("\nSelect Style [1]: ").strip()
        choices = list(templates["styles"].keys())
        if style_choice.isdigit() and 1 <= int(style_choice) <= len(choices):
            args.style = choices[int(style_choice) - 1]
        else:
            args.style = "anime"
            
    res = generate_prompts(args.name, args.appearance, args.outfit, args.pose, args.style, templates)
    
    print("\n" + "="*80)
    print(f"🎨 PROMPT SPECIFICATION CARD: {args.name.upper()} ({res['style_name']})")
    print("="*80)
    
    print("\n--- 🌟 1. PROGRESSIVE GATEWAY CHECKLIST (生图递进校对) ---")
    print("  [Stage 1: Anatomy] Verify hair, face, eye color & emotional expression.")
    print("  [Stage 2: Clothing] Verify layers, accessories & accessory colors.")
    print("  [Stage 3: Pose/Broom] Ensure holding objects/pose makes physical sense.")
    print("  [Stage 4: Background] Verify plain white backdrop for transparent cutout.")
    print("  [Stage 5: Calibration] Choose between Cel anime or high-fidelity render.")
    
    print("\n--- 🤖 2. OPENAI DALL-E 3 SPRITE PROMPT (天然语言描述) ---")
    print(f"\n{res['dalle_sprite']}\n")
    
    print("--- 🍌 3. GOOGLE IMAGEN 3 ('大香蕉') PROMPT (词条首发权重) ---")
    print(f"\n{res['imagen_sprite']}\n")
    
    print("--- 🚫 4. SUGGESTED NEGATIVE PROMPT (Imagen 3 负面词) ---")
    print(f"{res['negative']}")
    
    print("\n" + "="*80)
    print("✨ Copy and paste the prompt above directly into DALL-E 3 or Google Imagen 3.")
    print("="*80)

if __name__ == "__main__":
    main()
