"""Select the trained frontend without changing legacy graph vocabulary IDs."""
import json
from pathlib import Path

_jtalk = None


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
        user = engine / "dict_data/user.dic"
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
