import os
import shutil
import zipfile
import json
from pathlib import Path
import paramiko

def required_env(name: str) -> str:
    value = os.environ.get(name, "").strip()
    if not value:
        raise RuntimeError(f"Missing required environment variable: {name}")
    return value

def build_and_upload():
    proj_dir = Path("F:/Elaina")
    purified_dir = proj_dir / "Voice/Data/Process/segment_purified"
    
    # 1. Generate clean esd.list locally
    print("Generating local esd.list for Style-Bert-VITS2...")
    esd_lines = []
    
    # Process Anime
    anime_meta_path = purified_dir / "anime/metadata.json"
    if anime_meta_path.exists():
        with open(anime_meta_path, 'r', encoding='utf-8') as f:
            anime_meta = json.load(f)
        for seg in anime_meta:
            filename = Path(seg["final_path"]).name
            text = seg["text"].strip()
            # Format: [WAV_PATH]|[SPEAKER_NAME]|[LANGUAGE]|[TEXT]
            esd_lines.append(f"Data/Elaina/wavs/{filename}|Elaina|JP|{text}")
            
    # Process Drama CD
    drama_meta_path = purified_dir / "dramaCD/metadata.json"
    if drama_meta_path.exists():
        with open(drama_meta_path, 'r', encoding='utf-8') as f:
            drama_meta = json.load(f)
        for seg in drama_meta:
            filename = Path(seg["final_path"]).name
            text = seg["text"].strip()
            esd_lines.append(f"Data/Elaina/wavs/{filename}|Elaina|JP|{text}")
            
    local_esd_path = purified_dir / "esd.list"
    with open(local_esd_path, 'w', encoding='utf-8') as f:
        f.write("\n".join(esd_lines) + "\n")
    print(f"Generated esd.list with {len(esd_lines)} entries at: {local_esd_path}")
    
    # 2. Package all wav files into a single zip (flat layout)
    zip_path = purified_dir / "purified_wavs.zip"
    print(f"\nZipping {len(esd_lines)} WAV files into {zip_path}...")
    
    wav_count = 0
    with zipfile.ZipFile(zip_path, 'w', zipfile.ZIP_DEFLATED) as zip_file:
        # Zip Anime files
        anime_dir = purified_dir / "anime"
        for wav_path in anime_dir.glob("*.wav"):
            zip_file.write(wav_path, arcname=wav_path.name)
            wav_count += 1
            
        # Zip Drama CD files
        drama_dir = purified_dir / "dramaCD"
        for wav_path in drama_dir.glob("*.wav"):
            zip_file.write(wav_path, arcname=wav_path.name)
            wav_count += 1
            
    print(f"Successfully zipped {wav_count} files into {zip_path}! Size: {os.path.getsize(zip_path)/(1024*1024):.2f} MB")
    
    # 3. Upload to remote GPU server. Credentials must stay outside Git.
    host = required_env("ELAINA_UPLOAD_HOST")
    port = int(os.environ.get("ELAINA_UPLOAD_PORT", "22"))
    username = required_env("ELAINA_UPLOAD_USER")
    password = required_env("ELAINA_UPLOAD_PASSWORD")
    
    print(f"\nConnecting to remote GPU server {host}:{port}...")
    transport = paramiko.Transport((host, port))
    transport.default_window_size = 32 * 1024 * 1024
    transport.default_max_packet_size = 32768
    transport.connect(username=username, password=password)
    
    sftp = paramiko.SFTPClient.from_transport(
        transport,
        window_size=32 * 1024 * 1024,
        max_packet_size=32768
    )
    
    # Upload zip
    remote_zip = "/hy-tmp/purified_wavs.zip"
    print(f"Uploading {zip_path.name} to {remote_zip}...")
    sftp.put(str(zip_path), remote_zip)
    
    # Upload esd.list
    remote_esd = "/hy-tmp/Style-Bert-VITS2/Data/Elaina/esd.list"
    print(f"Uploading esd.list to {remote_esd}...")
    sftp.put(str(local_esd_path), remote_esd)
    
    sftp.close()
    transport.close()
    print("\nUpload completed successfully!")

if __name__ == "__main__":
    build_and_upload()
