# Automated setup script for See-through AI Live2D on Windows (RTX 4070 Laptop)
$ErrorActionPreference = "Stop"

Write-Output "=== Starting Local See-Through AI Live2D Environment Setup ==="

$InstallPath = "F:\Elaina\see-through"

# 1. Clone the repository
if (-not (Test-Path $InstallPath)) {
    Write-Output "Cloning shitagaki-lab/see-through repository..."
    git clone https://github.com/shitagaki-lab/see-through $InstallPath
} else {
    Write-Output "Repository already exists at $InstallPath, updating..."
    cd $InstallPath
    git pull
    cd F:\Elaina
}

# 2. Create conda environment
Write-Output "Creating conda environment 'see_through' with Python 3.12..."
conda create -n see_through python=3.12 -y

# Get the path to python in the new conda environment
$CondaEnvPath = "C:\Users\20476\.conda\envs\see_through"
if (-not (Test-Path $CondaEnvPath)) {
    # Check default miniconda/anaconda paths if not in user home
    $CondaEnvPath = "C:\ProgramData\anaconda3\envs\see_through"
}
if (-not (Test-Path $CondaEnvPath)) {
    # Fallback to conda run syntax
    $PythonExe = "conda run -n see_through python"
    $PipExe = "conda run -n see_through pip"
} else {
    $PythonExe = "$CondaEnvPath\python.exe"
    $PipExe = "$CondaEnvPath\Scripts\pip.exe"
}

Write-Output "Using Python: $PythonExe"
Write-Output "Using Pip: $PipExe"

# 3. Install PyTorch with CUDA 12.8 support (perfect for RTX 4070)
Write-Output "Installing PyTorch with CUDA 12.8 support (this takes a few minutes, downloading ~2.5GB)..."
# We run the command using conda run to ensure it is installed in the correct environment
conda run -n see_through pip install torch==2.8.0+cu128 torchvision==0.23.0+cu128 torchaudio==2.8.0+cu128 --index-url https://download.pytorch.org/whl/cu128

# 4. Install other dependencies
Write-Output "Installing requirements.txt from repository..."
cd $InstallPath
conda run -n see_through pip install -r requirements.txt

# 5. Asset setup for Windows (copying common/assets to assets root)
Write-Output "Setting up assets..."
if (Test-Path "common/assets") {
    if (-not (Test-Path "assets")) {
        Copy-Item -Path "common/assets" -Destination "assets" -Recurse -Force
        Write-Output "Assets copied successfully."
    } else {
        Write-Output "Assets already set up."
    }
} else {
    Write-Output "Warning: common/assets directory not found."
}

# 6. Create a quick startup script
$StartScript = @"
@echo off
set HF_ENDPOINT=https://hf-mirror.com
cd /d F:\Elaina\see-through
echo Activating see_through environment...
call conda activate see_through
echo Launching See-through UI...
python ui/ui/launch.py
pause
"@
$StartScript | Out-File -FilePath "F:\Elaina\启动SeeThrough.bat" -Encoding ascii

Write-Output "=== Setup Completed Successfully! ==="
Write-Output "You can launch the tool locally anytime by running F:\Elaina\启动SeeThrough.bat!"
