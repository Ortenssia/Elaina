"""Select the trained frontend without changing legacy graph vocabulary IDs."""
import json
from pathlib import Path

_jtalk = None
_user_dictionaries = {}


def prepare_user_dictionary(engine):
    """Compile immutable content versions; never replace another process's mmap."""
    import hashlib
    import sys
    from importlib.metadata import version
    from filelock import FileLock
    from style_bert_vits2.nlp.japanese import user_dict, pyopenjtalk_worker

    engine = Path(engine).resolve()
    if engine in _user_dictionaries:
        return _user_dictionaries[engine]
    default = engine / "dict_data/default.csv"
    source = engine / "dict_data/user_dict.json"
    if not default.is_file():
        raise RuntimeError("Default pronunciation dictionary is missing")
    digest = hashlib.sha256(default.read_bytes())
    digest.update(source.read_bytes() if source.is_file() else b"{}")
    digest.update((version("pyopenjtalk-plus") + sys.platform).encode())
    base = engine / "onnx-runtime/dictionary/sys.dic"
    if base.is_file():
        stat = base.stat()
        digest.update(f"{stat.st_size}:{stat.st_mtime_ns}".encode())
    destination = engine / "onnx-runtime/user-dictionaries" / (digest.hexdigest() + ".dic")
    destination.parent.mkdir(parents=True, exist_ok=True)
    with FileLock(str(destination) + ".lock", timeout=30):
        if not destination.is_file():
            user_dict.update_dict(default_dict_path=default, user_dict_path=source,
                                  compiled_dict_path=destination)
        else:
            pyopenjtalk_worker.update_global_jtalk_with_user_dict(str(destination))
    _user_dictionaries[engine] = destination
    return destination


def is_rp(config):
    data = json.loads(Path(config).read_text(encoding="utf-8"))
    tones = data.get("model", {}).get("n_tones")
    blank = data.get("data", {}).get("blank_tone_id")
    if tones == 3 or blank == 2:
        if tones != 3 or blank != 2:
            raise ValueError("Inconsistent RP tone/blank configuration")
        return True
    return False


def model_factory(graph, config, styles, **kwargs):
    if is_rp(config):
        from style_bert_vits2_rp.tts_model import TTSModel
    else:
        from style_bert_vits2.tts_model import TTSModel
    return TTSModel(graph, config, styles, **kwargs)


def prepare_dictionary(engine):
    global _jtalk
    import pyopenjtalk
    from style_bert_vits2_rp.nlp.japanese import pyopenjtalk_worker

    if _jtalk is None:
        dictionary = engine / "rp-runtime/dictionary"
        if not (dictionary / "sys.dic").is_file():
            raise RuntimeError("The RP training dictionary is missing")
        user = prepare_user_dictionary(engine)
        _jtalk = pyopenjtalk.OpenJTalk(dn_mecab=str(dictionary).encode("utf-8"),
            userdic=str(user).encode("utf-8") if user.is_file() else b"")
        # The legacy worker retains its own original dictionary instance.
        def run_frontend(text, jtalk=None):
            return pyopenjtalk.run_frontend(text, jtalk=jtalk if jtalk is not None else _jtalk)
        def make_label(features, jtalk=None):
            return pyopenjtalk.make_label(features, jtalk=jtalk if jtalk is not None else _jtalk)
        pyopenjtalk_worker.run_frontend = run_frontend
        pyopenjtalk_worker.make_label = make_label


def prepare_frontend(engine, bert_session):
    from style_bert_vits2_rp.constants import Languages
    from style_bert_vits2_rp.nlp import bert_models, onnx_bert_models

    prepare_dictionary(engine)
    tokenizer = str(engine / "bert/deberta-v2-large-japanese-char-wwm")
    bert_models.load_tokenizer(Languages.JP, tokenizer)
    onnx_bert_models.load_tokenizer(Languages.JP, tokenizer)
    cache = getattr(onnx_bert_models, "__loaded_models", None)
    if not isinstance(cache, dict):
        raise RuntimeError("RP BERT cache contract changed")
    cache[Languages.JP] = bert_session


def default_identity(engine, catalog, override=None):
    from runtime_mode import read_settings
    identity = override or read_settings(engine).get("default_model")
    if identity is None:
        return catalog[0][0]
    if identity not in {entry[0] for entry in catalog}:
        raise ValueError(f"Configured default ONNX model is unavailable: {identity}")
    return identity
