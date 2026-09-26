"""Run the Debug-only native fixture on a verified private Windows desktop."""
import ctypes
from ctypes import wintypes as w
import json
import msvcrt
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import uuid

if sys.platform != 'win32':
    raise SystemExit('Native layout acceptance requires Windows.')
exe, fixture = (Path(arg).resolve() for arg in sys.argv[1:3])
user32 = ctypes.WinDLL('user32', use_last_error=True)
kernel32 = ctypes.WinDLL('kernel32', use_last_error=True)
class StartupInfo(ctypes.Structure):
    _fields_ = [('cb', w.DWORD), ('lpReserved', w.LPWSTR), ('lpDesktop', w.LPWSTR), ('lpTitle', w.LPWSTR),
                ('dwX', w.DWORD), ('dwY', w.DWORD), ('dwXSize', w.DWORD), ('dwYSize', w.DWORD),
                ('dwXCountChars', w.DWORD), ('dwYCountChars', w.DWORD), ('dwFillAttribute', w.DWORD),
                ('dwFlags', w.DWORD), ('wShowWindow', w.WORD), ('cbReserved2', w.WORD),
                ('lpReserved2', ctypes.c_void_p), ('hStdInput', w.HANDLE), ('hStdOutput', w.HANDLE), ('hStdError', w.HANDLE)]
class ProcessInfo(ctypes.Structure):
    _fields_ = [('hProcess', w.HANDLE), ('hThread', w.HANDLE), ('dwProcessId', w.DWORD), ('dwThreadId', w.DWORD)]
user32.CreateDesktopW.argtypes = [w.LPCWSTR, w.LPCWSTR, ctypes.c_void_p, w.DWORD, w.DWORD, ctypes.c_void_p]
user32.CreateDesktopW.restype = w.HANDLE
user32.CloseDesktop.argtypes = [w.HANDLE]
kernel32.CreateProcessW.argtypes = [w.LPCWSTR, w.LPWSTR, ctypes.c_void_p, ctypes.c_void_p, w.BOOL, w.DWORD, ctypes.c_void_p, w.LPCWSTR, ctypes.POINTER(StartupInfo), ctypes.POINTER(ProcessInfo)]
kernel32.CreateProcessW.restype = w.BOOL
kernel32.WaitForSingleObject.argtypes = [w.HANDLE, w.DWORD]
kernel32.TerminateProcess.argtypes = [w.HANDLE, w.UINT]
kernel32.GetExitCodeProcess.argtypes = [w.HANDLE, ctypes.POINTER(w.DWORD)]
kernel32.CloseHandle.argtypes = [w.HANDLE]
name = 'elaina_layout_' + uuid.uuid4().hex
desktop = user32.CreateDesktopW(name, None, None, 0, 0x10000000, None)
if not desktop:
    raise ctypes.WinError(ctypes.get_last_error())
try:
    with tempfile.TemporaryFile() as log, open(os.devnull, 'rb') as stdin:
        handles = [msvcrt.get_osfhandle(f.fileno()) for f in (stdin, log)]
        for handle in handles:
            os.set_handle_inheritable(handle, True)
        startup = StartupInfo(cb=ctypes.sizeof(StartupInfo), lpDesktop='winsta0\\' + name,
                              dwFlags=0x100, hStdInput=handles[0], hStdOutput=handles[1], hStdError=handles[1])
        env = dict(os.environ, ELAINA_PRIVATE_DESKTOP=name, ELAINA_LAYOUT_SMOKE_SCRIPT=str(fixture))
        block = ctypes.create_unicode_buffer('\0'.join(f'{k}={v}' for k, v in sorted(env.items(), key=lambda kv: kv[0].upper())) + '\0\0')
        command = ctypes.create_unicode_buffer(subprocess.list2cmdline([str(exe), '--companion-layout-smoke']))
        child = ProcessInfo()
        if not kernel32.CreateProcessW(str(exe), command, None, None, True, 0x08000400, block,
                                      str(exe.parent), ctypes.byref(startup), ctypes.byref(child)):
            raise ctypes.WinError(ctypes.get_last_error())
        try:
            waited = kernel32.WaitForSingleObject(child.hProcess, 60000)
            if waited != 0:
                kernel32.TerminateProcess(child.hProcess, 1)
                kernel32.WaitForSingleObject(child.hProcess, 5000)
                raise RuntimeError('Owned native fixture timed out')
            code = w.DWORD()
            kernel32.GetExitCodeProcess(child.hProcess, ctypes.byref(code))
        finally:
            kernel32.CloseHandle(child.hThread)
            kernel32.CloseHandle(child.hProcess)
        log.seek(0)
        output = log.read().decode('utf-8', errors='replace')
        print(output)
        print(f"NATIVE_EXIT {code.value:#x}")
        results = [json.loads(line) for line in output.splitlines() if line.startswith('{')]
        passed = results and results[-1].get('passed') and f'PRIVATE_DESKTOP {name}' in output
        raise SystemExit(0 if passed else 1)
finally:
    user32.CloseDesktop(desktop)
