"""Offline, staged FP32 export of one installed Style-Bert safetensors weight."""
import argparse
import contextlib
import json
import os
from pathlib import Path
import shutil
import sys
import tempfile


def progress(phase, message):
    print("ELAINA_EXPORT " + json.dumps({"phase": phase, "message": message}, ensure_ascii=False), flush=True)


def join_export_job():
    """Join from the real interpreter, not the Windows venv launcher."""
    name = os.environ.get("ELAINA_EXPORT_JOB")
    if os.name != "nt" or not name:
        return
    import ctypes
    from ctypes import wintypes
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.OpenJobObjectW.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.LPCWSTR]
    kernel.OpenJobObjectW.restype = wintypes.HANDLE
    kernel.GetCurrentProcess.restype = wintypes.HANDLE
    kernel.AssignProcessToJobObject.argtypes = [wintypes.HANDLE, wintypes.HANDLE]
    kernel.AssignProcessToJobObject.restype = wintypes.BOOL
    kernel.CloseHandle.argtypes = [wintypes.HANDLE]
    job = kernel.OpenJobObjectW(0x0001, False, name)  # JOB_OBJECT_ASSIGN_PROCESS
    if not job:
        raise ctypes.WinError(ctypes.get_last_error())
    try:
        if not kernel.AssignProcessToJobObject(job, kernel.GetCurrentProcess()):
            raise ctypes.WinError(ctypes.get_last_error())
    finally:
        kernel.CloseHandle(job)  # Only the runtime retains the owning handle.


def model_source(engine, identity):
    parts = identity.split("/")
    if len(parts) != 2 or any(not p or p in (".", "..") or any(c in p for c in "\\:\x00") for p in parts):
        raise ValueError("请选择已安装的模型权重，格式应为目录/权重名")
    assets = (engine / "model_assets").resolve()
    source = (assets / (identity + ".safetensors")).resolve()
    if not source.is_relative_to(assets) or not source.is_file():
        raise ValueError("未找到此模型的 safetensors 权重，或路径超出模型目录")
    for name in ("config.json", "style_vectors.npy"):
        path = (source.parent / name).resolve()
        if not path.is_relative_to(assets) or not path.is_file():
            raise ValueError("权重缺少配套文件：" + name)
    return source


@contextlib.contextmanager
def export_lock(runtime):
    runtime.mkdir(parents=True, exist_ok=True)
    with (runtime / ".export.lock").open("a+b") as lock:
        lock.seek(0)
        if os.name == "nt":
            import msvcrt
            if lock.read(1) == b"":
                lock.write(b"0"); lock.flush()
            lock.seek(0)
            try:
                msvcrt.locking(lock.fileno(), msvcrt.LK_NBLCK, 1)
            except OSError as error:
                raise RuntimeError("另一项模型转换正在运行，请等待完成") from error
        else:
            import fcntl
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        yield


def publish(staged, destination, record):
    """The graph is the commit marker; recover only our interrupted publications."""
    data = destination.with_name(destination.name + ".data")
    pending = destination.with_name(destination.name + ".exporting.json")
    if destination.exists():
        raise FileExistsError("该权重已有 ONNX 导出，不会覆盖：" + str(destination))
    if pending.is_file() and not destination.exists():
        old = json.loads(pending.read_text(encoding="utf-8"))
        if old.get("owner") == "elaina.weight-export.v1" and old.get("model") == record["model"]:
            data.unlink(missing_ok=True)
            pending.unlink()
    if data.exists():
        raise FileExistsError("目标位置存在不完整的数据文件，请先检查：" + str(data))
    destination.parent.mkdir(parents=True, exist_ok=True)
    pending.write_text(json.dumps({"owner": "elaina.weight-export.v1", "model": record["model"]}), encoding="utf-8")
    receipt = destination.with_name(destination.name + ".json")
    receipt.write_text(json.dumps(record, indent=2), encoding="utf-8")
    try:
        os.replace(staged.with_name(staged.name + ".data"), data)
        os.replace(staged, destination)
    except BaseException:
        if not destination.exists():
            data.unlink(missing_ok=True)
            receipt.unlink(missing_ok=True)
        raise
    finally:
        if destination.exists() or not data.exists():
            pending.unlink(missing_ok=True)


def convert(engine, identity):
    engine = engine.resolve()
    source = model_source(engine, identity)
    runtime = engine / "onnx-runtime"
    destination = runtime / "models" / (identity + ".onnx")
    if not destination.resolve().is_relative_to(runtime.resolve()):
        raise ValueError("导出目标超出语音运行目录")
    with export_lock(runtime):
        if destination.exists():
            raise FileExistsError("该权重已经导出，无需重复转换")
        if shutil.disk_usage(runtime).free < source.stat().st_size * 6 + 1024**3:
            raise RuntimeError("磁盘空间不足，请至少预留权重大小的 6 倍再加 1 GB")
        work = runtime / ".export-work"
        work.mkdir(exist_ok=True)
        # A process-killed export cannot hold the OS lock. Reclaim its owned staging.
        for old in work.glob("export-*"):
            if old.is_dir() and (old / ".elaina-export").is_file():
                shutil.rmtree(old)
        with tempfile.TemporaryDirectory(prefix="export-", dir=work) as temp:
            stage = Path(temp)
            (stage / ".elaina-export").touch()
            progress("preparing", "正在准备权重和配置")
            staged_source = stage / source.name
            shutil.copyfile(source, staged_source)
            for name in ("config.json", "style_vectors.npy"):
                shutil.copyfile(source.parent / name, stage / name)
            for key in ("HF_HUB_OFFLINE", "TRANSFORMERS_OFFLINE", "HF_HUB_DISABLE_TELEMETRY"):
                os.environ[key] = "1"
            os.environ["DISABLE_PYOPENJTALK_WORKER"] = "true"
            os.environ["OMP_NUM_THREADS"] = "2"
            os.environ["MKL_NUM_THREADS"] = "2"
            sys.path.insert(0, str(engine))
            os.chdir(engine)
            import numpy as np
            import onnx
            import onnxruntime as ort
            import torch
            import runpy
            import onnxsim
            torch.set_num_threads(2)
            original_export = torch.onnx.export
            original_simplify = onnxsim.simplify
            def simplify(*args, **kwargs):
                progress("optimizing", "正在优化计算图，此阶段可能需要十多分钟")
                return original_simplify(*args, **kwargs)
            captured = {}
            def capture(model, args, *positional, **kwargs):
                for name, value in zip(kwargs["input_names"], args):
                    captured[name] = value.detach().cpu().numpy() if isinstance(value, torch.Tensor) else np.asarray(value)
                return original_export(model, args, *positional, **kwargs)
            progress("exporting", "正在导出 ONNX，可能需要数分钟")
            original_argv = sys.argv
            try:
                torch.onnx.export = capture
                onnxsim.simplify = simplify
                sys.argv = [str(engine / "convert_onnx.py"), "--model", str(staged_source)]
                runpy.run_path(str(engine / "convert_onnx.py"), run_name="__main__")
            finally:
                torch.onnx.export = original_export
                onnxsim.simplify = original_simplify
                sys.argv = original_argv
            graph = staged_source.with_suffix(".onnx")
            progress("validating", "正在校验计算图并测试语音输出")
            onnx.checker.check_model(str(graph))
            options = ort.SessionOptions(); options.intra_op_num_threads = 2
            session = ort.InferenceSession(str(graph), sess_options=options, providers=["CPUExecutionProvider"])
            samples = session.run(None, {entry.name: captured[entry.name] for entry in session.get_inputs()})[0]
            if samples.size < 100 or not np.isfinite(samples).all() or np.max(np.abs(samples)) == 0:
                raise RuntimeError("导出模型未能生成有效的语音数据")
            del session
            from prepare_assets import externalize, digest
            bundle = stage / "prepared" / graph.name
            externalize(graph, bundle)
            onnx.checker.check_model(str(bundle))
            record = {"schema": 1, "model": identity, "source_sha256": digest(staged_source),
                      "precision": "float32", "validation": "onnx-checker-and-cpu-synthesis",
                      "samples": int(samples.size)}
            progress("publishing", "校验通过，正在登记新权重")
            publish(bundle, destination, record)
            progress("finished", "转换完成，权重已可使用")
            return record


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--engine-root", type=Path, required=True)
    parser.add_argument("--model", required=True)
    args = parser.parse_args()
    try:
        join_export_job()
        convert(args.engine_root, args.model)
    except Exception as error:
        progress("failed", str(error))
        raise


if __name__ == "__main__":
    main()
