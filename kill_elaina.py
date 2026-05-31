import psutil
import os

def main():
    print("=== SEARCHING AND KILLING ALL COMPANION PROCESSES ===")
    current_pid = os.getpid()
    killed = 0
    
    keywords = ["elaina", "魔女", "witch", "workshop", "cosyvoice", "gpt-sovits", "style-bert"]
    
    for proc in psutil.process_iter(['pid', 'name', 'exe', 'cmdline']):
        try:
            pid = proc.info['pid']
            if pid == current_pid:
                continue
            name = proc.info['name'] or ""
            exe = proc.info['exe'] or ""
            cmdline = proc.info['cmdline'] or []
            cmd_str = " ".join(cmdline)
            
            # Avoid killing ourself
            if "kill_elaina.py" in cmd_str:
                continue
                
            match = False
            for kw in keywords:
                if (kw in name.lower() or 
                    kw in exe.lower() or 
                    kw in cmd_str.lower()):
                    match = True
                    break
            
            if match:
                print(f"Found process: {name} (PID: {pid})")
                print(f"  Exe: {exe}")
                print(f"  Cmd: {cmd_str}")
                proc.kill()
                print("  -> KILLED")
                killed += 1
        except Exception:
            pass
    print(f"Done. Terminated {killed} processes.")

if __name__ == "__main__":
    main()
