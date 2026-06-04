#!/bin/bash
set -e

echo "======================================================="
echo "  Installing Tauri v2 Prerequisites for Ubuntu/Debian  "
echo "======================================================="

sudo apt-get update
sudo apt-get install -y \
  libwebkit2gtk-4.1-dev \
  build-essential \
  curl \
  wget \
  file \
  libxdo-dev \
  libssl-dev \
  libayatana-appindicator3-dev \
  librsvg2-dev

echo "======================================================="
echo "  Prerequisites installation complete!               "
echo "======================================================="
