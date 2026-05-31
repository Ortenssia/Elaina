"""Windows keyboard hook used by the desktop pet engine."""

from __future__ import annotations

import ctypes
import ctypes.wintypes as wintypes
import sys
import threading
from collections.abc import Callable

from PySide6.QtCore import QObject, Signal

WH_KEYBOARD_LL = 13
WM_KEYDOWN = 0x0100
WM_SYSKEYDOWN = 0x0104
WM_KEYUP = 0x0101
WM_SYSKEYUP = 0x0105
VK_T = 0x54

LRESULT = ctypes.c_long
HOOKPROC = ctypes.CFUNCTYPE(LRESULT, ctypes.c_int, wintypes.WPARAM, wintypes.LPARAM)


class KBDLLHOOKSTRUCT(ctypes.Structure):
    _fields_ = [
        ("vkCode", wintypes.DWORD),
        ("scanCode", wintypes.DWORD),
        ("flags", wintypes.DWORD),
        ("time", wintypes.DWORD),
        ("dwExtraInfo", ctypes.POINTER(wintypes.ULONG)),
    ]


class _KeyboardSignals(QObject):
    ptt_pressed = Signal(int)
    ptt_released = Signal(int)


class KeyboardHookManager:
    """Manage a system-wide push-to-talk keyboard hook."""

    def __init__(self, ptt_key: int = VK_T) -> None:
        self.ptt_key = ptt_key
        self.signals = _KeyboardSignals()
        self._hook_id: wintypes.HHOOK | None = None
        self._thread: threading.Thread | None = None
        self._hook_proc_ref: HOOKPROC | None = None
        self._key_pressed = False
        self._running = False

    def set_hooks(
        self,
        on_press: Callable[[], None] | None = None,
        on_release: Callable[[], None] | None = None,
    ) -> None:
        """Compatibility adapter for older audio engine code."""
        if on_press:
            self.signals.ptt_pressed.connect(lambda _vk: on_press())
        if on_release:
            self.signals.ptt_released.connect(lambda _vk: on_release())

    def start(self) -> None:
        self.install()

    def stop(self) -> None:
        self.uninstall()

    def install(self) -> None:
        if self._running:
            return
        if sys.platform != "win32":
            print("[KeyboardHook] PTT hook only supported on Windows.")
            return
        self._running = True
        self._thread = threading.Thread(target=self._hook_thread, daemon=True, name="PTT-Hook")
        self._thread.start()

    def uninstall(self) -> None:
        self._running = False
        if self._hook_id:
            try:
                ctypes.WinDLL("user32", use_last_error=True).UnhookWindowsHookEx(self._hook_id)
            except Exception as exc:
                print(f"[KeyboardHook] UnhookWindowsHookEx failed: {exc}")
            self._hook_id = None

    def _hook_thread(self) -> None:
        user32 = ctypes.WinDLL("user32", use_last_error=True)
        kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)

        def low_level_handler(
            n_code: int, w_param: wintypes.WPARAM, l_param: wintypes.LPARAM
        ) -> LRESULT:
            if n_code >= 0:
                kb = ctypes.cast(l_param, ctypes.POINTER(KBDLLHOOKSTRUCT)).contents
                if kb.vkCode == self.ptt_key:
                    if w_param in (WM_KEYDOWN, WM_SYSKEYDOWN) and not self._key_pressed:
                        self._key_pressed = True
                        self.signals.ptt_pressed.emit(kb.vkCode)
                    elif w_param in (WM_KEYUP, WM_SYSKEYUP) and self._key_pressed:
                        self._key_pressed = False
                        self.signals.ptt_released.emit(kb.vkCode)
            return user32.CallNextHookEx(self._hook_id, n_code, w_param, l_param)

        self._hook_proc_ref = HOOKPROC(low_level_handler)
        self._hook_id = user32.SetWindowsHookExW(
            WH_KEYBOARD_LL, self._hook_proc_ref, kernel32.GetModuleHandleW(None), 0
        )
        if not self._hook_id:
            print(f"[KeyboardHook] SetWindowsHookExW failed, error={ctypes.get_last_error()}")
            self._running = False
            return

        msg = wintypes.MSG()
        while self._running:
            ret = user32.GetMessageW(ctypes.byref(msg), None, 0, 0)
            if ret in (0, -1):
                break
            user32.TranslateMessage(ctypes.byref(msg))
            user32.DispatchMessageW(ctypes.byref(msg))

        if self._hook_id:
            user32.UnhookWindowsHookEx(self._hook_id)
            self._hook_id = None
