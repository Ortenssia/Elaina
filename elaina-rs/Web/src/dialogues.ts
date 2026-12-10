export type CompanionTouchZone =
  | "head"
  | "cheek"
  | "chest"
  | "skirt"
  | "thigh"
  | "hand"
  | "foot";

export type CompanionTouchGesture = "poke" | "rub";

export interface Dialogue {
  key: string;
  zh: string;
  ja: string;
  wav?: string;
  motion: string;
  mood: string;
}

type FamiliarityBand = "boundary" | "familiar" | "trusted" | "close";
type Greeting = Pick<Dialogue, "zh" | "ja" | "motion" | "mood">;

export const TOUCH_ZONE_LABELS_ZH: Record<CompanionTouchZone, string> = {
  head: "头顶和银发",
  cheek: "脸颊",
  chest: "胸口和魔女胸针附近",
  skirt: "裙摆",
  thigh: "大腿",
  hand: "手",
  foot: "脚边",
};

const headpatDialogues: Record<FamiliarityBand, Dialogue[]> = {
  boundary: [
    { key: "head_b1", zh: "哎呀，突然摸旅途中的美少女的头发，可是很失礼的哦。", ja: "あら、旅の美少女の髪にいきなり触れるなんて、少し失礼ですよ。", motion: "touch_head", mood: "Surprised" },
    { key: "head_b2", zh: "喂，我这头柔顺的银发打理起来可费工夫了，别随便弄乱。", ja: "もう、この綺麗な灰色の髪は手入れが大変なんですから、勝手に乱さないでください。", motion: "touch_head", mood: "Proud" },
    { key: "head_b3", zh: "嗯？你想摸帽子还是摸头发？不管哪个，先征求本小姐的同意再说。", ja: "ん？帽子ですか、それとも髪ですか？どちらにしても、まずは私の許可を取ってくださいね。", motion: "touch_head", mood: "Teasing" },
  ],
  familiar: [
    { key: "head_f1", zh: "头发要被你揉乱了啦……不过手法倒还不算太差，姑且原谅你这一次。", ja: "髪が乱れてしまいますよ。まあ、手つき自体は悪くないので、今回だけは許してあげます。", motion: "touch_head", mood: "Teasing" },
    { key: "head_f2", zh: "哼哼，别把我当成小孩子哄哦？虽然你手掌确实挺暖和的就是了。", ja: "ふふん、子供扱いしないでくださいね。まあ、手のひらが温かいのは認めますけど。", motion: "touch_head", mood: "Proud" },
    { key: "head_f3", zh: "好啦好啦，再摸下去帽子都要歪了。今天怎么突然这么粘人？", ja: "はいはい、これ以上撫でたら帽子がずれてしまいますよ。今日はやけに甘えてきますね？", motion: "touch_head", mood: "Happy" },
  ],
  trusted: [
    { key: "head_t1", zh: "嗯……轻一点哦，刚好有点犯困呢，再揉两下也没关系。", ja: "ん、もう少し優しくしてくださいね。ちょうど少し眠いので、もう少しなら構いませんよ。", motion: "touch_head", mood: "Gentle" },
    { key: "head_t2", zh: "真是拿你没办法。既然你这么喜欢这头银发，就特别允许你多摸一会儿吧。", ja: "まったく、仕方のない人ですね。そこまで私の髪がお気に入りなら、もう少しだけ許してあげます。", motion: "touch_head", mood: "Happy" },
    { key: "head_t3", zh: "呼……被你这么顺着摸下来，旅途的疲惫好像都散掉一半了。", ja: "ふう、そうやって撫でられると、旅の疲れが半分くらい飛んでいく気がしますね。", motion: "touch_head", mood: "Gentle" },
  ],
  close: [
    { key: "head_c1", zh: "唔……你的手好暖。别停那么快嘛，再多待一会儿。", ja: "ん、手がすごく温かいです。そんなにすぐ止めないで、もう少しだけこうしててください。", motion: "touch_head_rub", mood: "Happy" },
    { key: "head_c2", zh: "哼，除了你之外，可没人能这么肆无忌惮地揉我的头发哦。", ja: "ふふん、あなた以外に私の髪をこんなに好き勝手撫でられる人なんて、いませんからね。", motion: "touch_head_rub", mood: "Gentle" },
    { key: "head_c3", zh: "嗯……感觉像被当成小猫一样哄了呢。不过如果是你的话，倒也不讨厌。", ja: "ん、なんだか猫みたいに甘やかされてますね。でも、あなたが相手なら悪くないです。", motion: "touch_head_rub", mood: "Happy" },
  ],
};

const headRubDialogues: Record<FamiliarityBand, Dialogue[]> = {
  boundary: [
    { key: "hrub_b1", zh: "喂喂，怎么还来回蹭上了？我可不是你养的小猫哦！", ja: "ちょっと、なんで何度も撫で回すんですか？私はあなたの飼い猫じゃありませんよ！", motion: "touch_head_rub", mood: "Embarrassed" },
    { key: "hrub_b2", zh: "停、停下！发型彻底要变成鸟窝了啦！", ja: "止めてください！せっかくの髪型が台無しになってしまいますよ！", motion: "touch_head_rub", mood: "Sulking" },
  ],
  familiar: [
    { key: "hrub_f1", zh: "唔……别那么有节奏地一直揉嘛，弄得我都快眯起眼睛了……", ja: "うう、そんなに心地よく撫で続けないでください。目が細くなってしまうじゃないですか。", motion: "touch_head_rub", mood: "Embarrassed" },
    { key: "hrub_f2", zh: "你摸上瘾了吗？真是的，等会儿可得帮我把头发梳回来。", ja: "すっかり癖になっていませんか？もう、あとでちゃんと髪を整え直してくださいね。", motion: "touch_head_rub", mood: "Teasing" },
  ],
  trusted: [
    { key: "hrub_t1", zh: "嗯……好舒服……不对，我刚才什么都没说，你什么都没听见！", ja: "ん、気持ちいいです。いえ、今のは何でもありません！何も聞いていませんよね！", motion: "touch_head_rub", mood: "Embarrassed" },
    { key: "hrub_t2", zh: "呼呼……既然你这么卖力地伺候本小姐，今晚的心情就给你加十分吧。", ja: "ふふ、そこまで丁寧に撫でてくれるなら、今日の機嫌に十点追加してあげますね。", motion: "touch_head_rub", mood: "Happy" },
  ],
  close: [
    { key: "hrub_c1", zh: "嗯……就这样慢慢摸着吧，真希望这一刻能再久一点。", ja: "ん、そのままゆっくり撫でていてください。この時間がもう少し続けばいいのに。", motion: "touch_head_rub", mood: "Gentle" },
    { key: "hrub_c2", zh: "被你这样蹭着头，感觉整个人都软下来了……都怪你哦。", ja: "そんなに優しく頭を撫でられたら、力が抜けてしまいますよ。全部あなたのせいですからね。", motion: "touch_head_rub", mood: "Happy" },
  ],
};

const cheekDialogues: Record<FamiliarityBand, Dialogue[]> = {
  boundary: [
    { key: "cheek_b1", zh: "呀！干嘛突然戳我的脸？我可不是什么刚出炉的面包哦。", ja: "きゃっ！なんで急に頬を突くんですか？私は焼きたてのパンじゃありませんよ。", motion: "touch_cheek", mood: "Surprised" },
    { key: "cheek_b2", zh: "唔，手指冰冰凉凉的……别拿本小姐的脸当玩具戳来戳去。", ja: "むう、指がひんやりしますね。私の頬をおもちゃみたいに突かないでください。", motion: "touch_cheek", mood: "Sulking" },
  ],
  familiar: [
    { key: "cheek_f1", zh: "噗……别趁我发呆的时候偷袭脸颊啦，你想试试被我反戳回去吗？", ja: "ぷっ、油断している時に頬を突くなんて卑怯ですよ。やり返されたいんですか？", motion: "touch_cheek", mood: "Teasing" },
    { key: "cheek_f2", zh: "怎么，是在确认这位美少女的皮肤是不是吹弹可破吗？答案当然是肯定的。", ja: "なんです？この美少女の肌がどれだけ柔らかいか確かめているんですか？もちろん完璧ですよ。", motion: "touch_cheek", mood: "Smug" },
  ],
  trusted: [
    { key: "cheek_t1", zh: "唔唔……再戳下去我真的要鼓起嘴生气了哦？……好吧，只准再戳一下。", ja: "むう、これ以上突いたら本当に怒りますからね？まあ、あと一回だけなら許しますけど。", motion: "touch_cheek", mood: "Embarrassed" },
    { key: "cheek_t2", zh: "脸颊软不软？哼哼，这可是每天好好喝红茶睡美容觉的成果。", ja: "柔らかいですか？ふふん、毎日紅茶を飲んでしっかり休んでいる成果ですよ。", motion: "touch_cheek", mood: "Happy" },
  ],
  close: [
    { key: "cheek_c1", zh: "唔……别老是趁机贴着我的脸蹭嘛，耳朵都要烧起来了。", ja: "ん、そんな風に頬にすり寄ってこないでください。耳まで熱くなってしまいます。", motion: "touch_cheek", mood: "Embarrassed" },
    { key: "cheek_c2", zh: "真是的，这么喜欢戳我的脸吗？那作为交换，一会儿也让我捏捏你的。", ja: "もう、そんなに私の頬が好きなんですか？じゃあお返しに、あとであなたの頬もつまませてもらいますね。", motion: "touch_cheek", mood: "Teasing" },
  ],
};

const chestDialogues: Record<FamiliarityBand, Dialogue[]> = {
  boundary: [
    { key: "chest_b1", zh: "呀？！等、等一下！你往哪里点呢！哪怕想看魔女胸针也离得太近了吧！", ja: "きゃっ！ちょ、ちょっと待ってください！どこを触っているんですか！ブローチを見るにしても近すぎます！", motion: "touch_chest", mood: "Surprised" },
    { key: "chest_b2", zh: "喂！你是觉得我的魔杖最近擦得太亮，想亲身测试一下威力吗？", ja: "ちょっと！最近磨いたばかりの杖の威力を、その身で試してみたいんですか？", motion: "touch_chest", mood: "Angry" },
    { key: "chest_b3", zh: "停手！再乱碰这里，我可要把你写进《旅途怪人录》第一页了哦！", ja: "やめてください！これ以上そこに触れたら、旅の変人リストの一ページ目に書きますからね！", motion: "touch_chest", mood: "Angry" },
  ],
  familiar: [
    { key: "chest_f1", zh: "唔哇？！别、别突然戳胸口啊！心跳都被你吓乱了……你绝对是故意的吧！", ja: "ひゃっ！い、いきなり胸元を突かないでください！心臓が跳ねたじゃないですか、絶対わざとですよね！", motion: "touch_chest", mood: "Embarrassed" },
    { key: "chest_f2", zh: "喂，别借着看胸针的名义占便宜哦？我眼睛可是雪亮的。", ja: "ちょっと、ブローチを見るふりをして変なことをしないでくださいね？私の目はごまかせませんよ。", motion: "touch_chest", mood: "Deadpan" },
    { key: "chest_f3", zh: "再点这里的话，今天份的毒舌吐槽可就要翻倍了，你自己掂量着办吧。", ja: "またそこを触るなら、今日分の皮肉を二倍にしてあげますからね。覚悟してください。", motion: "touch_chest", mood: "Annoyed" },
  ],
  trusted: [
    { key: "chest_t1", zh: "呀……！你这家伙，仗着跟我熟了胆子越来越大了是不是？脸都烫起来了啦！", ja: "きゃっ！あなた、私と親しくなったのをいいことに大胆すぎませんか？顔が熱くなってしまったじゃないですか！", motion: "touch_chest", mood: "Embarrassed" },
    { key: "chest_t2", zh: "喂、喂！手拿开啦！……真是的，怎么每次都挑最让人措手不及的地方戳。", ja: "ちょ、ちょっと手を離してください！もう、どうしていつも一番びっくりする場所を狙うんですか。", motion: "touch_chest", mood: "Embarrassed" },
    { key: "chest_t3", zh: "盯——你在期待什么反应？脸红？羞恼？哼，才不会如你所愿呢……大概。", ja: "じーっ、どんな反応を期待しているんですか？照れると思いました？ふふん、そう簡単にはいきませんよ、たぶん。", motion: "touch_chest", mood: "Sulking" },
  ],
  close: [
    { key: "chest_c1", zh: "唔……！笨蛋，就算关系再好，突然碰这里还是会吓一跳的啦……心跳声都被听到了吧。", ja: "ひゃっ！ばか、いくら仲が良くても、いきなりそこは驚きますよ。鼓動まで聞こえてしまいそうです。", motion: "touch_chest", mood: "Embarrassed" },
    { key: "chest_c2", zh: "真是的……你这双不安分的手到底什么时候才肯老实？……算了，别戳太重。", ja: "もう、その落ち着きのない手はいつになったら大人しくなるんですか。はあ、あまり強く突かないでくださいね。", motion: "touch_chest", mood: "Embarrassed" },
    { key: "chest_c3", zh: "喂！再欺负我，我真的要用魔法把你的鼠标冻住哦……嘴上说着，其实有点拿你没办法呢。", ja: "ちょっと！これ以上いじめるなら、本当に魔法でその手を凍らせますからね。まあ、少しだけ困っているんですけど。", motion: "touch_chest", mood: "Teasing" },
  ],
};

const skirtDialogues: Record<FamiliarityBand, Dialogue[]> = {
  boundary: [
    { key: "skirt_b1", zh: "喂！你的手往裙摆哪里伸呢？这位旅人，请自重一点哦。", ja: "ちょっと！スカートのどこに手を伸ばしているんですか？少しは自重してくださいね。", motion: "touch_skirt", mood: "Angry" },
    { key: "skirt_b2", zh: "想掀裙子？下一个敢这么做的笨蛋，现在还在河边当青蛙呢。", ja: "スカートをいたずらするつもりですか？前にそんな無礼をした愚か者は、今ごろカエルになっていますよ。", motion: "touch_skirt", mood: "Deadpan" },
  ],
  familiar: [
    { key: "skirt_f1", zh: "呀！别拉我裙摆啦！万一飞起来走光了怎么办，你赔得起吗？", ja: "きゃっ！スカートを引っ張らないでください！めくれたらどう責任を取るつもりですか？", motion: "touch_skirt", mood: "Embarrassed" },
    { key: "skirt_f2", zh: "盯——你的好奇心是不是用错方向了？再碰裙子，今晚不理你了哦。", ja: "じーっ、その好奇心、向ける方向を間違っていませんか？また触ったら今夜は口を聞きませんよ。", motion: "touch_skirt", mood: "Deadpan" },
    { key: "skirt_f3", zh: "哎呀呀，真是个不老实的家伙。裙摆可是魔女的优雅防线，禁止越界！", ja: "やれやれ、本当に落ち着きのない人ですね。スカートは魔女の優雅な防衛線ですから、立ち入り禁止です！", motion: "touch_skirt", mood: "Annoyed" },
  ],
  trusted: [
    { key: "skirt_t1", zh: "喂、别掀啦！真是的，明知道我会害羞还故意逗我，你性格好恶劣哦！", ja: "ちょ、めくらないでください！もう、私が照れるのを知っててわざとからかうなんて、本当に意地悪ですね！", motion: "touch_skirt", mood: "Embarrassed" },
    { key: "skirt_t2", zh: "唔……裙摆被你扯皱了啦！就算是你，这种恶作剧也太犯规了吧。", ja: "むう、スカートに皺がついてしまいますよ！あなたでも、そういういたずらは反則ですからね。", motion: "touch_skirt", mood: "Sulking" },
  ],
  close: [
    { key: "skirt_c1", zh: "呀……！别老是拉我裙角啦，真像个想引起注意的小坏蛋……我就在这儿，不会跑掉的。", ja: "ひゃっ！そんなにスカートの裾を引かないでください。まるで構ってほしいいたずらっ子みたいですね、どこにも行きませんよ。", motion: "touch_skirt", mood: "Embarrassed" },
    { key: "skirt_c2", zh: "喂，眼神往哪飘呢？再乱动裙摆，我可要罚你请我吃一整周的面包哦。", ja: "ちょっと、どこを見ているんですか？これ以上スカートに悪戯したら、一週間分のパンをおごらせますからね。", motion: "touch_skirt", mood: "Teasing" },
  ],
};

const thighDialogues: Record<FamiliarityBand, Dialogue[]> = {
  boundary: [
    { key: "thigh_b1", zh: "喂！别乱碰我的腿！再往前一步我就直接飞起来了哦。", ja: "ちょっと！脚に勝手に触れないでください！これ以上近づいたら空へ飛びますよ。", motion: "touch_thigh", mood: "Angry" },
    { key: "thigh_b2", zh: "你这家伙，手到底在往哪放啊？礼貌两个字被你忘在旅店了吗？", ja: "あなた、一体どこに触っているんですか？礼儀という言葉を宿に忘れてきましたか？", motion: "touch_thigh", mood: "Deadpan" },
  ],
  familiar: [
    { key: "thigh_f1", zh: "呀！好痒……不对，不是痒不痒的问题！别随便戳这里啦！", ja: "ひゃっ！くすぐったい、じゃなくて！そういう問題じゃありません、変なところを突かないでください！", motion: "touch_thigh", mood: "Embarrassed" },
    { key: "thigh_f2", zh: "唔，你这人怎么老喜欢搞突袭？小心我一脚把你踹出魔法阵哦。", ja: "むう、どうしていつも不意打ちばかりするんですか？魔法陣から蹴り出しますよ。", motion: "touch_thigh", mood: "Annoyed" },
  ],
  trusted: [
    { key: "thigh_t1", zh: "唔哇！别突然碰腿啦，吓得我差点跳起来……你就是想看我慌张的样子对吧？", ja: "ひゃっ！いきなり脚に触れないでください、飛び上がるかと思いました。私が慌てる顔が見たいだけですよね？", motion: "touch_thigh", mood: "Embarrassed" },
    { key: "thigh_t2", zh: "哼，你这家伙胆子真肥……再闹的话，一会儿可不陪你聊天了。", ja: "もう、本当に図々しいですね。これ以上ふざけるなら、しばらくお喋りしてあげませんよ。", motion: "touch_thigh", mood: "Sulking" },
  ],
  close: [
    { key: "thigh_c1", zh: "呀……好痒啦笨蛋！别趁我没防备就戳腿，腿软了你扶我吗？", ja: "ひゃっ、くすぐったいですってば！油断している時に触らないでください、力が抜けたら支えてくれるんですか？", motion: "touch_thigh", mood: "Embarrassed" },
    { key: "thigh_c2", zh: "真是的，整天就知道欺负我……不过看你这么开心，这次就只瞪你一眼好了。", ja: "まったく、毎日私をからかってばかりですね。でも、なんだか楽しそうなので、今回は睨むだけにしておきます。", motion: "touch_thigh", mood: "Teasing" },
  ],
};

const handDialogues: Record<FamiliarityBand, Dialogue[]> = {
  boundary: [
    { key: "hand_b1", zh: "咦，想握手吗？虽然有点突然，不过看在还算礼貌的份上，碰一下指尖好了。", ja: "あれ、握手ですか？少し急ですけど、礼儀正しいようなので指先だけなら構いませんよ。", motion: "touch_hand", mood: "Curious" },
    { key: "hand_b2", zh: "我的手可是用来挥舞魔杖的纤纤玉手哦，可别捏疼了。", ja: "私の手は杖を振るう大切な手なんですから、強く握らないでくださいね。", motion: "touch_hand", mood: "Proud" },
  ],
  familiar: [
    { key: "hand_f1", zh: "嗯？怎么突然拉我的手？是有好东西要塞给我吗——比如刚烤好的面包？", ja: "ん？急に手を引いてどうしたんですか？何かいいもの、たとえば焼きたてのパンでもくれるんですか？", motion: "touch_hand", mood: "Teasing" },
    { key: "hand_f2", zh: "你的手比我想的还要暖一点呢。好啦，牵一下就行啦。", ja: "思ったより温かい手ですね。はい、少しだけならいいですよ。", motion: "touch_hand", mood: "Happy" },
  ],
  trusted: [
    { key: "hand_t1", zh: "嗯，牵着吧。偶尔这样安静地待一会儿，也挺像一起旅行的感觉呢。", ja: "ええ、繋いでいていいですよ。たまにはこうして静かに過ごすのも、一緒に旅をしているみたいですね。", motion: "touch_hand", mood: "Gentle" },
    { key: "hand_t2", zh: "怎么，累了吗？把手借你握一会儿也行，作为报酬，等会儿陪我聊聊天。", ja: "どうしました、疲れましたか？少し手を貸してあげますから、あとでお喋りに付き合ってくださいね。", motion: "touch_hand", mood: "Happy" },
  ],
  close: [
    { key: "hand_c1", zh: "哼哼，干嘛只碰指尖，想牵就大方牵好呀。你的温度让人很安心呢。", ja: "ふふ、指先だけなんて遠慮しなくていいですよ。ちゃんと繋いでください、あなたの温もりは安心しますから。", motion: "touch_hand", mood: "Gentle" },
    { key: "hand_c2", zh: "握紧了哦？既然主动拉住了魔女的手，今天可就不许半路溜走了。", ja: "しっかり握りましたからね？自分から魔女の手を取ったんですから、今日は逃げられませんよ。", motion: "touch_hand", mood: "Happy" },
  ],
};

const footDialogues: Record<FamiliarityBand, Dialogue[]> = {
  boundary: [
    { key: "foot_b1", zh: "呀！干嘛突然碰我的脚边？你想帮本小姐擦旅行靴吗？", ja: "ひゃっ！急に足元に触れてどうしたんですか？旅の靴でも磨いてくれるつもりですか？", motion: "touch_foot", mood: "Surprised" },
    { key: "foot_b2", zh: "喂，别蹲在脚边搞偷袭啊，踩到你我可不负责哦。", ja: "ちょっと、足元で悪戯しないでください。踏んでしまっても責任は取りませんよ。", motion: "touch_foot", mood: "Teasing" },
  ],
  familiar: [
    { key: "foot_f1", zh: "哎呀好痒！鞋子沾了一点路上的灰尘，别乱戳啦。", ja: "わっ、くすぐったいです！靴に旅の埃がついていますから、あまり触らないでください。", motion: "touch_foot", mood: "Embarrassed" },
    { key: "foot_f2", zh: "你是看中我这双靴子的款式了吗？哼哼，品味还不错嘛。", ja: "この靴のデザインが気に入ったんですか？ふふん、なかなか見る目がありますね。", motion: "touch_foot", mood: "Proud" },
  ],
  trusted: [
    { key: "foot_t1", zh: "唔哇，痒死了！别挠脚边啦，等会儿站不稳摔倒了就赖你！", ja: "ひゃっ、くすぐったいですって！足元を突かないでください、転んだらあなたのせいにしますからね！", motion: "touch_foot", mood: "Embarrassed" },
    { key: "foot_t2", zh: "走了一整天路，鞋子确实有点磨脚呢……你要是肯帮我找张软椅子就更好了。", ja: "一日中歩いたので、少し足が疲れているんです。柔らかい椅子でも用意してくれると嬉しいですね。", motion: "touch_foot", mood: "Gentle" },
  ],
  close: [
    { key: "foot_c1", zh: "呀！连脚边都要逗我，你今天精力是不是太旺盛了？快起来，来拉我的手啦。", ja: "きゃっ！足元までからかうなんて、今日は元気すぎませんか？ほら、こっちに来て手を繋いでください。", motion: "touch_foot", mood: "Teasing" },
    { key: "foot_c2", zh: "真是拿你没办法，下次挑新靴子的时候，也听听你的眼光好了。", ja: "本当に仕方のない人ですね。次に新しい靴を選ぶ時は、あなたの意見も聞いてあげますよ。", motion: "touch_foot", mood: "Happy" },
  ],
};

const comboEscalationDialogues: Partial<Record<CompanionTouchZone, Dialogue[]>> = {
  chest: [
    { key: "chest_combo_1", zh: "喂喂喂！都连戳好几下了！你真以为本小姐不会发火吗？！……耳朵都红透了啦笨蛋！", ja: "ちょっとちょっと！もう何回突くんですか！私だって怒りますからね！耳まで真っ赤になってしまったじゃないですか！", motion: "touch_chest", mood: "Embarrassed" },
    { key: "chest_combo_2", zh: "停手啦！再点一下，我就要念咒语把你今天的运气全变成阴天了哦！", ja: "もうやめてください！あと一回触ったら、今日の運勢を全部曇り空にする魔法をかけますからね！", motion: "touch_chest", mood: "Angry" },
  ],
  skirt: [
    { key: "skirt_combo_1", zh: "还在扯裙摆？！好啊，看来不给你一点魔女的教训，你是不会收手了！", ja: "まだスカートを引くんですか！？分かりました、少し魔女のお仕置きが必要なようですね！", motion: "touch_skirt", mood: "Angry" },
    { key: "skirt_combo_2", zh: "盯——连续三次碰裙子。行，我已经把你记进小本本里了，哼！", ja: "じーっ、三回連続でスカートに触りましたね。いいでしょう、しっかり覚えておきますからね、ふん！", motion: "touch_skirt", mood: "Deadpan" },
  ],
  cheek: [
    { key: "cheek_combo_1", zh: "唔唔唔！再戳我的脸真的要被你戳扁了啦！快停手，笨蛋！", ja: "むうう！そんなに連続で突いたら頬が凹んでしまいますよ！もう止めてください！", motion: "touch_cheek", mood: "Sulking" },
  ],
  head: [
    { key: "head_combo_1", zh: "怎么一直在摸头呀……算了，看在你这么喜欢的份上，随便你揉个够吧。", ja: "なんだかずっと撫でてきますね。まあいいです、そこまで気に入ったなら気が済むまでどうぞ。", motion: "touch_head_rub", mood: "Happy" },
  ],
};

const longHoverGreetings: Greeting[] = [
  { zh: "一直盯着我看，是不是终于发现本小姐今天格外迷人了？", ja: "ずっと私を見つめていますね。今日の私がひときわ魅力的だと気づいてしまいましたか？", motion: "action_puff_proud", mood: "Smug" },
  { zh: "鼠标停在这里发呆半天了哦，是想找我聊天，还是在偷懒？", ja: "さっきからずっとそこに止まっていますよ。お喋りしたいんですか、それともサボり中ですか？", motion: "action_head_tilt", mood: "Teasing" },
  { zh: "嗯？我在呢。有什么想说的，直接告诉我就是了。", ja: "ん？ここにいますよ。話したいことがあるなら、遠慮なく言ってくださいね。", motion: "touch_head", mood: "Gentle" },
];

const lastPickedKeyByBucket = new Map<string, string>();

export function parseInteractionPart(rawPartName: string): {
  zone: CompanionTouchZone;
  gesture: CompanionTouchGesture;
} {
  const [partRaw, gestureRaw] = rawPartName.toLowerCase().trim().split(":");
  const gesture: CompanionTouchGesture = gestureRaw === "rub" ? "rub" : "poke";
  const partLower = partRaw ?? "";

  if (["cheek", "face", "mouth", "nose", "脸", "颊", "嘴", "鼻"].some((k) => partLower.includes(k))) {
    return { zone: "cheek", gesture };
  }
  if (["head", "hair", "hat", "eye", "ear", "brow", "头", "发", "帽", "眼", "眉", "耳"].some((k) => partLower.includes(k))) {
    return { zone: "head", gesture };
  }
  if (["chest", "topwear", "neck", "objects", "badge", "body", "胸", "衣", "脖", "颈"].some((k) => partLower.includes(k))) {
    return { zone: "chest", gesture };
  }
  if (["skirt", "bottomwear", "lower", "裙"].some((k) => partLower.includes(k))) {
    return { zone: "skirt", gesture };
  }
  if (["thigh", "legwear", "leg", "腿"].some((k) => partLower.includes(k))) {
    return { zone: "thigh", gesture };
  }
  if (["hand", "arm", "handwear", "手", "臂"].some((k) => partLower.includes(k))) {
    return { zone: "hand", gesture };
  }
  if (["foot", "footwear", "shoe", "脚", "鞋"].some((k) => partLower.includes(k))) {
    return { zone: "foot", gesture };
  }
  return { zone: "head", gesture };
}

function familiarityBandFor(intimacy: number): FamiliarityBand {
  if (intimacy <= 15) return "boundary";
  if (intimacy <= 50) return "familiar";
  if (intimacy <= 85) return "trusted";
  return "close";
}

function pickNonRepeating(bucketId: string, pool: Dialogue[]): Dialogue {
  if (pool.length <= 1) return pool[0] as Dialogue;
  const lastKey = lastPickedKeyByBucket.get(bucketId);
  const candidates = lastKey ? pool.filter((d) => d.key !== lastKey) : pool;
  const list = candidates.length > 0 ? candidates : pool;
  const chosen = list[Math.floor(Math.random() * list.length)] as Dialogue;
  lastPickedKeyByBucket.set(bucketId, chosen.key);
  return chosen;
}

export function getTouchReaction(
  zone: CompanionTouchZone,
  gesture: CompanionTouchGesture,
  intimacy: number,
  combo: number,
): Dialogue {
  const band = familiarityBandFor(intimacy);
  if (combo >= 3) {
    const escalated = comboEscalationDialogues[zone];
    if (escalated && escalated.length > 0) {
      return pickNonRepeating(`${zone}:combo`, escalated);
    }
  }
  if (gesture === "rub" && zone === "head") {
    return pickNonRepeating(`head:rub:${band}`, headRubDialogues[band]);
  }
  const byZone: Record<CompanionTouchZone, Record<FamiliarityBand, Dialogue[]>> = {
    head: headpatDialogues,
    cheek: cheekDialogues,
    chest: chestDialogues,
    skirt: skirtDialogues,
    thigh: thighDialogues,
    hand: handDialogues,
    foot: footDialogues,
  };
  return pickNonRepeating(`${zone}:${band}`, byZone[zone][band]);
}

export function getRandomDialogue(partName: string, intimacy: number, combo = 1): Dialogue {
  const { zone, gesture } = parseInteractionPart(partName);
  return getTouchReaction(zone, gesture, intimacy, combo);
}

export function getRandomLongHoverGreeting(): Greeting {
  return longHoverGreetings[Math.floor(Math.random() * longHoverGreetings.length)] as Greeting;
}
