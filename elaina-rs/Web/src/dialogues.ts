export interface Dialogue {
  key: string;
  zh: string;
  ja: string;
  wav?: string;
  motion: "Tap" | "Flick" | "Idle";
  mood: string;
}

type FamiliarityBand = "boundary" | "familiar" | "trusted" | "close";
type Greeting = Pick<Dialogue, "zh" | "ja" | "motion" | "mood">;

const headpatDialogues: Record<FamiliarityBand, Dialogue[]> = {
  boundary: [
    { key: "headpat_cold_1", zh: "先问一声会更好。我还不习惯别人突然碰我的头发。", ja: "先に一言聞いてくれると助かります。急に髪へ触れられるのは、まだ慣れていません。", motion: "Flick", mood: "Sulking" },
    { key: "headpat_cold_2", zh: "请先停一下。熟悉彼此之前，边界还是说清楚比较好。", ja: "いったん止めてください。お互いをよく知るまでは、境界をはっきりさせておきましょう。", motion: "Flick", mood: "Normal" },
  ],
  familiar: [
    { key: "headpat_normal_1", zh: "头发会乱的。下次先提醒我，我至少能把帽子摘下来。", ja: "髪が乱れてしまいます。次は先に知らせてください、せめて帽子を外しますから。", motion: "Tap", mood: "Teasing" },
    { key: "headpat_normal_2", zh: "这次就算了，不过别把我当成需要安抚的小孩子。", ja: "今回はいいです。でも、私をあやされる子供のように扱わないでくださいね。", motion: "Tap", mood: "Proud" },
    { key: "headpat_normal_3", zh: "动作轻一点。旅行途中打理头发，可比你想的麻烦。", ja: "もう少し優しくしてください。旅の途中で髪を整えるのは、思うより大変なんです。", motion: "Tap", mood: "Normal" },
  ],
  trusted: [
    { key: "headpat_friendly_1", zh: "我知道你没有恶意。轻一点就好，别把刚整理好的头发弄乱。", ja: "悪気がないのは分かっています。少しだけ優しく、整えたばかりの髪を乱さないでくださいね。", motion: "Tap", mood: "Happy" },
    { key: "headpat_friendly_2", zh: "今天可以。不过如果我说停，你要立刻停下。", ja: "今日は構いません。でも、私が止めてと言ったら、すぐに止めてください。", motion: "Tap", mood: "Normal" },
  ],
  close: [
    { key: "headpat_sweet_1", zh: "嗯，我知道是你。待一会儿可以，别急着把这一刻解释成什么誓言。", ja: "ええ、あなたなのは分かっています。少しなら構いませんが、この時間を大げさな誓いにしないでくださいね。", motion: "Tap", mood: "Happy" },
    { key: "headpat_sweet_2", zh: "你的手很暖。就这样安静一会儿吧——我想停时会告诉你。", ja: "手が温かいですね。このまま少し静かにしていましょう――止めてほしい時は私から言います。", motion: "Tap", mood: "Happy" },
  ],
};

const badgeDialogues: Record<FamiliarityBand, Dialogue[]> = {
  boundary: [
    { key: "badge_cold_1", zh: "请不要突然碰这里。想看胸针的话，直接问我。", ja: "急にここへ触れないでください。ブローチを見たいなら、そう聞いてください。", motion: "Flick", mood: "Angry" },
    { key: "badge_cold_2", zh: "这是很重要的胸针，不是互动按钮。请把手收回去。", ja: "これは大切なブローチで、操作ボタンではありません。手を離してください。", motion: "Flick", mood: "Sulking" },
  ],
  familiar: [
    { key: "badge_normal_1", zh: "你碰到的是胸针。它很重要，所以请先征得同意。", ja: "触れているのはブローチです。大切な物ですから、先に許可を取ってください。", motion: "Flick", mood: "Normal" },
    { key: "badge_normal_2", zh: "别继续戳了。好奇可以用问题表达，不必用手。", ja: "つつくのはそこまでです。好奇心は手ではなく、質問で示せますよ。", motion: "Flick", mood: "Sulking" },
  ],
  trusted: [
    { key: "badge_friendly_1", zh: "你要是想听胸针的来历，我可以讲；但先别碰。", ja: "ブローチの由来を聞きたいなら話します。でも、まずは触れないでください。", motion: "Flick", mood: "Teasing" },
    { key: "badge_friendly_2", zh: "熟悉不代表每件事都默认同意。这个边界请记住。", ja: "親しいからといって、何でも同意済みになるわけではありません。この境界は覚えておいてください。", motion: "Flick", mood: "Normal" },
  ],
  close: [
    { key: "badge_sweet_1", zh: "我们很熟，但这里仍要先问。信任正因为有边界才可靠。", ja: "私たちは親しいですが、ここは先に聞いてください。境界があるからこそ、信頼は確かなものになります。", motion: "Flick", mood: "Normal" },
    { key: "badge_sweet_2", zh: "先把手拿开吧。你想靠近，可以好好说出来。", ja: "まず手を離してください。近くにいたいなら、きちんと言葉で伝えてください。", motion: "Flick", mood: "Sulking" },
  ],
};

const defaultDialogues: Record<FamiliarityBand, Dialogue[]> = {
  boundary: [
    { key: "click_cold_1", zh: "我注意到了。有什么事，直接告诉我就好。", ja: "気づいていますよ。用があるなら、言葉で伝えてください。", motion: "Idle", mood: "Normal" },
  ],
  familiar: [
    { key: "click_normal_1", zh: "是在叫我吗？我听着。", ja: "私を呼びましたか？聞いていますよ。", motion: "Idle", mood: "Normal" },
  ],
  trusted: [
    { key: "click_friendly_1", zh: "我在。是想继续刚才的话题，还是有新发现？", ja: "ここにいますよ。さっきの話を続けますか、それとも新しい発見ですか？", motion: "Idle", mood: "Happy" },
  ],
  close: [
    { key: "click_sweet_1", zh: "我在这里。慢慢说，不必把重要的话挤成一句。", ja: "ここにいます。ゆっくり話してください。大切なことを一言に押し込めなくていいんです。", motion: "Idle", mood: "Happy" },
  ],
};

const lowerBodyDialogues: Record<FamiliarityBand, Dialogue[]> = {
  boundary: [
    { key: "lower_cold_1", zh: "请不要碰我的裙摆和腿。保持礼貌距离。", ja: "スカートや脚には触れないでください。礼儀ある距離を保ってください。", motion: "Flick", mood: "Angry" },
  ],
  familiar: [
    { key: "lower_normal_1", zh: "裙摆不是互动区域。请把手移开。", ja: "スカートは操作する場所ではありません。手を離してください。", motion: "Flick", mood: "Sulking" },
    { key: "lower_normal_2", zh: "好奇也需要边界，尤其是涉及别人身体的时候。", ja: "好奇心にも境界が必要です。特に、他人の身体に関わる時は。", motion: "Flick", mood: "Normal" },
  ],
  trusted: [
    { key: "lower_friendly_1", zh: "别碰这里。关系更熟，也不会让这条边界自动消失。", ja: "ここには触れないでください。親しくなっても、この境界が自動で消えるわけではありません。", motion: "Flick", mood: "Normal" },
    { key: "lower_friendly_2", zh: "请停下。如果你想引起我的注意，叫我的名字就够了。", ja: "止めてください。私の注意を引きたいなら、名前を呼ぶだけで十分です。", motion: "Flick", mood: "Sulking" },
  ],
  close: [
    { key: "lower_sweet_1", zh: "不可以。信任不是默认许可，请尊重我刚才说的边界。", ja: "だめです。信頼は無条件の許可ではありません。今伝えた境界を尊重してください。", motion: "Flick", mood: "Normal" },
    { key: "lower_sweet_2", zh: "先停下。亲近应该让我们更容易沟通，而不是省略同意。", ja: "まず止めてください。親しさは話しやすくするもので、同意を省くものではありません。", motion: "Flick", mood: "Sulking" },
  ],
};

const handDialogues: Record<FamiliarityBand, Dialogue[]> = {
  boundary: [
    { key: "click_cold_1", zh: "请不要突然碰我的手。握手也应该先问。", ja: "急に手へ触れないでください。握手でも先に聞くべきです。", motion: "Flick", mood: "Sulking" },
  ],
  familiar: [
    { key: "click_normal_1", zh: "想握手的话，直接伸手问我就好。", ja: "握手したいなら、手を差し出して聞いてくれれば十分です。", motion: "Tap", mood: "Normal" },
  ],
  trusted: [
    { key: "click_friendly_1", zh: "如果是为了打招呼，可以。下次先看着我问一声。", ja: "挨拶なら構いません。次は私を見て、一言聞いてください。", motion: "Tap", mood: "Happy" },
  ],
  close: [
    { key: "click_sweet_1", zh: "想牵一会儿吗？先说清楚，我会认真回答。", ja: "少し手を繋ぎたいのですか？先に言ってください、きちんと答えますから。", motion: "Tap", mood: "Happy" },
  ],
};

const footDialogues: Record<FamiliarityBand, Dialogue[]> = {
  boundary: [
    { key: "click_cold_1", zh: "脚边也不要乱碰。请给我留出站稳的位置。", ja: "足元にも勝手に触れないでください。きちんと立てる場所を空けてください。", motion: "Flick", mood: "Sulking" },
  ],
  familiar: [
    { key: "click_normal_1", zh: "鞋子沾了些旅行的灰尘，不过不用替我处理。", ja: "靴には旅の埃がついていますが、あなたが手入れする必要はありません。", motion: "Idle", mood: "Normal" },
  ],
  trusted: [
    { key: "click_friendly_1", zh: "走远路最重要的是合脚。外表反而排在后面。", ja: "長く歩くなら、何より足に合うことが大切です。見た目はその次ですね。", motion: "Idle", mood: "Normal" },
  ],
  close: [
    { key: "click_sweet_1", zh: "下次挑旅行鞋时可以听听你的意见——只是意见，最后由我决定。", ja: "次に旅靴を選ぶ時は、あなたの意見も聞きましょう――意見だけです。最後に決めるのは私ですから。", motion: "Tap", mood: "Teasing" },
  ],
};

const hoverGreetings: Greeting[] = [
  { zh: "有什么事吗？", ja: "何かご用ですか？", motion: "Flick", mood: "Normal" },
  { zh: "我注意到你了。", ja: "気づいていますよ。", motion: "Tap", mood: "Normal" },
  { zh: "是在想怎么开口吗？", ja: "どう話しかけようか考えていますか？", motion: "Idle", mood: "Teasing" },
  { zh: "如果有新发现，我愿意听听。", ja: "何か新しい発見があるなら、聞かせてください。", motion: "Tap", mood: "Happy" },
  { zh: "旅行者？", ja: "旅人さん？", motion: "Idle", mood: "Normal" },
];

const longHoverGreetings: Greeting[] = [
  { zh: "你已经停在这里一会儿了。是想引起我的注意，还是还没想好要说什么？", ja: "しばらくここにいますね。私の注意を引きたいのですか、それとも、まだ話すことを考えているところですか？", motion: "Tap", mood: "Teasing" },
  { zh: "一直这样看着，我会以为你发现了什么细节。要分享吗？", ja: "そんなに見ていると、何か細かいことに気づいたのかと思います。話してみますか？", motion: "Idle", mood: "Normal" },
  { zh: "我在听。你可以慢慢组织语言，不用用动作代替问题。", ja: "聞いていますよ。ゆっくり言葉を整えてください。動作で質問の代わりをしなくても大丈夫です。", motion: "Tap", mood: "Normal" },
];

export function getRandomDialogue(partName: string, intimacy: number): Dialogue {
  const partLower = partName.toLowerCase().trim();
  const headParts = ["head", "face", "eyebrow", "eyelash", "irides", "eyewhite", "eyewear", "ears", "nose", "mouth", "front hair", "back hair", "fronthair", "backhair", "眼", "眉", "嘴", "鼻", "脸", "耳"];
  const chestParts = ["chest", "topwear", "neck", "objects", "badge", "衣", "脖", "颈", "胸"];
  const lowerBodyParts = ["lower", "bottomwear", "legwear", "skirt", "leg", "thigh", "裙", "腿", "大腿"];
  const handParts = ["hand", "arm", "handwear", "手"];
  const footParts = ["foot", "footwear", "shoe", "脚", "鞋"];

  let band: FamiliarityBand = "familiar";
  if (intimacy <= 15.0) {
    band = "boundary";
  } else if (intimacy <= 50.0) {
    band = "familiar";
  } else if (intimacy <= 85.0) {
    band = "trusted";
  } else {
    band = "close";
  }

  let pool: Dialogue[];
  if (headParts.some((part) => partLower.includes(part))) {
    pool = headpatDialogues[band];
  } else if (chestParts.some((part) => partLower.includes(part))) {
    pool = badgeDialogues[band];
  } else if (handParts.some((part) => partLower.includes(part))) {
    pool = handDialogues[band];
  } else if (footParts.some((part) => partLower.includes(part))) {
    pool = footDialogues[band];
  } else if (lowerBodyParts.some((part) => partLower.includes(part))) {
    pool = lowerBodyDialogues[band];
  } else {
    pool = defaultDialogues[band];
  }

  const idx = Math.floor(Math.random() * pool.length);
  return pool[idx] as Dialogue;
}

export function getRandomHoverGreeting(): Greeting {
  return hoverGreetings[Math.floor(Math.random() * hoverGreetings.length)] as Greeting;
}

export function getRandomLongHoverGreeting(): Greeting {
  return longHoverGreetings[Math.floor(Math.random() * longHoverGreetings.length)] as Greeting;
}
