# 伊蕾娜单一角色与世界观官方设定参考槽位说明 (`Characters/Elaina/Settei/refs/`)

本目录存放从官方站点 [`https://majotabi.jp/`](https://majotabi.jp/) 与公式配色设定整理得到的伊蕾娜及世界观参考底图，由 `elaina-core` (`infra/loader/settei.rs`) 在生图时按场景自动挂载：

- **`official_c2c_robed_standing.png`**（槽位 `robed_standing_anchor`）
  - **官方来源**：`https://majotabi.jp/assets/character/c1.png`（C2C 动画官方站立全身与脱帽表情附页）
  - **约束范围**：宽檐带三角缺口黑魔女帽（`#231F27` / 内衬 `#9B6B82`）、帽尖八芒星金吊坠（`#DFBE6F`）、敞怀宽袖黑袍与浅紫灰菱格袖口（`#B8B2C8`）、荷叶紫粉下摆内衬（`#C99BB0`）、左胸六芒星三蓝水滴胸针（`#2D5DA1`）与全身比例。
- **`official_c2c_expressions.jpg`**（槽位 `face_expression_anchor`）
  - **官方来源**：`majotabi.jp` 动画剧照与主视觉高清晰度伊蕾娜单人特写 `2×2` 拼图
  - **约束范围**：锁定 `#4D5193` 琉璃紫靛虹膜（上阴影 `#353166` / 下高光 `#9B92D8`）、脱帽头顶微弯呆毛弧度，以及右肩淡粉蝴蝶结三股辫（`#F4AFBE`）与左肩金环束发（`#D4AF5A`）的不对称前发结构。
- **`official_elaina_wardrobe_details.jpg`**（槽位 `wardrobe_props_anchor`）
  - **官方来源**：`majotabi.jp` 主视觉 `top-main/5`、`3`、`8` 高分辨率伊蕾娜局部裁切三联版
  - **约束范围**：室内脱袍无袖竖向荷叶褶白衬衣（`#F8F7FA`）+ 琥珀黄丝带领结（`#D29B4B`）、左胸六芒星胸针近景，以及魔女帽三角缺口与宽袖菱格滚边细节。
- **`official_uchio_daylight_backdrop.jpg`**（槽位 `world_style_profile.empty_backdrop_slots.daylight`）
  - **官方来源**：`https://majotabi.jp/images/top-main/3/vis.jpg`（内尾和正昼光海滨石砌城邦原画空镜）
  - **约束范围**：仅用于 `EmptyBackdrop`（或明确“纯风景/空镜/无人物”生图），确保无人物/无剪影干扰。
- **`official_uchio_twilight_backdrop.jpg`**（槽位 `world_style_profile.empty_backdrop_slots.twilight`）
  - **官方来源**：`https://majotabi.jp/images/top-main/1/vis.jpg` 纯净城邦裁切区（已剔除右侧崖壁石雕人像）
  - **约束范围**：仅用于薄暮/黄昏/夜景/灯火类纯空镜，锁定 `#4A477A` 薄暮天顶与 `#E39B5C` / `#F5C76B` 暖灯余晖。
- **`elaina_official_color_mapping_card.png`**（人工核对卡）
  - **用途**：供审阅伊蕾娜 15 项官方色彩 Token 与防漂移规则使用，不作为每次 API 多参考图上传的占用槽位。
