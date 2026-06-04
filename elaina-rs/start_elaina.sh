#!/bin/bash

echo "======================================================="
echo "  Elaina - Starting Voice Server and Client...         "
echo "======================================================="

# 1. Parse command line arguments for TTS service overrides
SELECTED_TTS=""
# Keep arguments array intact for client/tauri if needed, but parse what we need
for arg in "$@"; do
    if [[ "$arg" == "--tts="* ]]; then
        SELECTED_TTS="${arg#*=}"
    fi
done
# Check if preceding arg was --tts or -t
ARG_INDEX=1
for arg in "$@"; do
    if [[ "$arg" == "--tts" || "$arg" == "-t" ]]; then
        NEXT_INDEX=$((ARG_INDEX + 1))
        SELECTED_TTS="${!NEXT_INDEX}"
    fi
    ARG_INDEX=$((ARG_INDEX + 1))
done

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
    elif [[ "$LOWER_TTS" == *"v2proplus"* ]]; then
        TTS_ID="gpt-sovits-v2proplus"
    elif [[ "$LOWER_TTS" == *"v4"* ]]; then
        TTS_ID="gpt-sovits-v4"
    elif [[ "$LOWER_TTS" == *"cosyvoice"* ]]; then
        TTS_ID="cosyvoice3"
    fi
fi

# Fallback: check directories if no selection matched
if [ -z "$TTS_ID" ]; then
    if [ -d "Voice/Engines/Style-Bert-VITS2" ]; then
        TTS_ID="style-bert-vits2-jpextra"
    elif [ -d "Voice/Engines/GPT-SoVITS" ]; then
        TTS_ID="gpt-sovits-v2proplus"
    elif [ -d "Voice/Engines/CosyVoice" ]; then
        TTS_ID="cosyvoice3"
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
elif [ "$TTS_ID" = "gpt-sovits-v2proplus" ]; then
    GS_DIR="Voice/Engines/GPT-SoVITS"
    if [ -d "$GS_DIR" ]; then
        echo "[Start] Starting GPT-SoVITS V2ProPlus Voice Server in background..."
        PYTHON_PATH=".conda/envs/GPTSoVITS/bin/python"
        if [ -f "$PYTHON_PATH" ]; then
            (cd "$GS_DIR" && PYTHONPATH=".:GPT_SoVITS:$PYTHONPATH" "../../$PYTHON_PATH" api_v2.py -p 9880 -c GPT_SoVITS/configs/tts_infer.yaml) > /dev/null 2>&1 &
        else
            echo "[Error] Conda Python env 'GPTSoVITS' not found at $PYTHON_PATH"
        fi
        sleep 3
    else
        echo "[Warn] GPT-SoVITS engine directory not found at $GS_DIR"
    fi
elif [ "$TTS_ID" = "gpt-sovits-v4" ]; then
    GS_DIR="Voice/Engines/GPT-SoVITS"
    if [ -d "$GS_DIR" ]; then
        echo "[Start] Starting GPT-SoVITS V4 Voice Server in background..."
        PYTHON_PATH=".conda/envs/GPTSoVITS/bin/python"
        if [ -f "$PYTHON_PATH" ]; then
            (cd "$GS_DIR" && PYTHONPATH=".:GPT_SoVITS:$PYTHONPATH" "../../$PYTHON_PATH" api_v2.py -p 9881 -c GPT_SoVITS/configs/tts_infer_v4.yaml) > /dev/null 2>&1 &
        else
            echo "[Error] Conda Python env 'GPTSoVITS' not found at $PYTHON_PATH"
        fi
        sleep 3
    else
        echo "[Warn] GPT-SoVITS engine directory not found at $GS_DIR"
    fi
elif [ "$TTS_ID" = "cosyvoice3" ]; then
    CV_DIR="Voice/Engines/CosyVoice"
    if [ -d "$CV_DIR" ]; then
        echo "[Start] Starting CosyVoice3 Voice Server in background..."
        PYTHON_PATH=".conda/envs/CosyVoice3/bin/python"
        if [ -f "$PYTHON_PATH" ]; then
            (cd "$CV_DIR" && PYTHONPATH=".:third_party/Matcha-TTS:$PYTHONPATH" PYTHONUNBUFFERED=1 "../../$PYTHON_PATH" cosyvoice_server.py) > /dev/null 2>&1 &
        else
            echo "[Error] Conda Python env 'CosyVoice3' not found at $PYTHON_PATH"
        fi
        sleep 3
    else
        echo "[Warn] CosyVoice engine directory not found at $CV_DIR"
    fi
else
    echo "[Info] No TTS service started (TTS_ID='$TTS_ID')."
fi

# 2. Load mobile relay config from the social connector .env
SOCIAL_CONNECTOR_ENV="social-connector/.env"
ELAINA_MOBILE_HTTP_PORT="11451"

if [ -f "$SOCIAL_CONNECTOR_ENV" ]; then
    while IFS= read -r line || [ -n "$line" ]; do
        if [[ ! "$line" =~ ^# ]] && [[ "$line" =~ = ]]; then
            var_name=$(echo "$line" | cut -d'=' -f1)
            var_val=$(echo "$line" | cut -d'=' -f2-)
            export "$var_name=$var_val"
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

if [ -z "$ELAINA_MOBILE_AUTH_TOKEN" ]; then
    echo "[Warn] ELAINA_MOBILE_AUTH_TOKEN is empty; mobile relay will not start."
else
    echo "[Start] Mobile relay configured on 127.0.0.1:$ELAINA_MOBILE_HTTP_PORT"
fi

# 3. Start Tauri client
if [ -f "target/release/elaina-tauri" ]; then
    echo "[Start] Launching packaged Elaina Tauri Client..."
    ./target/release/elaina-tauri
elif [ -f "target/release/elaina" ]; then
    echo "[Start] Launching packaged Elaina Client..."
    ./target/release/elaina
else
    echo "[Start] Release binary not found. Launching via cargo tauri dev..."
    if command -v cargo-tauri >/dev/null 2>&1; then
        cargo tauri dev
    elif command -v npx >/dev/null 2>&1; then
        npx tauri dev
    else
        cargo run --bin elaina-tauri
    fi
fi
