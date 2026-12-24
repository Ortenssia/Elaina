import React from "react";
import MascotCanvas from "../../components/MascotCanvas";
import { elainaLineartFace } from "../../assets/grimoireAssets";
import type { MouthSignal } from "../../Service/mouthSignal";
import {
  mapTheaterCameraToStageCue,
  mapTheaterEmotionToMascotMood,
  type TheaterCharacterCard,
  type TheaterSession,
  type TheaterStageBeat,
  type TheaterStateSnapshot,
  type TheaterWeatherKind,
} from "../../Service/theaterApi";
import BackdropStage from "./BackdropStage";
import { theaterFoley } from "./theaterFoley";
import { cameraTransformClass, formatSceneLabel } from "./theaterReadingHelpers";

export interface TheaterLeftFolioProps {
  activeCard: TheaterCharacterCard | null;
  activeSession: TheaterSession | null;
  theaterSnapshot: TheaterStateSnapshot | null;
  currentBeat: TheaterStageBeat | null;
  backgroundSrc: string | null;
  washGradient: string;
  effectiveWeather: TheaterWeatherKind;
  spriteSrc: string | null;
  avatarSrc: string | null;
  isNarrator: boolean;
  audioPlaying: boolean;
  mouthSignal: MouthSignal;
  onCardContextMenu: (e: React.MouseEvent<HTMLElement>) => void;
  onOpenWorldbookInspector: () => void;
}

/**
 * Left folio illustration & live mascot frontispiece page (shown in Grimoire mode
 * and optionally toggled in Tavern Compat via the View popover).
 */
export const TheaterLeftFolio = React.memo(function TheaterLeftFolio({
  activeCard,
  activeSession,
  theaterSnapshot,
  currentBeat,
  backgroundSrc,
  washGradient,
  effectiveWeather,
  spriteSrc,
  avatarSrc,
  isNarrator,
  audioPlaying,
  mouthSignal,
  onCardContextMenu,
  onOpenWorldbookInspector,
}: TheaterLeftFolioProps) {
  return (
    <section
      onContextMenu={onCardContextMenu}
      className="theater-folio-left relative flex flex-col min-h-0 p-2.5"
    >
      <div className="relative flex-1 min-h-0 flex flex-col rounded-t-[108px] rounded-b-[10px] border border-[#C5A265]/52 bg-[#F7F1E5] shadow-[inset_0_0_0_1px_rgba(255,253,246,0.72),0_4px_14px_rgba(72,54,34,0.06)] overflow-hidden">
        <div
          aria-hidden="true"
          className="pointer-events-none absolute inset-[5px] z-20 rounded-t-[102px] rounded-b-[7px] border border-[#C5A265]/34"
        />

        {/* Only animate weather canvas when scene actually specifies weather (zero idle canvas burn) */}
        <BackdropStage
          src={backgroundSrc}
          washGradient={washGradient}
          camera={currentBeat?.camera}
          weather={effectiveWeather}
          theme="parchment"
        />

        {/* Upper Arch Engraved Title Plate */}
        <div className="relative z-20 flex shrink-0 flex-col items-center px-4 pt-3.5 pb-0.5 text-center">
          <div className="flex items-center gap-1 text-[9.5px] tracking-[0.16em] text-[#8E6F42]">
            <span aria-hidden="true">✦</span>
            <span className="truncate max-w-[155px]">
              {formatSceneLabel(activeSession?.currentSceneTag, activeCard?.name)}
            </span>
            <span aria-hidden="true">✦</span>
          </div>
          <div className="mt-0.5 flex max-w-full items-center justify-center">
            <span
              style={{ fontFamily: "var(--font-display)" }}
              title={currentBeat?.speakerId ?? activeCard?.name ?? "伊蕾娜"}
              className="truncate max-w-[196px] text-[13.5px] font-semibold tracking-[0.05em] text-[#2B231E]"
            >
              {currentBeat?.speakerId ?? activeCard?.name ?? "伊蕾娜"}
            </span>
          </div>
          <div
            aria-hidden="true"
            className="mt-1 h-px w-20 bg-gradient-to-r from-transparent via-[#C5A265]/55 to-transparent"
          />
        </div>

        <div className="relative z-10 flex-1 min-h-0 w-full flex items-center justify-center overflow-hidden px-1.5 py-1.5">
          <div
            aria-hidden="true"
            className="pointer-events-none absolute left-1/2 top-[45%] -translate-x-1/2 -translate-y-1/2 w-[220px] h-[220px] rounded-full"
            style={{
              background:
                "radial-gradient(circle, rgba(255,252,244,0.75) 0%, rgba(226,204,162,0.22) 52%, transparent 74%)",
            }}
          />
          <div
            className={`relative flex h-full w-full flex-col items-center justify-center transition-all duration-500 ease-out ${cameraTransformClass(
              currentBeat?.camera,
            )} ${isNarrator ? "opacity-85" : "opacity-100"}`}
          >
            {activeCard?.visualKind === "layered_rig" ? (
              <div className="w-full h-full flex items-center justify-center pointer-events-none">
                <MascotCanvas
                  mood={mapTheaterEmotionToMascotMood(currentBeat?.emotion)}
                  motionGroup={
                    currentBeat?.motion && currentBeat.motion !== "none"
                      ? currentBeat.motion
                      : "Idle"
                  }
                  cameraCue={mapTheaterCameraToStageCue(currentBeat?.camera)}
                  speechText={currentBeat?.speechText ?? ""}
                  mouthSignal={mouthSignal}
                  renderScale={1.5}
                  interactionEnabled={false}
                  syncRender={false}
                />
              </div>
            ) : activeCard?.visualKind === "portrait_sprites" && spriteSrc ? (
              <img
                src={spriteSrc}
                alt={activeCard.name}
                className={`max-h-full max-w-full object-contain transition-transform duration-500 ${
                  audioPlaying ? "scale-[1.015]" : "scale-100"
                }`}
              />
            ) : avatarSrc ? (
              <div className="relative max-h-full max-w-full p-1 rounded-xl bg-[#FBF7EE] border border-[#C5A265]/65 shadow-[0_6px_18px_rgba(72,54,34,0.12)]">
                <img
                  src={avatarSrc}
                  alt={activeCard?.name ?? "Character"}
                  className={`max-h-[42vh] max-w-full object-contain rounded-lg transition-transform duration-500 ${
                    audioPlaying ? "scale-[1.012]" : "scale-100"
                  }`}
                />
              </div>
            ) : (
              <div className="w-full max-w-[200px] rounded-t-full rounded-b-xl bg-[#FBF7EE]/94 border border-[#C5A265]/60 shadow-[0_8px_20px_rgba(72,54,34,0.12)] flex flex-col items-center justify-center gap-1.5 p-4 text-center">
                <div className="w-12 h-12 rounded-full bg-[#FBF7EE] border border-[#C5A265]/70 overflow-hidden flex items-center justify-center">
                  <img
                    src={elainaLineartFace}
                    alt=""
                    className="w-full h-full object-cover"
                    style={{ mixBlendMode: "multiply" }}
                  />
                </div>
                <div
                  style={{ fontFamily: "var(--font-display)" }}
                  className="text-sm font-semibold text-[#2F231D]"
                >
                  {activeCard?.name ?? "伊蕾娜"}
                </div>
                <div className="font-serif text-[11px] text-[#6F6256] leading-relaxed line-clamp-3">
                  {activeCard?.description}
                </div>
              </div>
            )}
          </div>
        </div>

        {/* Lower Frontispiece Preset & Worldbook Plate (status dossier relocated to wide footer/modal) */}
        <div className="relative z-20 shrink-0 mx-2 mb-2 rounded-[9px] border border-[#C5A265]/42 bg-[#FBF6EB]/92 px-2.5 py-1.5 shadow-[0_2px_8px_rgba(72,54,34,0.06)]">
          <div className="flex flex-col gap-0.5 text-[10.5px] text-[#6B5A48]">
            <div className="flex items-center justify-between gap-1.5">
              <span className="truncate font-medium text-[#463628]">
                {theaterSnapshot?.presets?.find(
                  (p) => p.id === (activeSession?.presetId ?? theaterSnapshot?.activePresetId),
                )?.name ?? "叙事卷轴"}
              </span>
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  onOpenWorldbookInspector();
                }}
                className="shrink-0 text-[10px] text-[#38487E] hover:underline cursor-pointer"
              >
                世界书 {activeCard?.lorebook?.length ?? 0}
                {(activeSession?.lastPromptTrace?.lorebookHits?.length ?? 0) > 0
                  ? ` · 命中 ${activeSession?.lastPromptTrace?.lorebookHits?.length}`
                  : ""}
              </button>
            </div>
            {(activeCard?.personality || (activeCard?.tags?.length ?? 0) > 0) && (
              <div className="line-clamp-2 text-[10px] leading-snug text-[#7E6B56]">
                {activeCard?.personality || activeCard?.tags.join(" · ")}
              </div>
            )}
          </div>
        </div>
      </div>
    </section>
  );
});
