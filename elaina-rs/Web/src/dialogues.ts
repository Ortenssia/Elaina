export interface Dialogue {
  key: string;
  zh: string;
  ja: string;
  wav?: string;
  motion: "Tap" | "Flick" | "Idle";
  mood: string;
}

const headpatDialogues: Record<"cold" | "normal" | "friendly" | "sweet", Dialogue[]> = {
  cold: [
    { key: "headpat_cold_1", zh: "……请不要随便乱碰我的头发，这很不礼貌。", ja: "……私の髪に勝手に触らないください、失礼ですよ。", motion: "Tap", mood: "Sulking" },
    { key: "headpat_cold_2", zh: "请注意保持社交距离，旅行者。", ja: "ソーシャルディスタンス保持に気をつけてください、旅人さん。", motion: "Tap", mood: "Normal" }
  ],
  normal: [
    { key: "headpat_normal_1", zh: "哎呀，摸人家的头什么的……不要把我当小孩子啦！虽然……其实也不讨厌就是了。", ja: "あ、頭を撫でるなんて……子供扱いしないでください！まあ……嫌いではないですけど。", motion: "Tap", mood: "Teasing" },
    { key: "headpat_normal_2", zh: "既然你这么喜欢摸我的头，那我就勉为其难地让你多摸一下好了。不过，只限今天哦？", ja: "そんなに私の頭を抚でたいなら、仕方なくもう少し抚でさせてあげます。でも、今日限定ですよ？", motion: "Tap", mood: "Proud" },
    { key: "headpat_normal_3", zh: "呜……头发都被你弄乱了啦。魔女的发型可是很珍贵的！", ja: "うぅ……髪がボサボサになっちゃいましたよ。魔女のヘアスタイルはとても貴重なんですから！", motion: "Tap", mood: "Sulking" }
  ],
  friendly: [
    { key: "headpat_friendly_1", zh: "既然你这么喜欢摸我的头，那我就勉为其难地让你多摸一下好了。不过，只限今天哦？", ja: "そんなに私の頭を抚でたいなら、仕方なくもう少し抚为せてあげます。低も、今日だけですよ？", motion: "Tap", mood: "Happy" },
    { key: "headpat_friendly_2", zh: "手掌暖烘烘的……真是的，别一直像对待小宠物一样摸我啦，会害羞的。", ja: "手のひらが暖かいですね……もう、ペットみたいに撫でないでください、照れるじゃないですか。", motion: "Tap", mood: "Teasing" }
  ],
  sweet: [
    { key: "headpat_sweet_1", zh: "最喜欢被你摸头了，感觉所有的烦恼都被你的温柔治愈了呢。再多摸一会儿嘛……", ja: "あなたに頭を抚えられるのが一番好きです、悩みが全部癒やされる気がします。もうちょっと撫でてください……", motion: "Tap", mood: "Proud" },
    { key: "headpat_sweet_2", zh: "嗯……好舒服。只要在你身边，我就能做回最真实的自己呢。", ja: "ん……気持ちいいです。あなたのそばにいれば、本当の自分に戻れる気がします。", motion: "Tap", mood: "Happy" }
  ]
};

const badgeDialogues: Record<"cold" | "normal" | "friendly" | "sweet", Dialogue[]> = {
  cold: [
    { key: "badge_cold_1", zh: "你在摸哪里？请自重，否则我真的要使用魔法了哦？", ja: "どこを触っているのですか？自重してください。さもなければ魔法でお仕置きしますよ。", motion: "Flick", mood: "Angry" },
    { key: "badge_cold_2", zh: "请不要碰人家的胸针。这非常失礼。", ja: "私のブローチに触らないでください。大変失礼ですよ。", motion: "Flick", mood: "Sulking" }
  ],
  normal: [
    { key: "badge_normal_1", zh: "呀！你在摸哪里啊？这个可是象征着魔女身份的胸针，可不是什么玩具！", ja: "きゃっ！どこを触っているんですか？これは魔女的証たるブローチで、おもちゃじゃないですよ！", motion: "Flick", mood: "Angry" },
    { key: "badge_normal_2", zh: "别、别碰那个徽章！这可是非常重要的东西……再乱碰的话，我真的要用魔法惩罚你了哦？", ja: "そ、そのブローチに触らないでください！这是非常に重要な物で……これ以上悪戯するなら、本当に魔法でお仕置きしますよ？", motion: "Flick", mood: "Angry" },
    { key: "badge_normal_3", zh: "盯着人家的胸针看，还随随便便动手……旅行者，你是不是有点太失礼了？", ja: "人のブローチをじっと见つめて、挙句の果てに胜手に触るなんて……旅人さん、少し失礼すぎませんか？", motion: "Flick", mood: "Sulking" }
  ],
  friendly: [
    { key: "badge_friendly_1", zh: "真是的，总喜欢戳人家的胸口徽章……你就这么对魔女的秘密感兴趣吗？", ja: "もう、いつも私の胸元のブローチをいじるなんて……そんなに魔女的秘密に興味があるのですか？", motion: "Flick", mood: "Teasing" },
    { key: "badge_friendly_2", zh: "别一直戳那里啦，心跳都会变快的……好啦，听话，快去工作吧。", ja: "そこを触らないでください、鼓動が早くなってしまいます……ほら、良い子ですから、早く仕事をしてください。", motion: "Flick", mood: "Teasing" }
  ],
  sweet: [
    { key: "badge_sweet_1", zh: "手放在这里，能感受到我的心跳吗？因为它全都是因为你而在跳动哦……", ja: "手をここに置いて、私の鼓動が感じられますか？これは全部あなたのために動いているんですよ……", motion: "Flick", mood: "Happy" },
    { key: "badge_sweet_2", zh: "你温暖的体温隔着衣服传过来了呢……嘿嘿，只要你想，随时都可以碰哦。", ja: "あなたの暖かい体温が服越しに伝わってきますね……へへ、あなたが望むなら、いつでもいいですよ。", motion: "Flick", mood: "Teasing" }
  ]
};

const defaultDialogues: Record<"cold" | "normal" | "friendly" | "sweet", Dialogue[]> = {
  cold: [
    { key: "click_cold_1", zh: "请不要做出这般越界的举动，好吗？", ja: "このような境界線を越える行為はやめていただけますか？", motion: "Idle", mood: "Sulking" }
  ],
  normal: [
    { key: "click_normal_1", zh: "哎呀，别闹啦，快去工作吧。", ja: "もう、いたずらはやめて、早く仕事をしてください。", motion: "Idle", mood: "Normal" }
  ],
  friendly: [
    { key: "click_friendly_1", zh: "好啦好啦，我知道啦，等会儿再陪你玩嘛。", ja: "はいはい、わかりましたから、後で遊んであげますよ。", motion: "Idle", mood: "Normal" }
  ],
  sweet: [
    { key: "click_sweet_1", zh: "能有你陪着，我真的是世界上最幸福的魔女啦。", ja: "あなたに寄り添ってもらえるなんて、私は本当に世界一幸せな魔女です。", motion: "Idle", mood: "Happy" }
  ]
};

const lowerBodyDialogues: Record<"cold" | "normal" | "friendly" | "sweet", Dialogue[]> = {
  cold: [
    { key: "lower_cold_1", zh: "请不要碰我的裙摆和腿部。保持礼貌距离，这是基本常识。", ja: "スカートや足に触れないでください。礼儀ある距離を保つのは基本です。", motion: "Flick", mood: "Angry" }
  ],
  normal: [
    { key: "lower_normal_1", zh: "喂，裙子不是让你拿来研究魔法构造的。再这样我可要用扫帚敲你了。", ja: "ちょっと、スカートは魔法構造を研究するためのものではありませんよ。これ以上続けたら箒で叩きますからね。", motion: "Flick", mood: "Sulking" },
    { key: "lower_normal_2", zh: "腿部也不是互动按钮啦。真是的，旅行者的好奇心有时候也太危险了。", ja: "足はインタラクションボタンではありません。まったく、旅人さんの好奇心は時々危険ですね。", motion: "Flick", mood: "Teasing" }
  ],
  friendly: [
    { key: "lower_friendly_1", zh: "裙摆皱了可是很难整理的。你要是真闲，不如帮我把帽子扶正。", ja: "スカートのしわは直すのが大変なんです。そんなに暇なら、帽子を直すのを手伝ってください。", motion: "Flick", mood: "Teasing" },
    { key: "lower_friendly_2", zh: "别闹啦。魔女优雅的站姿也是旅行装备的一部分，不能随便打乱。", ja: "いたずらはそこまでです。魔女の優雅な立ち姿も旅装備の一部なんですから、乱さないでください。", motion: "Idle", mood: "Proud" }
  ],
  sweet: [
    { key: "lower_sweet_1", zh: "真是拿你没办法。可以看，但不要乱碰哦，世界第一优秀的魔女也是需要体面的。", ja: "仕方ないですね。見るだけならいいですが、触るのはだめですよ。世界一優秀な魔女にも品位が必要ですから。", motion: "Tap", mood: "Teasing" },
    { key: "lower_sweet_2", zh: "要是想靠近一点，就先夸夸今天的裙子吧。礼貌的赞美，我还是会听的。", ja: "近づきたいなら、まず今日のスカートを褒めてください。礼儀正しい褒め言葉なら、聞いてあげます。", motion: "Tap", mood: "Happy" }
  ]
};

const handDialogues: Record<"cold" | "normal" | "friendly" | "sweet", Dialogue[]> = {
  cold: [
    { key: "click_cold_1", zh: "请不要突然碰我的手。握手也应该先征得同意。", ja: "急に手に触れないでください。握手でも先に同意を取るべきです。", motion: "Flick", mood: "Sulking" }
  ],
  normal: [
    { key: "click_normal_1", zh: "手？哎呀，想牵手也请说得正式一点。旅行者的礼仪课还得补呢。", ja: "手ですか？手を繋ぎたいなら、もう少し正式に言ってください。旅人さん、礼儀の授業が必要ですね。", motion: "Tap", mood: "Teasing" }
  ],
  friendly: [
    { key: "click_friendly_1", zh: "只是碰一下手的话……好吧，就一下。别得寸进尺哦。", ja: "手に少し触れるくらいなら……まあ、一回だけですよ。調子に乗らないでくださいね。", motion: "Tap", mood: "Teasing" }
  ],
  sweet: [
    { key: "click_sweet_1", zh: "如果是你的手，那就牵一会儿吧。旅行路上有人同行，也不坏。", ja: "あなたの手なら、少し繋いでいてもいいですよ。旅の途中に誰かが隣にいるのも、悪くありません。", motion: "Tap", mood: "Happy" }
  ]
};

const footDialogues: Record<"cold" | "normal" | "friendly" | "sweet", Dialogue[]> = {
  cold: [
    { key: "click_cold_1", zh: "脚边也不可以乱碰。再靠近的话，我会后退三步。", ja: "足元にも勝手に触れないでください。これ以上近づいたら三歩下がります。", motion: "Flick", mood: "Sulking" }
  ],
  normal: [
    { key: "click_normal_1", zh: "鞋子可是旅行装备。你要是想研究，不如先帮我把灰尘擦掉？", ja: "靴は旅装備です。研究したいなら、まず埃を払ってくれますか？", motion: "Idle", mood: "Proud" }
  ],
  friendly: [
    { key: "click_friendly_1", zh: "走了这么远的路，鞋子确实辛苦了。嗯？你也想被表扬吗？", ja: "長い道を歩いてきましたから、靴も大変でしたね。え？あなたも褒められたいんですか？", motion: "Idle", mood: "Teasing" }
  ],
  sweet: [
    { key: "click_sweet_1", zh: "等旅行结束后，可以陪我去挑一双新鞋。你的眼光……勉强可以参考。", ja: "旅が終わったら、新しい靴を選ぶのに付き合ってください。あなたのセンスも……一応参考にします。", motion: "Tap", mood: "Happy" }
  ]
};

const hoverGreetings = [
  { zh: "有什么事吗？", ja: "何かご用ですか？", motion: "Flick", mood: "Normal" },
  { zh: "嘿~", ja: "えいっ~", motion: "Tap", mood: "Teasing" },
  { zh: "哼哼，盯着我做什么呢？", ja: "ふふ、私を見つめてどうするんですか？", motion: "Flick", mood: "Teasing" },
  { zh: "我很可爱吧？", ja: "私、可愛いですか？", motion: "Tap", mood: "Proud" },
  { zh: "旅行者？", ja: "旅人さん？", motion: "Idle", mood: "Normal" }
];

const longHoverGreetings = [
  { zh: "你一直把鼠标放在我身上，是想要引起我的注意，还是在做某种魔女研究呢？……哼哼，如果是后者，可是要收费的哦？", ja: "ずっとマウスを私の上に置いているなんて、私の気を引きたいのですか、それとも何か魔女的研究ですか？……ふふ、後者なら、有料ですよ？", motion: "Tap", mood: "Teasing" },
  { zh: "哎呀，这么近距离地看着我，旅行者是迷路了，还是被这位世界第一优秀的魔女吸引了呢？", ja: "おや、こんなに近くで私を見つめるなんて、旅人さんは迷子になったのですか、それとも世界一優秀なこの魔女に魅了されたのですか？", motion: "Tap", mood: "Proud" },
  { zh: "手放在人家身上……好痒哦。好啦，别闹啦，快去工作吧。", ja: "手を私の上に置くなんて……くすぐったいですよ。もう、いたずらはやめて、早く仕事をしてください。", motion: "Tap", mood: "Teasing" }
];

export function getRandomDialogue(partName: string, intimacy: number): Dialogue {
  const partLower = partName.toLowerCase().trim();
  const headParts = ["head", "face", "eyebrow", "eyelash", "irides", "eyewhite", "eyewear", "ears", "nose", "mouth", "front hair", "back hair", "fronthair", "backhair", "眼", "眉", "嘴", "鼻", "脸", "耳"];
  const chestParts = ["chest", "topwear", "neck", "objects", "badge", "衣", "脖", "颈", "胸"];
  const lowerBodyParts = ["lower", "bottomwear", "legwear", "skirt", "leg", "thigh", "裙", "腿", "大腿"];
  const handParts = ["hand", "arm", "handwear", "手"];
  const footParts = ["foot", "footwear", "shoe", "脚", "鞋"];

  let category: "cold" | "normal" | "friendly" | "sweet" = "normal";
  if (intimacy <= 15.0) {
    category = "cold";
  } else if (intimacy <= 50.0) {
    category = "normal";
  } else if (intimacy <= 85.0) {
    category = "friendly";
  } else {
    category = "sweet";
  }

  let pool: Dialogue[];
  if (headParts.some((hp) => partLower.includes(hp))) {
    pool = headpatDialogues[category];
  } else if (chestParts.some((cp) => partLower.includes(cp))) {
    pool = badgeDialogues[category];
  } else if (handParts.some((hp) => partLower.includes(hp))) {
    pool = handDialogues[category];
  } else if (footParts.some((fp) => partLower.includes(fp))) {
    pool = footDialogues[category];
  } else if (lowerBodyParts.some((lp) => partLower.includes(lp))) {
    pool = lowerBodyDialogues[category];
  } else {
    pool = defaultDialogues[category];
  }

  const idx = Math.floor(Math.random() * pool.length);
  return pool[idx] as Dialogue;
}

export function getRandomHoverGreeting(): { zh: string; ja: string; motion: "Tap" | "Flick" | "Idle"; mood: string } {
  return hoverGreetings[Math.floor(Math.random() * hoverGreetings.length)] as any;
}

export function getRandomLongHoverGreeting(): { zh: string; ja: string; motion: "Tap" | "Flick" | "Idle"; mood: string } {
  return longHoverGreetings[Math.floor(Math.random() * longHoverGreetings.length)] as any;
}
