# Tool Layout

`Tool` contains offline and operator-facing utilities. Runtime code in `Src/` must not
import from this directory.

- `launch/`: PowerShell entry points for chat, app launch, and local model servers.
- `voice/`: voice dataset extraction, demixing, clustering, reference audio, and post-processing.
- `character/`: character production GUI and character database initialization.
- `vision/`: SeeThrough and visual pipeline setup helpers.
- `image/psd/`: PSD slicing, alignment, inspection, and layout utilities.
- `maintenance/`: repair and validation scripts for local operator use.
- `skills/`: Codex skill bundles and their local resources.

New tools should be placed by domain first. Avoid adding broad `scripts/` or `tools/`
folders again; if a script has no stable owner yet, put it in `maintenance/` with a
short deletion or promotion plan.

Voice dataset convention: canonical training WAV files are `44.1kHz`, mono,
`PCM_16`. ECAPA/VAD/Whisper may internally resample to `16kHz`; that is analysis
audio, not the exported training format.
