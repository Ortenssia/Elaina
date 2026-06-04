#!/bin/bash

echo "======================================================="
echo "  Elaina - Building Release (Tauri)..."
echo "======================================================="

# Get script directory
DIR="$( cd "$( dirname "${BASH_SOURCE[0]}" )" && pwd )"
cd "$DIR"

# Run cargo tauri build
echo "[Build] Running cargo tauri build..."
cargo tauri build
if [ $? -ne 0 ]; then
    echo ""
    echo "[Error] Build failed! Please check the errors above."
    exit 1
fi

echo ""
echo "[Sync] Copying release build to Startup directory..."
mkdir -p ../Startup
if [ -f "target/release/elaina-tauri" ]; then
    cp -f "target/release/elaina-tauri" "../Startup/elaina-tauri"
elif [ -f "target/release/elaina" ]; then
    cp -f "target/release/elaina" "../Startup/elaina"
fi

echo ""
echo "======================================================="
echo "  Build complete! All copies are now up to date."
echo "======================================================="
