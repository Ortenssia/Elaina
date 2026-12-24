import { bootSandboxHost } from "./host";
import { bootPresetRuntime } from "./presetRuntime";

const mode = new URLSearchParams(window.location.search).get("mode");
if (mode === "preset") {
  bootPresetRuntime();
} else {
  bootSandboxHost();
}
