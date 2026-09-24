import assert from "node:assert/strict";
import { selectStartupJourney } from "../src/Service/offlineJourney.ts";

const resumed = Date.UTC(2026, 8, 25, 8, 0, 0);
const bridge = {
  last_observed_at: new Date(resumed - 6 * 60 * 60 * 1000).toISOString(),
  resumed_at: new Date(resumed).toISOString(),
  scene: "roadside_pause",
  story: {
    premise: "清晨路过村庄",
    beats: ["伊蕾娜用魔法扶起一座倾斜的风车"],
    lingering_thought: "她继续赶路",
  },
};

assert.equal(selectStartupJourney(bridge, resumed + 30_000), bridge);
assert.equal(selectStartupJourney({ ...bridge, story: null }, resumed + 30_000), null);
assert.equal(selectStartupJourney({ ...bridge, last_observed_at: new Date(resumed - 5 * 60 * 60 * 1000).toISOString() }, resumed + 30_000), null);
assert.equal(selectStartupJourney(bridge, resumed + 6 * 60 * 1000), null);
assert.equal(selectStartupJourney({ ...bridge, story: { ...bridge.story, beats: [] } }, resumed + 30_000), null);

console.log("Offline journey startup selection checks passed.");
