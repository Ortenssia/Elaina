#!/bin/bash

echo "======================================================="
echo "  Elaina - Starting Voice Server and Client...         "
echo "======================================================="

# 1. Start Style-Bert-VITS2 Voice Server in the background if available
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
