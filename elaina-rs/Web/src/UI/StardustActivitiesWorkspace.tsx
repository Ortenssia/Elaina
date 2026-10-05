import { useState } from "react";
import activityProtocol from "../Service/activityProtocol";
import StardustActivityPanel from "./StardustActivityPanel";
import ThornRuinsActivityRenderer from "./ThornRuinsActivityRenderer";
import WerewolfActivityRenderer from "./WerewolfActivityRenderer";

const WEREWOLF_ROLES = [["random", "随机分配 🎲"], ["seer", "预言家 🔮"], ["wolf", "狼人 🐺"], ["witch", "女巫 🧪"], ["hunter", "猎人 🎯"], ["guard", "守卫 🛡️"], ["villager", "村民 🧑‍🌾"]] as const;

interface RunningActivity {
  instanceId: string;
  cartridgeId: string;
}

const rendererFor = (cartridgeId: string) => cartridgeId.startsWith("stardust.werewolf")
  ? WerewolfActivityRenderer
  : cartridgeId === "stardust.trpg.thorn_ruins" ? ThornRuinsActivityRenderer : undefined;

/** The game picker and the running game; leaving the module ends the view. */
export default function StardustActivitiesWorkspace() {
  const [selectedRole, setSelectedRole] = useState("random");
  const [running, setRunning] = useState<RunningActivity | null>(null);
  const [launchError, setLaunchError] = useState<string | null>(null);
  const startActivity = async (cartridgeId: string) => {
    setLaunchError(null);
    try {
      const created = await activityProtocol.createActivity(`stardust_${Date.now()}`, cartridgeId);
      setRunning({ instanceId: created.id, cartridgeId: created.cartridge_id });
    } catch (error) {
      setLaunchError(String(error));
    }
  };

  if (running) {
    return (
      <div data-stardust-running-activity className="flex h-full min-h-0 flex-col p-4">
        <div className="mb-3 flex shrink-0">
          <button type="button" onClick={() => setRunning(null)} className="rounded-xl border border-violet-300/20 bg-violet-950/40 px-3 py-1.5 text-xs text-violet-200 transition-all hover:bg-violet-800/30 hover:border-violet-300/40">
            ↩ 返回游戏列表
          </button>
        </div>
        <div className="min-h-0 flex-1 overflow-hidden">
          <StardustActivityPanel instanceId={running.instanceId} participantId="user" renderer={rendererFor(running.cartridgeId)} />
        </div>
      </div>
    );
  }

  return (
    <div className="h-full overflow-y-auto p-8">
      {launchError && (
        <div className="mb-5 rounded-xl border border-rose-400/30 bg-rose-950/30 px-4 py-3 text-xs text-rose-200">
          活动创建失败：{launchError}
        </div>
      )}
      <div className="grid gap-6 lg:grid-cols-2">
        <section className="rounded-3xl border border-amber-300/20 bg-gradient-to-br from-amber-950/50 to-black/30 p-6">
          <div className="text-4xl">🐉</div>
          <h4 className="mt-4 text-xl font-bold text-amber-100">荆棘遗迹 TRPG</h4>
          <p className="mt-3 text-sm leading-7 text-zinc-400">调查遗迹、收集物品，作出决定并迎接你的结局。</p>
          <button type="button" onClick={() => void startActivity("stardust.trpg.thorn_ruins")} className="mt-6 rounded-xl bg-amber-600 px-5 py-2.5 text-sm font-bold text-white hover:bg-amber-500">
            创建远征
          </button>
        </section>

        <section className="rounded-3xl border border-rose-300/20 bg-gradient-to-br from-rose-950/50 to-black/30 p-6">
          <div className="text-4xl">🐺</div>
          <h4 className="mt-4 text-xl font-bold text-rose-100">标准 7 人狼人杀</h4>
          <p className="mt-3 text-sm leading-7 text-zinc-400">选择身份，参与夜间行动与白天投票，找到隐藏在人群中的狼人。</p>
          <div className="mt-4 flex flex-wrap gap-2">
            {WEREWOLF_ROLES.map(([role, label]) => (
              <button
                key={role}
                type="button"
                onClick={() => setSelectedRole(role)}
                className={`rounded-lg border px-3 py-1.5 text-xs ${selectedRole === role ? "border-rose-400 bg-rose-500/20 text-rose-100" : "border-white/10 text-zinc-400 hover:bg-white/5"}`}
              >
                {label}
              </button>
            ))}
          </div>
          <button type="button" onClick={() => void startActivity(`stardust.werewolf.standard7.${selectedRole}`)} className="mt-6 rounded-xl bg-rose-600 px-5 py-2.5 text-sm font-bold text-white hover:bg-rose-500">
            创建对局
          </button>
        </section>
      </div>
    </div>
  );
}
