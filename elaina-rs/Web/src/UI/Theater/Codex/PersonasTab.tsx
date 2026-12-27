import { useEffect, useMemo, useRef, useState } from "react";
import {
  theaterApi,
  type TheaterSession,
  type TheaterUserPersona,
} from "../../../Service/theaterApi";
import { GrimoireButton } from "../../Grimoire/GrimoireControls";
import { confirmTheaterAction } from "../theaterConfirmStore";
import type { CodexSharedTabProps } from "./codexTypes";

export interface PersonasTabProps extends CodexSharedTabProps {
  personas: TheaterUserPersona[];
  defaultPersonaId: string;
  activeSession: TheaterSession | null;
  onSessionUpdated?: (session: TheaterSession) => void;
}

export default function PersonasTab({
  ui,
  isDarkCodex,
  busy,
  setBusy,
  setNotice,
  reloadAll,
  onReportDirty,
  personas,
  defaultPersonaId,
  activeSession,
  onSessionUpdated,
}: PersonasTabProps) {
  const { cardBg, inputCls } = ui;
  const [selectedPersonaId, setSelectedPersonaId] = useState<string>("");
  const [personaDraft, setPersonaDraft] = useState<TheaterUserPersona | null>(null);
  const lastLoadedPersonaRef = useRef<{ id: string; json: string } | null>(null);
  const personaDirtyRef = useRef(false);

  const savedSelectedPersona = useMemo(
    () =>
      selectedPersonaId && selectedPersonaId !== "__new__"
        ? (personas.find((p) => p.id === selectedPersonaId) ?? null)
        : null,
    [personas, selectedPersonaId],
  );

  const personaDirty = useMemo(() => {
    if (!personaDraft) return false;
    if (selectedPersonaId === "__new__") return true;
    if (!savedSelectedPersona) return false;
    return (
      personaDraft.name !== savedSelectedPersona.name ||
      personaDraft.description !== savedSelectedPersona.description ||
      (personaDraft.avatarPath ?? null) !== (savedSelectedPersona.avatarPath ?? null)
    );
  }, [personaDraft, selectedPersonaId, savedSelectedPersona]);
  personaDirtyRef.current = personaDirty;

  useEffect(() => {
    onReportDirty?.({ dirty: personaDirty, label: "玩家人设" });
  }, [personaDirty, onReportDirty]);

  useEffect(() => {
    return () => {
      onReportDirty?.({ dirty: false, label: "玩家人设" });
    };
  }, [onReportDirty]);

  const runWithPersonaDiscardGuard = (actionDesc: string, action: () => void) => {
    if (!personaDirtyRef.current) {
      action();
      return;
    }
    void confirmTheaterAction({
      title: "放弃玩家人设修改？",
      message: `当前玩家人设存在未保存的修改，${actionDesc}将放弃这些修改。确定继续？`,
      confirmLabel: "确定放弃",
      cancelLabel: "继续编辑",
    }).then((ok) => {
      if (ok) action();
    });
  };

  useEffect(() => {
    if (!selectedPersonaId && personas.length > 0) {
      const preferred =
        activeSession?.personaId && personas.some((p) => p.id === activeSession.personaId)
          ? activeSession.personaId
          : defaultPersonaId || personas[0].id;
      setSelectedPersonaId(preferred);
    }
  }, [personas, selectedPersonaId, activeSession?.personaId, defaultPersonaId]);

  useEffect(() => {
    if (selectedPersonaId === "__new__") return;
    if (!selectedPersonaId) {
      lastLoadedPersonaRef.current = null;
      setPersonaDraft(null);
      return;
    }
    const found = personas.find((p) => p.id === selectedPersonaId) ?? null;
    if (!found) {
      lastLoadedPersonaRef.current = null;
      setPersonaDraft(null);
      return;
    }
    const sourceJson = JSON.stringify(found);
    const sameLoaded = lastLoadedPersonaRef.current?.id === found.id;
    if (sameLoaded) {
      if (personaDirtyRef.current) return;
      if (lastLoadedPersonaRef.current?.json === sourceJson) return;
    }
    lastLoadedPersonaRef.current = { id: found.id, json: sourceJson };
    setPersonaDraft({ ...found });
  }, [selectedPersonaId, personas]);

  const handleSelectPersona = (personaId: string) => {
    if (personaId === selectedPersonaId) return;
    runWithPersonaDiscardGuard("切换玩家人设", () => {
      lastLoadedPersonaRef.current = null;
      setSelectedPersonaId(personaId);
    });
  };

  const handleCreatePersona = () => {
    if (selectedPersonaId === "__new__") return;
    runWithPersonaDiscardGuard("新建玩家人设", () => {
      const fresh: TheaterUserPersona = {
        id: "",
        name: "新玩家人设",
        description: "",
        avatarPath: null,
        updatedAt: "",
      };
      lastLoadedPersonaRef.current = null;
      setSelectedPersonaId("__new__");
      setPersonaDraft(fresh);
    });
  };

  const handleSavePersona = async () => {
    if (!personaDraft) return;
    if (!personaDraft.name.trim()) {
      setNotice("玩家人设名称不能为空");
      return;
    }
    setBusy(true);
    try {
      const saved = await theaterApi.savePersona(personaDraft);
      const savedJson = JSON.stringify(saved);
      lastLoadedPersonaRef.current = { id: saved.id, json: savedJson };
      setSelectedPersonaId(saved.id);
      setPersonaDraft({ ...saved });
      await reloadAll();
      setNotice(`已保存玩家人设「${saved.name}」`);
    } catch (err) {
      setNotice(`保存玩家人设失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleDeletePersona = async (personaId: string) => {
    if (!personaId) return;
    setBusy(true);
    try {
      await theaterApi.deletePersona(personaId);
      lastLoadedPersonaRef.current = null;
      setSelectedPersonaId("");
      setPersonaDraft(null);
      await reloadAll();
      setNotice("已删除该玩家人设档案");
    } catch (err) {
      setNotice(`删除失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleSetDefaultPersona = async (personaId: string) => {
    if (!personaId) return;
    setBusy(true);
    try {
      await theaterApi.setDefaultPersona(personaId);
      await reloadAll();
      setNotice("已设为全局默认玩家人设");
    } catch (err) {
      setNotice(`设置默认失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleBindPersonaToSession = async (personaId: string | null) => {
    if (!activeSession) return;
    setBusy(true);
    try {
      const updated = await theaterApi.updateSettings(activeSession.id, { personaId });
      onSessionUpdated?.(updated);
      await reloadAll();
      setNotice(personaId ? "已将此人设绑定至当前篇章" : "当前篇章已恢复跟随默认玩家人设");
    } catch (err) {
      setNotice(`绑定失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 overflow-y-auto p-3.5 md:overflow-hidden md:grid-cols-[268px_minmax(0,1fr)]">
      {/* Left persona list */}
      <div className={`${cardBg} flex min-h-0 flex-col p-2.5`}>
        <GrimoireButton
          variant="seal"
          size="sm"
          onClick={handleCreatePersona}
          disabled={busy}
          className="mb-2.5 w-full"
        >
          + 新建玩家人设
        </GrimoireButton>
        <div className="min-h-0 flex-1 space-y-1.5 overflow-y-auto pr-0.5">
          {personas.map((p) => {
            const selected = p.id === selectedPersonaId;
            const isDefault = p.id === defaultPersonaId;
            const isBound = activeSession?.personaId === p.id;
            return (
              <button
                key={p.id}
                type="button"
                onClick={() => handleSelectPersona(p.id)}
                className={`w-full rounded-[8px] border px-2.5 py-2 text-left transition-colors cursor-pointer ${
                  selected
                    ? "border-[#9C3B3B] bg-[#F4E3D7]/70"
                    : "border-[#E4D6BA] bg-[#FFFDF8] hover:border-[#C5AE86]"
                }`}
              >
                <div className="truncate text-[13px] font-medium text-[#2C2116]">{p.name}</div>
                <div className="mt-0.5 line-clamp-2 text-[12px] text-[#7A674E]">
                  {p.description.trim() || "（尚未填写人设简介）"}
                </div>
                <div className="mt-1.5 flex flex-wrap gap-1 text-[11.5px]">
                  {isDefault && (
                    <span className="rounded bg-[#E5EAF5] px-2 py-0.5 text-[#334A78]">
                      全局默认
                    </span>
                  )}
                  {isBound && (
                    <span className="rounded bg-[#F5E1DC] px-2 py-0.5 text-[#8A3030]">
                      当前篇章
                    </span>
                  )}
                </div>
              </button>
            );
          })}
        </div>
      </div>

      {/* Right persona editor */}
      <div className={`${cardBg} flex min-h-0 flex-col gap-3 overflow-y-auto p-4`}>
        {personaDraft ? (
          <>
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#E5D7BC] pb-2.5">
              <div>
                <div className="text-[14px] font-semibold text-[#2E2318]">
                  {personaDraft.id ? `编辑人设 · ${personaDraft.name}` : "新建玩家人设档案"}
                </div>
                <div className="mt-0.5 text-[12px] text-[#7D6A50]">
                  名称将替换全部开场白与提示词中的 <code className="font-mono">{"{{user}}"}</code>，简介将自动注入酒馆 <code className="font-mono">personaDescription</code> 槽位。
                </div>
              </div>
              <div className="flex flex-wrap items-center gap-2">
                {personaDraft.id && personaDraft.id !== defaultPersonaId && (
                  <GrimoireButton
                    variant="parchment"
                    size="sm"
                    disabled={busy}
                    onClick={() => void handleSetDefaultPersona(personaDraft.id)}
                  >
                    设为全局默认
                  </GrimoireButton>
                )}
                {personaDraft.id && activeSession && (
                  <GrimoireButton
                    variant="parchment"
                    size="sm"
                    disabled={busy}
                    onClick={() =>
                      void handleBindPersonaToSession(
                        activeSession.personaId === personaDraft.id ? null : personaDraft.id,
                      )
                    }
                  >
                    {activeSession.personaId === personaDraft.id ? "取消篇章绑定" : "用于当前篇章"}
                  </GrimoireButton>
                )}
                {personaDraft.id && personas.length > 1 && (
                  <GrimoireButton
                    variant="danger"
                    size="sm"
                    disabled={busy}
                    onClick={() => void handleDeletePersona(personaDraft.id)}
                  >
                    删除
                  </GrimoireButton>
                )}
                {personaDirty && (
                  <span className="rounded-full border border-[#C67B5C]/55 bg-[#FBF0EA] px-2 py-0.5 text-[12px] font-medium text-[#8C3726]">
                    未保存
                  </span>
                )}
                <GrimoireButton
                  variant="seal"
                  size="md"
                  disabled={busy}
                  onClick={() => void handleSavePersona()}
                >
                  {personaDirty ? "保存人设档案 *" : "保存人设档案"}
                </GrimoireButton>
              </div>
            </div>

            <div className="space-y-3">
              <div>
                <label className="mb-1 block text-[12.5px] font-medium text-[#5A4732]">
                  玩家称呼（对应 <code className="font-mono">{"{{user}}"}</code>）
                </label>
                <input
                  type="text"
                  value={personaDraft.name}
                  onChange={(e) => setPersonaDraft({ ...personaDraft, name: e.target.value })}
                  placeholder="例如：旅人 / 林澄 / 见习魔女"
                  className={inputCls}
                />
              </div>

              <div className="flex flex-1 flex-col">
                <label className="mb-1 block text-[12.5px] font-medium text-[#5A4732]">
                  人设背景、外貌、性格与能力描述（支持 {"{{char}}"} / {"{{user}}"} 宏）
                </label>
                <textarea
                  rows={10}
                  value={personaDraft.description}
                  onChange={(e) =>
                    setPersonaDraft({ ...personaDraft, description: e.target.value })
                  }
                  placeholder="例如：{{user}} 是一名二十岁的魔导机械系二年级生，性格克制温和，随身携带一枚旧黄铜怀表……"
                  className={`${inputCls} font-sans !px-3.5 !py-3 !text-[13.5px] !leading-[1.8] tracking-[0.015em] ${
                    isDarkCodex ? "!text-[#D4DAE4]" : ""
                  } min-h-[220px] resize-y`}
                />
              </div>
            </div>
          </>
        ) : (
          <div className="flex flex-1 items-center justify-center text-[13px] text-[#7D6A50]">
            选择左侧玩家人设或点击「+ 新建玩家人设」开始配置。
          </div>
        )}
      </div>
    </div>
  );
}
