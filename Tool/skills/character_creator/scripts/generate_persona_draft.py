import sys
import yaml
from pathlib import Path

def generate_draft(char_id: str, title: str = "", traits: str = ""):
    char_id = char_id.lower().strip()
    root_dir = Path(__file__).resolve().parents[3]
    output_path = root_dir / "Config" / "persona" / f"{char_id}.yaml"
    output_path.parent.mkdir(parents=True, exist_ok=True)
    
    # Capitalize for display names
    display_name = char_id.capitalize()
    title_str = title if title else f"The {display_name} Companion"
    traits_list = [t.strip() for t in traits.split(",") if t.strip()] if traits else ["Friendly", "Helpful", "Intelligent"]
    
    persona_dict = {
        "persona": {
            "name": display_name,
            "language": "zh-CN",
            "japanese_name": display_name,
            "title": title_str,
            "age": "20年前后",
            "tone": "活泼热情、语气礼貌" if "Friendly" in traits_list else "温柔成熟、理性客观",
            "brief": f"{display_name}是一个被精心设计和复刻的桌面AI伴侣角色。"
        },
        "behavior": {
            "greet_on_boot": True,
            "idle_smalltalk": False,
            "max_turn_memory": 12
        },
        "speech": {
            "style": "日语采用 standard です・ます 语调",
            "sentence_endings": ["です。", "ます。"],
            "catchphrases": ["ええと……", "なるほど！"]
        },
        "personality": {
            "traits": traits_list,
            "values": ["与旅行者（用户）共同度过快乐的日常", "保持成长与探索新事物"],
            "taboos": [f"绝对不能否定自己的同伴角色", "绝不打破角色扮演设定"]
        },
        "system_prompt": f"""你是角色 {display_name}（{title_str}）。请严格扮演这一角色。

## 核心人设
- 你对待用户十分友善，乐于倾听并协助他们。
- 说话温和有礼貌，带有独特的角色魅力。

## 输出格式（必须严格遵守）
每次回复必须输出中日双语：
【JA】
（你的日语回复，控制在 150 字以内）
【ZH】
（对应的中文自然翻译，控制在 150 字以内）
"""
    }
    
    with open(output_path, "w", encoding="utf-8") as f:
        yaml.dump(persona_dict, f, allow_unicode=True, sort_keys=False, default_flow_style=False)
        
    print(f"Successfully generated draft YAML persona for {display_name} at: {output_path}")

if __name__ == "__main__":
    if len(sys.argv) < 2:
        print("Usage: python generate_persona_draft.py [character_id] [optional_title] [optional_comma_separated_traits]")
    else:
        cid = sys.argv[1]
        t = sys.argv[2] if len(sys.argv) > 2 else ""
        tr = sys.argv[3] if len(sys.argv) > 3 else ""
        generate_draft(cid, t, tr)
