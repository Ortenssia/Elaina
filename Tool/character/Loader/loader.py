# -*- coding: utf-8 -*-
import threading

from Loader.bootstrap import build_runtime


class RuntimeLoader:
    def __init__(self):
        self.runtime = None
        self._runtime_loaded = False

    def async_load(self, on_loaded_callback, on_error_callback=None) -> None:
        def _load():
            try:
                self.runtime = build_runtime()
                self._runtime_loaded = True
                on_loaded_callback(self.runtime)
            except Exception as exc:
                self._runtime_loaded = False
                if on_error_callback:
                    on_error_callback(exc)
                else:
                    print(f"[Runtime Loader Error] {exc}")

        threading.Thread(target=_load, daemon=True, name="RuntimeLoader").start()
