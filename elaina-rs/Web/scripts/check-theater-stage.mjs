import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import ts from "typescript";

const webRoot = fileURLToPath(new URL("..", import.meta.url));
const theaterApiPath = join(webRoot, "src", "Service", "theaterApi.ts");
const theaterWindowPath = join(webRoot, "src", "UI", "Theater", "TheaterWindow.tsx");
const backdropStagePath = join(webRoot, "src", "UI", "Theater", "BackdropStage.tsx");

const tempDir = mkdtempSync(join(tmpdir(), "elaina-theater-stage-check-"));
try {
  // Stub commandBus so theaterApi helpers execute purely in Node without Tauri runtime.
  writeFileSync(
    join(tempDir, "commandBus.mjs"),
    "export const commandBus = {};\n",
    "utf8",
  );
  const transpiled = ts.transpileModule(readFileSync(theaterApiPath, "utf8"), {
    compilerOptions: {
      module: ts.ModuleKind.ES2022,
      target: ts.ScriptTarget.ES2022,
    },
  }).outputText.replace('from "./commandBus"', 'from "./commandBus.mjs"');
  const outApiPath = join(tempDir, "theaterApi.mjs");
  writeFileSync(outApiPath, transpiled, "utf8");

  const api = await import(`${pathToFileURL(outApiPath).href}?t=${Date.now()}`);

  // 1. Expression sprite lookup & alias resolution
  const card = {
    avatarPath: "avatars/amnesia.png",
    expressionSprites: {
      neutral: "assets/neutral.png",
      happy: "assets/happy.png",
      shy: "assets/shy.png",
    },
  };
  assert.equal(api.resolveCardExpressionSprite(card, "happy"), "assets/happy.png");
  assert.equal(api.resolveCardExpressionSprite(card, "embarrassed"), "assets/shy.png");
  assert.equal(api.resolveCardExpressionSprite(card, "surprised"), "assets/neutral.png");
  assert.equal(
    api.resolveCardExpressionSprite({ avatarPath: "avatars/solo.png", expressionSprites: {} }, "angry"),
    "avatars/solo.png",
  );

  // 2. Weather inference
  assert.equal(api.inferTheaterWeather("cold_moonlight", "snow_wind", "snowy_street"), "snow");
  assert.equal(api.inferTheaterWeather("rain_night", "soft_rain", "harbor"), "rain");
  assert.equal(api.inferTheaterWeather("warm_fireplace", "crackling_hearth", "inn"), "embers");
  assert.equal(api.inferTheaterWeather("soft_morning", "gentle_breeze", "sakura_hill"), "sakura");
  assert.equal(api.inferTheaterWeather("warm_dusk", "gentle_ambient", "opening_scene"), "dust");
  assert.equal(api.inferTheaterWeather("neutral_indoor", "gentle_ambient", "parlor"), "none");

  // 3. Emotion -> Mascot mood & Camera -> Stage cue mappings + Narrator detection
  assert.equal(api.mapTheaterEmotionToMascotMood("shy"), "Embarrassed");
  assert.equal(api.mapTheaterEmotionToMascotMood("teasing"), "Teasing");
  assert.equal(api.mapTheaterCameraToStageCue("close_up"), "close_up");
  assert.equal(api.mapTheaterCameraToStageCue("focus_speaker"), "focus_speaker");
  assert.equal(api.mapTheaterCameraToStageCue("wide"), "wide");
  assert.equal(api.isTheaterNarratorSpeaker("旁白"), true);
  assert.equal(api.isTheaterNarratorSpeaker("Narrator"), true);
  assert.equal(api.isTheaterNarratorSpeaker("伊蕾娜"), false);

  // 4. Structural invariants on BackdropStage & TheaterWindow
  const backdropSrc = readFileSync(backdropStagePath, "utf8");
  assert.match(backdropSrc, /preload\s*\.\s*decode\(\)/, "BackdropStage must pre-decode images before cross-fade");
  assert.match(backdropSrc, /fadingPrevSrc/, "BackdropStage must keep dual-buffer previous backdrop");

  const windowSrc = readFileSync(theaterWindowPath, "utf8");
  assert.ok(!/\binvoke\s*(?:<|\()/.test(windowSrc), "TheaterWindow must route IPC through commandBus");
  assert.match(windowSrc, /syncRender=\{false\}/, "Embedded MascotCanvas must set syncRender={false}");
  assert.match(windowSrc, /layered_rig/, "TheaterWindow must render layered_rig");
  assert.match(windowSrc, /portrait_sprites/, "TheaterWindow must render portrait_sprites");
  assert.match(windowSrc, /safeListen<string>\("object-event"/, "TheaterWindow must listen to streaming theater object-event deltas");

  console.log("Theater Tavern compatibility & dynamic stage checks passed.");
} finally {
  rmSync(tempDir, { recursive: true, force: true });
}
