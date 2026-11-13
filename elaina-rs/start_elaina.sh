#!/bin/bash

echo "======================================================="
echo "  Elaina - Starting Voice Server and Client...         "
echo "======================================================="

# Resolve resources independently of the caller's working directory.
SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
ELAINA_ROOT="${ELAINA_ROOT:-$(dirname -- "$SCRIPT_DIR")}"
cd -- "$ELAINA_ROOT" || exit 2
export ELAINA_ROOT="$(pwd -P)"
SELECTED_TTS=""
CHECK_ONLY=0
CLIENT_ARGS=()
while (( $# > 0 )); do
    case "$1" in
        --tts|-t)
            if (( $# < 2 )); then echo "[Error] --tts requires a provider name." >&2; exit 2; fi
            SELECTED_TTS="$2"; shift 2 ;;
        --tts=*) SELECTED_TTS="${1#*=}"; shift ;;
        --check) CHECK_ONLY=1; shift ;;
        *) CLIENT_ARGS+=("$1"); shift ;;
    esac
done

if [[ ! -d "$ELAINA_ROOT/Characters/Elaina" ]]; then
    echo "[Error] Character resources missing under ELAINA_ROOT: $ELAINA_ROOT" >&2
    exit 2
fi
if [[ -z "${ELAINA_DATABASE_URL:-}" ]] && { [[ ! -f "$ELAINA_ROOT/.env" ]] || ! awk '/^[[:space:]]*ELAINA_DATABASE_URL[[:space:]]*=/ { v=substr($0,index($0,"=")+1); gsub(/[[:space:]\047\042]/,"",v); if(length(v)>0) found=1 } END { exit !found }' "$ELAINA_ROOT/.env"; }; then
    echo "[Error] Set ELAINA_DATABASE_URL in the project .env or environment before launching." >&2
    exit 2
fi
if (( CHECK_ONLY )); then
    for binary in "$ELAINA_ROOT/Startup/elaina-tauri-debug" "$SCRIPT_DIR/target/debug/elaina-tauri" "$SCRIPT_DIR/target/release/elaina-tauri"; do
        if [[ -x "$binary" ]]; then
            echo "[Check] Launch paths and database configuration found. Connectivity is checked by the app."
            exit 0
        fi
    done
    echo "[Error] Native client missing. Build Web assets, then cargo build -p elaina-tauri in $SCRIPT_DIR." >&2
    exit 2
fi

# 2. If not specified via arguments, check environment variable ELAINA_DEFAULT_TTS
if [ -z "$SELECTED_TTS" ]; then
    SELECTED_TTS="$ELAINA_DEFAULT_TTS"
fi

# 3. If still empty, parse default TTS provider from Config/setting.yaml
if [ -z "$SELECTED_TTS" ] && [ -f "Config/setting.yaml" ]; then
    PROVIDER_LINE=$(awk '/tts_primary:/ {flag=1; next} flag && /provider:/ {print $2; exit} flag && !/^[[:space:]]+/ {flag=0}' Config/setting.yaml)
    if [ -n "$PROVIDER_LINE" ]; then
        SELECTED_TTS=$(echo "$PROVIDER_LINE" | tr -d '"'\'' ')
    fi
fi

# 4. Normalize the selected TTS provider name to lowercased ID
TTS_ID=""
if [ -n "$SELECTED_TTS" ]; then
    LOWER_TTS=$(echo "$SELECTED_TTS" | tr '[:upper:]' '[:lower:]')
    if [[ "$LOWER_TTS" == *"style-bert"* ]]; then
        TTS_ID="style-bert-vits2-jpextra"
    elif [[ "$LOWER_TTS" == *"v5turbo"* ]]; then
        TTS_ID="gpt-sovits-v5turbo"
    elif [[ "$LOWER_TTS" == *"v5dev"* || "$LOWER_TTS" == *"v5"* ]]; then
        TTS_ID="gpt-sovits-v5dev"
    fi
fi

# Fallback: check directories if no selection matched
if [ -z "$TTS_ID" ]; then
    if [ -d "Voice/Engines/Style-Bert-VITS2" ]; then
        TTS_ID="style-bert-vits2-jpextra"
    elif [ -d "Voice/Engines/GPT-SoVITS" ]; then
        TTS_ID="gpt-sovits-v5dev"
    fi
fi

# 5. Start the selected TTS service in background
if [ "$TTS_ID" = "style-bert-vits2-jpextra" ]; then
    SB_DIR="Voice/Engines/Style-Bert-VITS2"
    if [ -d "$SB_DIR" ]; then
        echo "[Start] Starting Style-Bert-VITS2 Voice Server in background..."
        if [ -f "$SB_DIR/venv/bin/python" ]; then
            (cd "$SB_DIR" && ./venv/bin/python server_fastapi.py) > /dev/null 2>&1 &
        elif [ -f "$SB_DIR/Server.sh" ]; then
            (cd "$SB_DIR" && ./Server.sh) > /dev/null 2>&1 &
        else
            (cd "$SB_DIR" && python3 server_fastapi.py) > /dev/null 2>&1 &
        fi
        sleep 3
    else
        echo "[Warn] Style-Bert-VITS2 engine directory not found at $SB_DIR"
    fi
elif [ "$TTS_ID" = "gpt-sovits-v5dev" ]; then
    GS_DIR="Voice/Engines/GPT-SoVITS"
    if [ -d "$GS_DIR" ]; then
        echo "[Start] Starting GPT-SoVITS V5Dev Voice Server in background..."
        PYTHON_PATH="$ELAINA_ROOT/.conda/envs/GPTSoVITS/bin/python"
        if [ -f "$PYTHON_PATH" ]; then
            (cd "$GS_DIR" && PYTHONPATH=".:GPT_SoVITS:$PYTHONPATH" "$PYTHON_PATH" api_v2.py -p 9880 -c GPT_SoVITS/configs/tts_infer_v5dev.yaml) > /dev/null 2>&1 &
        else
            echo "[Error] Conda Python env 'GPTSoVITS' not found at $PYTHON_PATH"
        fi
        sleep 3
    else
        echo "[Warn] GPT-SoVITS engine directory not found at $GS_DIR"
    fi
elif [ "$TTS_ID" = "gpt-sovits-v5turbo" ]; then
    GS_DIR="Voice/Engines/GPT-SoVITS"
    if [ -d "$GS_DIR" ]; then
        echo "[Start] Starting GPT-SoVITS V5Turbo Voice Server in background..."
        PYTHON_PATH="$ELAINA_ROOT/.conda/envs/GPTSoVITS/bin/python"
        if [ -f "$PYTHON_PATH" ]; then
            (cd "$GS_DIR" && PYTHONPATH=".:GPT_SoVITS:$PYTHONPATH" "$PYTHON_PATH" api_v2.py -p 9881 -c GPT_SoVITS/configs/tts_infer_v5turbo.yaml) > /dev/null 2>&1 &
        else
            echo "[Error] Conda Python env 'GPTSoVITS' not found at $PYTHON_PATH"
        fi
        sleep 3
    else
        echo "[Warn] GPT-SoVITS engine directory not found at $GS_DIR"
    fi
else
    echo "[Info] No TTS service started (TTS_ID='$TTS_ID')."
fi

# 2. Load mobile relay config from the social connector .env
SOCIAL_CONNECTOR_ENV="$SCRIPT_DIR/social-connector/.env"
ELAINA_MOBILE_HTTP_PORT="${ELAINA_MOBILE_HTTP_PORT:-11451}"

if [ -f "$SOCIAL_CONNECTOR_ENV" ]; then
    while IFS= read -r line || [ -n "$line" ]; do
        line="${line%$'\r'}"
        if [[ ! "$line" =~ ^# ]] && [[ "$line" =~ = ]]; then
            var_name=$(echo "$line" | cut -d'=' -f1)
            var_val=$(echo "$line" | cut -d'=' -f2-)
            if [[ "$var_name" =~ ^[A-Za-z_][A-Za-z0-9_]*$ ]]; then
                if [[ "$var_val" == \"*\" || "$var_val" == \'*\' ]]; then var_val="${var_val:1:${#var_val}-2}"; fi
                export "$var_name=$var_val"
            fi
        fi
    done < "$SOCIAL_CONNECTOR_ENV"
fi

if [ -n "$ELAINA_RUNTIME_URL" ]; then
    PORT_PART="${ELAINA_RUNTIME_URL##*:}"
    PORT_ONLY="${PORT_PART%%/*}"
    if [[ "$PORT_ONLY" =~ ^[0-9]+$ ]]; then
        ELAINA_MOBILE_HTTP_PORT="$PORT_ONLY"
    fi
fi

export ELAINA_MOBILE_HTTP_PORT

if [ -z "$ELAINA_MOBILE_AUTH_TOKEN" ]; then
    echo "[Warn] ELAINA_MOBILE_AUTH_TOKEN is empty; mobile relay will not start."
else
    echo "[Start] Mobile relay configured on 127.0.0.1:$ELAINA_MOBILE_HTTP_PORT"
fi

# Start a built native client with the runtime root retained. Development runs
# use the Rust workspace, while the backend still resolves data via ELAINA_ROOT.
for binary in "$ELAINA_ROOT/Startup/elaina-tauri-debug" "$SCRIPT_DIR/target/debug/elaina-tauri" "$SCRIPT_DIR/target/release/elaina-tauri"; do
    if [[ -x "$binary" ]]; then
        "$binary" "${CLIENT_ARGS[@]}"
        exit $?
    fi
done
cd -- "$SCRIPT_DIR" || exit 2
if command -v cargo-tauri >/dev/null 2>&1; then
    cargo tauri dev -- "${CLIENT_ARGS[@]}"
elif command -v npx >/dev/null 2>&1; then
    npx tauri dev -- "${CLIENT_ARGS[@]}"
else
    cargo run -p elaina-tauri --bin elaina-tauri -- "${CLIENT_ARGS[@]}"
fi
