import subprocess
import time
import os
from pathlib import Path

def run():
    os.environ["PYTHONUNBUFFERED"] = "1"
    
    out_path = r"f:\Elaina\tests\manual\direct_output.txt"
    err_path = r"f:\Elaina\tests\manual\direct_error.txt"
    
    out_file = open(out_path, "w", encoding="utf-8")
    err_file = open(err_path, "w", encoding="utf-8")
    
    proc = subprocess.Popen(
        [r"F:\Elaina\dist\Elaina.exe"],
        stdout=out_file,
        stderr=err_file
    )
    
    time.sleep(5)
    
    proc.terminate()
    try:
        proc.wait(timeout=2)
    except subprocess.TimeoutExpired:
        proc.kill()
        
    out_file.close()
    err_file.close()

if __name__ == "__main__":
    run()
