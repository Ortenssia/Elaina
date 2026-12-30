import { isDismissKey } from "../../Service/companionKeys";
import { Select } from "../ui/select";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { ProviderApiField } from "./ProviderApiField";
import { ProviderKeyPoolEditor } from "./ProviderKeyPoolEditor";
import { changeProviderApi, PROVIDER_PRESETS, providerApiInfo } from "../../Service/settings/providerApiTypes";
import { settingsInput } from "./SettingsComponents";
import { listenProviderSetup, sendProviderSetup, providerDraftError, newProviderConfig,
  providerSetupEvents as events, type ProviderSetupContext, type ProviderSetupResult,
  type ProviderSubmission } from "../../Service/settings/providerSetupProtocol";

export default function ProviderSetupWindow() {
  const [session] = useState(() => crypto.randomUUID());
  const [context, setContext] = useState<ProviderSetupContext | null>(null);
  const [name, setName] = useState("");
  const [presetName, setPresetName] = useState("");
  const [config, setConfig] = useState(newProviderConfig);
  const [showKey, setShowKey] = useState(false);
  const [busy, setBusy] = useState(false);
  const [added, setAdded] = useState(false);
  const [error, setError] = useState("");
  const pending = useRef<ProviderSubmission | null>(null);
  const timer = useRef<number | undefined>(undefined);

  const close = async () => {
    try { await getCurrentWebviewWindow().destroy(); }
    catch { setError("无法关闭窗口，请重试返回。"); }
  };
  const connect = async () => {
    setError("");
    try { await sendProviderSetup("settings", events.ready, { session }); }
    catch { setError("无法连接设定书，请确认设定书仍然打开。"); }
  };

  useEffect(() => {
    let disposed = false;
    const cleanups: (() => void)[] = [];
    const readyTimer = window.setTimeout(() => {
      if (!disposed) setError("尚未连接到设定书，请重试连接。");
    }, 8000);
    void (async () => {
      const onContext = await listenProviderSetup<ProviderSetupContext>("provider_setup", events.context, (value) => {
        if (disposed || value.session !== session) return;
        window.clearTimeout(readyTimer);
        setContext(value); setError("");
      });
      if (disposed) { onContext(); return; }
      cleanups.push(onContext);
      const onResult = await listenProviderSetup<ProviderSetupResult>("provider_setup", events.result, (value) => {
        if (disposed || value.request !== pending.current?.request) return;
        window.clearTimeout(timer.current);
        setBusy(false);
        if (!value.retryable) pending.current = null;
        if (value.error) { setError(value.error); return; }
        setAdded(true);
        void close();
      });
      if (disposed) { onResult(); return; }
      cleanups.push(onResult);
      await connect();
    })().catch(() => { if (!disposed) setError("无法建立窗口连接，请关闭后重新打开。"); });
    return () => {
      disposed = true;
      window.clearTimeout(readyTimer); window.clearTimeout(timer.current);
      cleanups.forEach((stop) => stop());
    };
  }, [session]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => { if (isDismissKey(event)) { event.preventDefault(); void close(); } };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (added) { await close(); return; }
    if (!context || busy) return;
    if (!pending.current) {
      const issue = providerDraftError(name, config, context);
      if (issue) { setError(issue); return; }
      pending.current = { session, request: crypto.randomUUID(), name: name.trim(), config };
    }
    setError(""); setBusy(true);
    // A timed-out acknowledgement retries the same ID; it never adds twice.
    timer.current = window.setTimeout(() => {
      setBusy(false); setError("设定书尚未确认，可点击重试确认；已填写的配置会保留。");
    }, 8000);
    try { await sendProviderSetup("settings", events.submit, pending.current); }
    catch { window.clearTimeout(timer.current); setBusy(false); setError("发送失败，请重试确认。"); }
  };

  return (
    <main className="elaina-settings flex h-screen flex-col overflow-hidden rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)] text-[var(--elaina-text-main)] shadow-2xl">
      <header className="flex shrink-0 items-center justify-between border-b border-[var(--elaina-border-glass)] bg-gradient-to-r from-purple-400/10 to-amber-200/5 px-6 py-4"
        onMouseDown={(event) => {
          if (event.button === 0 && !(event.target as HTMLElement).closest("button")) void getCurrentWebviewWindow().startDragging().catch(() => {});
        }}>
        <div><div className="text-[10px] tracking-[0.2em] text-[var(--elaina-gold)]">ELAINA · 设定书</div>
          <h1 className="mt-1 text-lg font-semibold">新增供应商</h1></div>
        <button type="button" aria-label="关闭供应商配置" onClick={() => void close()} className="rounded-lg px-3 py-2 text-xl text-[var(--elaina-text-muted)] hover:bg-white/10">×</button>
      </header>
      <form onSubmit={submit} noValidate className="flex min-h-0 flex-1 flex-col">
        <div className="min-h-0 flex-1 space-y-5 overflow-y-auto p-6">
          <p className="text-xs leading-relaxed text-[var(--elaina-text-muted)]">选择服务预设或接口类型，填写连接信息。添加后即可选择该供应商的模型。</p>
          <fieldset disabled={busy || !!pending.current || added} className="space-y-4 disabled:opacity-70">
            <label className="block"><span className="mb-2 block text-xs font-semibold">快速填写</span>
              <Select id="provider-preset" aria-label="服务预设" className={settingsInput} value={presetName} placeholder="选择常用服务（可选）"
                options={PROVIDER_PRESETS.map((preset) => ({ value: preset.name, label: preset.name }))}
                onChange={(name) => {
                  const preset = PROVIDER_PRESETS.find((entry) => entry.name === name);
                  if (!preset) return;
                  setPresetName(preset.name);
                  setName(preset.name);
                  setConfig({ ...config, api_type: preset.apiType, base_url: preset.baseUrl, api_key: "" });
                }} />
              <span className="mt-1.5 block text-[10px] text-[var(--elaina-text-muted)]">预设填写名称、接口类型和地址，切换服务会清空已填密钥。</span>
            </label>
            <ProviderApiField id="provider-api-type" value={config.api_type} onChange={(value) => { setPresetName(""); setConfig(changeProviderApi(config, value)); }} />
            <div><label htmlFor="provider-name" className="mb-2 block text-xs font-semibold">供应商名称</label>
              <input id="provider-name" className={settingsInput} value={name} onChange={(e) => setName(e.target.value)} placeholder="例如：我的模型服务" autoFocus autoComplete="off" /></div>
            <div><label htmlFor="provider-url" className="mb-2 block text-xs font-semibold">接口地址</label>
              <input id="provider-url" className={settingsInput} type="url" value={config.base_url} onChange={(e) => { setPresetName(""); setConfig({ ...config, base_url: e.target.value }); }} placeholder={providerApiInfo(config.api_type).baseUrl || "https://你的资源名.openai.azure.com/openai/v1"} spellCheck={false} autoComplete="off" />
              <p className="mt-1.5 text-[10px] text-[var(--elaina-text-muted)]">填写服务商提供的 Base URL，本地服务也可使用 HTTP 地址。</p></div>
            <div><label htmlFor="provider-key" className="mb-2 block text-xs font-semibold">{config.api_type === "vertex_ai" ? "密钥 / 凭证" : "API 密钥"} <span className="font-normal text-[var(--elaina-text-muted)]">· 可选</span></label>
              <div className="flex gap-2"><input id="provider-key" className={settingsInput} type={showKey ? "text" : "password"} value={config.api_key} onChange={(e) => setConfig({ ...config, api_key: e.target.value })} placeholder={config.api_type === "vertex_ai" ? "AQ.…（Express）/ ya29.… / Service Account JSON 或 .json 路径" : "无需认证的本地服务可留空"} autoComplete="new-password" spellCheck={false} />
                <button type="button" aria-label={showKey ? "隐藏密钥" : "显示密钥"} onClick={() => setShowKey(!showKey)} className="shrink-0 rounded-lg border border-[var(--elaina-border-glass)] px-3 text-xs text-[var(--elaina-gold)] hover:bg-white/5">{showKey ? "隐藏" : "显示"}</button></div>
              <ProviderKeyPoolEditor
                apiType={config.api_type}
                primaryKey={config.api_key}
                extraKeys={config.api_keys}
                strategy={config.api_key_strategy}
                autoPruneExhausted={Boolean(config.auto_prune_exhausted_keys)}
                inputClassName={settingsInput}
                variant="dark"
                onChangePrimaryKey={(api_key) => setConfig({ ...config, api_key })}
                onChangeExtraKeys={(api_keys) => setConfig({ ...config, api_keys })}
                onChangeStrategy={(api_key_strategy) => setConfig({ ...config, api_key_strategy })}
                onChangeAutoPruneExhausted={(auto_prune_exhausted_keys) =>
                  setConfig({ ...config, auto_prune_exhausted_keys })
                }
              />
            </div>
            <p className="text-[10px] text-[var(--elaina-text-muted)]">启用模型后，可在「星仪调律 → 对话预算」分别调整每个模型的请求参数。</p>
          </fieldset>
          {error && <p role="alert" className="rounded-lg border border-rose-300/20 bg-rose-500/10 px-3 py-2 text-xs leading-relaxed text-rose-200">{error}</p>}
          {!context && <button type="button" onClick={() => void connect()} className="text-xs text-[var(--elaina-gold)] underline">重试连接设定书</button>}
        </div>
        <footer className="shrink-0 border-t border-[var(--elaina-border-glass)] bg-white/[0.025] px-6 py-4">
          <p className="mb-3 text-[10px] text-[var(--elaina-text-muted)]">确认添加后自动保存；后续修改也会自动保存。</p>
          <div className="flex justify-end gap-3">
            <button type="button" onClick={() => void close()} className="rounded-lg border border-[var(--elaina-border-glass)] px-4 py-2 text-xs hover:bg-white/5">{pending.current || added ? "返回设定书" : "取消"}</button>
            <button type="submit" disabled={!context || busy} className="rounded-lg bg-[var(--elaina-primary)] px-4 py-2 text-xs font-semibold text-white hover:brightness-110 disabled:opacity-40">{added ? "返回设定书" : busy ? "正在添加…" : pending.current ? "重试确认" : "添加并保存"}</button>
          </div>
        </footer>
      </form>
    </main>
  );
}
