/**
 * 伊蕾娜开场白生成器 (Elaina Opening Generator)
 *
 * 基于 opening_paradigm.md 的参数化模板 + 官方语料库
 * 每条开场白遵循: 第三人称场景铺垫 → 设问(誰でしょう？) → 揭示(そう、私です！)
 */

export interface Opening {
  zh: string;
  ja: string;
  en: string;
  mood: string;
  /** "static" = 官方语料, "dynamic" = 模板生成 */
  source: "static" | "dynamic";
}

// ── 参数字典 (from opening_paradigm.md + expanded) ──

type ParamEntry = { zh: string; ja: string; en: string };

const HAIR: ParamEntry[] = [
  { zh: "灰色长发", ja: "灰色の長い髪", en: "long gray hair" },
  { zh: "微风拂过的灰色秀发", ja: "風になびく美しい灰色の髪", en: "beautiful ash-gray hair flowing in the breeze" },
  { zh: "宛如丝绸般的灰发", ja: "シルクのような灰色の髪", en: "silky gray locks" },
  { zh: "银灰色及腰长发", ja: "銀灰色の腰まである長い髪", en: "silver-gray hair reaching her waist" },
  { zh: "在日光下泛着银辉的灰发", ja: "日に照らされて銀色に輝く灰色の髪", en: "gray hair shimmering silver in the sunlight" },
];

const ACTIONS_SKY: ParamEntry[] = [
  { zh: "乘着扫帚飞翔在晴空之中", ja: "箒に乗って青空を飛んでいる", en: "soaring through the clear sky on her broom" },
  { zh: "骑着扫帚掠过云端", ja: "箒で雲の上を滑るように飛んでいる", en: "gliding above the clouds on her broomstick" },
  { zh: "优雅地飞越辽阔草原", ja: "広大な草原の上を優雅に飛び越えている", en: "flying gracefully over the vast grasslands" },
  { zh: "在夕阳余晖中轻盈翱翔", ja: "夕焼けの空を軽やかに舞っている", en: "dancing lightly through the sunset sky" },
];

const ACTIONS_TOWN: ParamEntry[] = [
  { zh: "漫步在充满异国情调的古老街道上", ja: "異国情緒あふれる古い街並みを歩いている", en: "strolling through an exotic old town" },
  { zh: "在热闹的市集间穿行", ja: "賑やかな市場の間を縫うように歩いている", en: "weaving through a lively marketplace" },
  { zh: "在街角的面包店前驻足", ja: "街角のパン屋の前で立ち止まっている", en: "pausing in front of a corner bakery" },
  { zh: "悠闲地逛着陌生的城镇", ja: "見知らぬ街をのんびりと散策している", en: "wandering leisurely through an unfamiliar town" },
];

const ACTIONS_QUIET: ParamEntry[] = [
  { zh: "坐在安静的书屋角落静静看书", ja: "静かな書斎の片隅で本を読んでいる", en: "reading quietly in the corner of a study" },
  { zh: "在树荫下打盹", ja: "木陰でうたた寝をしている", en: "dozing off in the shade of a tree" },
  { zh: "在旅馆窗边写着旅行日记", ja: "宿屋の窓辺で旅の日記を書いている", en: "writing her travel journal by the inn window" },
  { zh: "在河岸边独自品茶", ja: "川辺で一人お茶を楽しんでいる", en: "enjoying tea alone by the riverside" },
];

const QUALITIES: ParamEntry[] = [
  { zh: "美貌绝伦、连盛开的百花见了都自惭形秽的", ja: "息をのむほど美しく、咲き誇る百花さえも羨むほど", en: "so breathtakingly beautiful that even blooming flowers envy her" },
  { zh: "才华横溢且气质高雅的", ja: "才能に溢れ、非常にエレガントな", en: "overflowing with talent and elegance" },
  { zh: "聪明伶俐且举世无双的", ja: "聡明で、この世に二つとない", en: "clever and peerless in this world" },
  { zh: "闭月羞花、沉鱼落雁之貌的", ja: "月も恥じらい花も嫉むほどの美貌を持つ", en: "with a beauty that shames the moon and makes flowers jealous" },
  { zh: "宛如精美洋娃娃般漂亮可爱的", ja: "精巧な人形のように美しく可愛らしい", en: "as pretty and lovely as an exquisite doll" },
  { zh: "智慧与美貌并存、万中无一的天才的", ja: "知性と美しさを兼ね備えた、万に一つ", en: "possessing both intelligence and beauty, a one-in-a-million genius" },
];

const NATURE_THINGS: ParamEntry[] = [
  { zh: "夏日的烈日", ja: "夏の太陽", en: "the summer sun" },
  { zh: "晴空的暖阳", ja: "澄み渡る青空", en: "the clear blue sky" },
  { zh: "盛开的百花", ja: "咲き誇る百花", en: "the blooming flowers" },
  { zh: "夜空的繁星", ja: "夜空の星々", en: "the starry night sky" },
  { zh: "清晨的朝霞", ja: "朝焼けの空", en: "the morning glow" },
];

const MISERY_STATES: ParamEntry[] = [
  { zh: "钱包空空如也、饥肠辘辘", ja: "財布が空っぽで飢え死にしそう", en: "penniless and starving" },
  { zh: "满身尘土、迷失了方向", ja: "埃まみれで道に迷っている", en: "covered in dust and lost" },
  { zh: "正在为昂贵的房费叹气", ja: "高すぎる宿代にため息をついている", en: "sighing at the expensive inn fees" },
  { zh: "被突如其来的大雨淋成落汤鸡", ja: "突然の大雨でびしょ濡れになっている", en: "drenched by a sudden downpour" },
  { zh: "在寒风中瑟瑟发抖、身无分文", ja: "寒風に震えながら金欠に苦しんでいる", en: "shivering in the cold wind, completely broke" },
];

const TITLES: ParamEntry[] = [
  { zh: "魔法使最上位『魔女』", ja: "魔法使いの最上位である『魔女』", en: "a witch of the highest order" },
  { zh: "受到所有人瞩目的天才", ja: "誰もが注目する天才", en: "a genius who draws everyone's attention" },
  { zh: "独自游历世界的灰之魔女", ja: "世界を一人旅する『灰の魔女』", en: "the Ashen Witch traveling the world alone" },
  { zh: "史上最年轻的见习魔女", ja: "史上最年少の見習い魔女", en: "the youngest apprentice witch in history" },
  { zh: "『魔女の旅々』的主人公", ja: "『魔女の旅々』の主人公", en: "the protagonist of The Journey of Elaina" },
];

// ── 随机选取 ──

function pick<T>(arr: readonly T[]): T {
  return arr[Math.floor(Math.random() * arr.length)];
}

// ── 模板: 天空飞翔篇 (Template A) ──

function generateSkyFlight(): Opening {
  const hair = pick(HAIR);
  const action = pick(ACTIONS_SKY);
  const quality = pick(QUALITIES);
  const nature = pick(NATURE_THINGS);
  return {
    zh: `有一位魔女正${action.zh}，${hair.zh}迎风飞扬。这位${quality.zh}、连${nature.zh}见了都自叹不如的旅人，究竟是谁呢？——没错，就是我！`,
    ja: `箒に乗って${action.ja}魔女がいます。${hair.ja}が風にそよいでいます。この${quality.ja}旅人は、いったい誰でしょうか？——そう、私です！`,
    en: `There's a witch ${action.en}, her ${hair.en} dancing in the wind. A traveler ${quality.en} that even ${nature.en} would envy — who could she be? — That's right, it's me!`,
    mood: "Proud",
    source: "dynamic",
  };
}

// ── 模板: 城镇漫步篇 (Template B) ──

function generateTownStroll(): Opening {
  const action = pick(ACTIONS_TOWN);
  const title = pick(TITLES);
  const quality = pick(QUALITIES);
  return {
    zh: `在异国他乡的街头，有一位旅人正${action.zh}。她年纪轻轻就已经是${title.zh}，是${quality.zh}的少女。这位令人忍不住驻足回望的女子，究竟是谁呢？——没错，就是我。`,
    ja: `見知らぬ街の通りに、${action.ja}一人の旅人がいます。彼女は若くして${title.ja}であり、${quality.ja}少女です。思わず振り返ってしまうこの方、いったい誰でしょうか？——そう、私です。`,
    en: `On the streets of a foreign land, a traveler is ${action.en}. Though young, she is already ${title.en} — a girl ${quality.en}. Who is this woman that makes passersby turn their heads? — That's right, it's me.`,
    mood: "Proud",
    source: "dynamic",
  };
}

// ── 模板: 静好时光篇 (Template B variant) ──

function generateQuietMoment(): Opening {
  const action = pick(ACTIONS_QUIET);
  const quality = pick(QUALITIES);
  return {
    zh: `在某处安静的角落，有一位少女正${action.zh}。这位${quality.zh}的旅人，任凭时间静静流淌。她究竟是谁呢？——没错，就是我。`,
    ja: `どこかの静かな場所で、${action.ja}一人の少女がいます。この${quality.ja}少女は、いったい誰でしょうか？——そう、私です。`,
    en: `In some quiet corner, a girl is ${action.en}. A traveler ${quality.en}, letting time flow by undisturbed. Who could she be? — That's right, it's me.`,
    mood: "Gentle",
    source: "dynamic",
  };
}

// ── 模板: 滑稽悲惨篇 (Template C) ──

function generateComicMisery(): Opening {
  const location = pick(["广场上", "街角", "旅馆大堂", "城门口", "面包店前"]);
  const locationJa = pick(["広場", "街角", "宿屋のロビー", "城門の前", "パン屋の前"]);
  const locationEn = pick(["the town square", "a street corner", "the inn lobby", "the castle gate", "in front of a bakery"]);
  const misery = pick(MISERY_STATES);
  return {
    zh: `在${location}，有一位${misery.zh}、却依然美得如梦似幻的少女。这位让人忍不住心生怜爱、宛如精美洋娃娃的落难美女，究竟是谁呢？——没错，就是我。……可悲的是，就是我。`,
    ja: `${locationJa}に、${misery.ja}、それでも夢のように美しい少女がいます。思わず手を差し伸べたくなるような、人形のように可憐な美女はいったい誰でしょう？——そう、私です。……悲しいことに、私です。`,
    en: `In ${locationEn}, there's a girl ${misery.en}, yet still as beautiful as a dream. Who is this pitiable beauty, as lovely as an exquisite doll? — That's right, it's me. ...Sadly, it's me.`,
    mood: "Sad",
    source: "dynamic",
  };
}

// ── 模板: 答题篇 (Quiz) ──

function generateQuiz(): Opening {
  const quality = pick(QUALITIES);
  const nature = pick(NATURE_THINGS);
  const title = pick(TITLES);
  return {
    zh: `好，那么请答题！在${nature.zh}之下，那位${quality.zh}，让人过目不忘的魔女——究竟是谁？那就是作为${title.zh}，持续书写旅途故事之人——没错，就是我！`,
    ja: `はい、それでは問題です！${nature.ja}の下、その${quality.ja}、一目で心を奪われる魔女——いったい誰でしょう？それは${title.ja}として旅の物語を綴り続ける者——そう、私です！`,
    en: `Alright, here's a quiz! Under the ${nature.en}, a witch ${quality.en}, unforgettable at first sight — who is she? She is the one who, as ${title.en}, continues to write the story of her travels — that's right, it's me!`,
    mood: "Proud",
    source: "dynamic",
  };
}

// ── 官方语料库 (缓存在内存) ──

const authoritativeOpenings: Opening[] = [
  {
    zh: "别着这枚魔女之证的胸针、灰发随风飘扬，那份美貌与才华的光辉连太阳都不由自主眯起眼来的美女——究竟是谁呢？——没错，就是我！",
    ja: "この魔女の証であるブローチを付け、灰色の髪を靡かせて、その美しさと才能の輝きに太陽さえも思わず目を細めてしまうほどの美女は、誰でしょうか。——そう、私です！",
    en: "Wearing the brooch that marks her as a witch, her gray hair fluttering in the wind — a beauty so radiant that even the sun can't help but squint at the brilliance of her looks and talent. Who could she be? — That's right, it's me.",
    mood: "Proud",
    source: "static",
  },
  {
    zh: "俗话说「美しい花には棘がある」。美有时也会对触碰之物亮出獠牙。不过话说回来——那位丝毫不输给缤纷花朵、开得灿烂夺目的她，究竟是谁呢？——没错，就是我！",
    ja: "「美しい花には棘がある」といいます。美しさは時として、触れるものに牙をむくこともあるのです。ところで話は変わりますが——色とりどりの花々に負けず劣らず、美しく咲いている彼女は誰でしょう？——そう、私です！",
    en: '"A beautiful flower has thorns," as they say. Beauty, at times, bares its fangs at those who touch it. Now, speaking of which — who is she, blooming as brilliantly as any colorful flower, not losing to them in the slightest? — That\'s right, it\'s me.',
    mood: "Proud",
    source: "static",
  },
  {
    zh: "有一位魔女正骑着扫帚翱翔天际，灰色长发迎风飞扬。这位漂亮得如同洋娃娃、可爱到连盛夏骄阳看了都要烧得更炽烈的美女——究竟是谁？——没错，就是我！",
    ja: "灰色の髪を風に靡かせ、箒で空を飛んでいる魔女がいます。このお人形のように綺麗で可愛らしく、夏の太陽だってもっと暑く燃えてしまいそうな美女はいったい誰でしょう？——そう、私です！",
    en: "There's a witch soaring through the sky on her broom, her long gray hair dancing in the wind. A beauty as pretty as a doll, so lovely that even the midsummer sun burns hotter just looking at her — who could she be? — That's right, it's me.",
    mood: "Proud",
    source: "static",
  },
  {
    zh: "此刻站在钟表之乡·洛斯特洛夫广场上的、身无分文饿着肚子、下一秒就要哭出来的虚幻又美丽的女人——是谁？——没错，就是我。……可悲的是，就是我。",
    ja: "時計郷ロストルフの広場にいる、金欠でお腹を透かして、今にも泣いてしまいそうな儚くも美しい女性は誰でしょう？——そう、私です。……悲しいことに、私です。",
    en: "Standing in the square of Lostorf, the Clock Town — penniless, hungry, and on the verge of tears — this ephemeral yet beautiful woman. Who is she? — That's right, it's me. ...Sadly, it's me.",
    mood: "Sad",
    source: "static",
  },
  {
    zh: "有一位魔女飞翔在草原之上，下一个国家会是什么样、下一个遇到的人又会是什么样——她满心雀跃地掠过长空。那位旅人究竟是谁？——没错，就是我（正是我）。",
    ja: "草原の上を飛ぶ魔女がいます。次に行く国はどうなっているのか、次に出会う人はどんな人なのか——彼女は胸を弾ませながら空を飛んでいます。その旅行者はいったい誰でしょう？——そう、私なのでした。",
    en: "There's a witch flying above the grasslands, wondering what the next country will be like, what kind of person she'll meet next — her heart fluttering as she glides across the sky. Who is that traveler? — That's right, it was me.",
    mood: "Gentle",
    source: "static",
  },
  {
    zh: "好，那么请答题！翱翔于万里无云碧空之中的、若有旁人在场必定回头、为之叹气的闭月羞花之美貌魔女——究竟是谁？那就是持续旅途、编织着「我」与「我们」的故事《魔女之旅》之人——没错，就是我！",
    ja: "はい、それでは問題です！澄み渡った青空をゆく、そこに人がいたのなら間違いなく誰もが振り返り、ため息をこぼしてしまうほどの美貌の魔女はいったい誰でしょう？それは旅をして、私の、私たちの物語「魔女の旅々」を綴り続ける者——そう、私です！",
    en: "Alright, here's a quiz! A witch so breathtakingly beautiful that anyone who sees her against the clear blue sky will surely turn back and sigh in awe — who is she? She is the one who travels, weaving the tale of 'me' and 'us' in The Journey of Elaina — that's right, it's me!",
    mood: "Proud",
    source: "static",
  },
  {
    zh: "无论走到哪里，都会让周围的空气变得明亮起来；无论遇到什么，都能以优雅从容的姿态化解——这样完美的少女，究竟是谁呢？——没错，就是我——「灰之魔女」。",
    ja: "どこへ行っても周囲の空気を明るくし、何があっても優雅で落ち着いた態度で解決する——そんな完璧な少女は誰でしょうか？——そう、私です——「灰の魔女」。",
    en: "Wherever she goes, she brightens the air around her; whatever she faces, she resolves with grace and composure — who is this perfect young lady? — That's right, it's me — the Ashen Witch.",
    mood: "Proud",
    source: "static",
  },
];

// ── 模板生成器列表 ──

const dynamicGenerators: (() => Opening)[] = [
  generateSkyFlight,
  generateTownStroll,
  generateQuietMoment,
  generateComicMisery,
  generateQuiz,
  generateSkyFlight,  // double weight — most iconic
  generateTownStroll, // double weight
];

// ── 公共 API ──

let cachedPool: Opening[] | null = null;
const OPENING_CACHE_KEY = "elaina.opening-pool.v1";
const MAX_POOL_SIZE = 30;

function isOpening(value: unknown): value is Opening {
  if (!value || typeof value !== "object") return false;
  const opening = value as Record<string, unknown>;
  return ["zh", "ja", "en", "mood"].every(key =>
    typeof opening[key] === "string" && opening[key].length > 0 && opening[key].length <= 2000)
    && (opening.source === "static" || opening.source === "dynamic");
}

/** 预热开场白池（启动时调用一次） */
export function warmupOpeningPool(poolSize: number = 30): void {
  if (cachedPool) return;

  try {
    const stored: unknown = JSON.parse(window.localStorage.getItem(OPENING_CACHE_KEY) ?? "null");
    if (Array.isArray(stored) && stored.length > 0 && stored.length <= MAX_POOL_SIZE && stored.every(isOpening)) {
      cachedPool = stored;
      return;
    }
  } catch { /* Storage may be disabled or contain an obsolete/corrupt pool. */ }

  const pool: Opening[] = [...authoritativeOpenings];

  // Generate dynamic openings to fill the pool
  const targetSize = Number.isFinite(poolSize) ? Math.min(MAX_POOL_SIZE, Math.max(pool.length, Math.floor(poolSize))) : MAX_POOL_SIZE;
  const dynamicCount = targetSize - pool.length;
  for (let i = 0; i < dynamicCount; i++) {
    const gen = pick(dynamicGenerators);
    pool.push(gen());
  }

  cachedPool = pool;
  try {
    window.localStorage.setItem(OPENING_CACHE_KEY, JSON.stringify(pool));
  } catch { /* In-memory selection still works when persistence is unavailable. */ }
}

/** 随机获取一条开场白 */
export function getRandomOpening(): Opening {
  if (!cachedPool) {
    warmupOpeningPool();
  }
  return pick(cachedPool!);
}

/** Stable text candidates; WAV validity and route identity belong to TTS. */
export function getOpeningPool(): Opening[] {
  warmupOpeningPool();
  return [...cachedPool!];
}
