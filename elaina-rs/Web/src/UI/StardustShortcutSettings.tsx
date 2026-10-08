import { useGlobalShortcuts } from "../Service/useGlobalShortcuts";
import type { GlobalShortcutRegistration, GlobalShortcutState } from "../Service/globalShortcutTypes";
import { Button } from "./ui/button";

const registrationLabels: Record<GlobalShortcutRegistration, string> = {
  registered: "已注册", conflict: "组合键冲突", invalid: "组合键无效", failed: "注册失败", unsupported: "平台不支持",
};
const stateLabels: Record<GlobalShortcutState, string> = {
  supported: "可用", degraded: "功能受限", unsupported: "不支持", unknown: "状态未知",
};

export default function StardustShortcutSettings() {
  const shortcuts = useGlobalShortcuts();
  return <section data-stardust-shortcut-settings className="rounded-3xl border border-violet-300/15 bg-gradient-to-br from-violet-950/25 via-[#160c2b]/50 to-[#0e071c]/80 p-6 shadow-sm">
    <div className="flex flex-wrap items-center justify-between gap-3">
      <h3 className="font-serif text-base font-semibold text-zinc-100">全局快捷键</h3>
      <Button size="sm" disabled={shortcuts.reading} onClick={shortcuts.refresh}>刷新快捷键状态</Button>
    </div>
    <p className="mt-1.5 text-xs leading-6 text-zinc-400">查看组合键是否已在系统中生效。请求失败时，原来已注册的组合键可能仍然可用，以「当前生效」为准。</p>
    <div role="status" aria-live="polite" className="mt-4 space-y-3 text-xs leading-6">
      {shortcuts.reading && <p className="text-violet-200">正在读取快捷键状态…</p>}
      {shortcuts.snapshot?.shortcuts.map((shortcut) => <div key={shortcut.id} data-global-shortcut={shortcut.id} className="space-y-2 rounded-2xl border border-violet-300/10 bg-black/20 p-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h4 className="font-semibold text-zinc-100">{shortcut.id === "companion" ? "Companion 陪伴窗口" : shortcut.id === "quick_ask" ? "Quick Ask 快速提问" : shortcut.id}</h4>
          <span className={shortcut.registration === "registered" ? "text-emerald-300" : "text-amber-200"}>{registrationLabels[shortcut.registration]} · {stateLabels[shortcut.state]}</span>
        </div>
        <dl className="grid gap-x-4 gap-y-1 sm:grid-cols-[auto_1fr]">
          <dt className="text-zinc-500">请求的组合键</dt><dd className="break-all font-mono text-zinc-300">{shortcut.requested || "未填写"}</dd>
          <dt className="text-zinc-500">当前生效</dt><dd className={`break-all font-mono ${shortcut.active && shortcut.active !== shortcut.requested ? "text-amber-200" : "text-zinc-300"}`}>{shortcut.active || "未注册"}</dd>
        </dl>
        {shortcut.active && shortcut.active !== shortcut.requested && <p className="text-amber-200">{shortcut.registration === "registered" ? "系统报告的组合键写法不同，请以当前生效为准。" : "新请求未生效，仍可使用当前已注册的组合键。"}</p>}
        {shortcut.message && <p className="whitespace-pre-wrap break-words text-zinc-400">{shortcut.message}</p>}
      </div>)}
      {shortcuts.snapshot?.shortcuts.length === 0 && <p className="text-zinc-400">暂时没有已报告的快捷键状态。</p>}
      {!shortcuts.snapshot && !shortcuts.reading && <p className="text-zinc-400">尚未读取到快捷键状态。</p>}
    </div>
    {(shortcuts.readError || shortcuts.listenError) && <div role="alert" className="mt-3 space-y-1 text-xs leading-6 text-rose-300">
      {shortcuts.readError && <p>{shortcuts.readError}{shortcuts.snapshot ? " 当前显示上次读取的结果。" : ""}</p>}
      {shortcuts.listenError && <p>{shortcuts.listenError}</p>}
    </div>}
    <p className="mt-3 text-xs leading-6 text-zinc-500">全局快捷键不可用时，可回到陪伴窗口按 Ctrl+Space，或从系统托盘唤起陪伴窗口。</p>
  </section>;
}
