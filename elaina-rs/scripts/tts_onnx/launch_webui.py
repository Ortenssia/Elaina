"""Host the existing official UI with separate legacy and RP model frontends."""
import argparse
import os
import sys
from pathlib import Path


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--engine-root", type=Path, required=True)
    p.add_argument("--ui-root", type=Path, required=True)
    p.add_argument("--cache", type=Path, required=True)
    p.add_argument("--port", type=int, default=7860)
    a = p.parse_args()
    engine, ui = a.engine_root.resolve(), a.ui_root.resolve()
    os.chdir(ui)
    sys.path[:0] = [str(ui), str(engine)]
    os.environ.update(PYTHONDONTWRITEBYTECODE="1", GRADIO_ANALYTICS_ENABLED="False",
                      GRADIO_TEMP_DIR=str(a.cache.resolve()), DISABLE_PYOPENJTALK_WORKER="true")
    import torch
    from rp_adapter import is_rp, prepare_dictionary
    from style_bert_vits2 import tts_model as legacy
    from style_bert_vits2.constants import Languages
    from style_bert_vits2.nlp import bert_models
    from style_bert_vits2_rp.tts_model import TTSModel as RPModel
    from style_bert_vits2_rp.nlp import bert_models as rp_bert
    from style_bert_vits2.utils import torch_device_to_onnx_providers
    from gradio_tabs import inference

    torch.set_num_threads(8)
    bert_path = str(engine / "bert/deberta-v2-large-japanese-char-wwm")
    shared = bert_models.load_model(Languages.JP, bert_path, device_map="cuda")
    bert_models.load_tokenizer(Languages.JP, bert_path)
    getattr(rp_bert, "__loaded_models")[Languages.JP] = shared
    getattr(rp_bert, "__model_dtypes")[Languages.JP] = torch.float32
    rp_bert.load_tokenizer(Languages.JP, bert_path)
    prepare_dictionary(engine)
    original = legacy.TTSModel

    def select_model(*args, **kwargs):
        config = kwargs.get("config_path", args[1] if len(args) > 1 else None)
        selected = RPModel if is_rp(config) else original
        return selected(*args, **kwargs)

    # Only this UI process replaces the holder's factory. Each class keeps its
    # own phone vocabulary, dictionary and inference implementation.
    legacy.TTSModel = select_model
    holder = legacy.TTSModelHolder(engine / "model_assets", "cuda",
        torch_device_to_onnx_providers("cuda"), ignore_onnx=True)
    from style_bert_vits2_rp.nlp.japanese.normalizer import normalize_text as rp_normalize
    from style_bert_vits2_rp.nlp.japanese.g2p_utils import g2kata_tone as rp_tones
    legacy_normalize, legacy_tones = inference.normalize_text, inference.g2kata_tone
    inference.normalize_text = lambda text: (
        rp_normalize if isinstance(holder.current_model, RPModel) else legacy_normalize)(text)
    inference.g2kata_tone = lambda text: (
        rp_tones if isinstance(holder.current_model, RPModel) else legacy_tones)(text)
    if not holder.model_names:
        raise RuntimeError("No installed model bundle")
    print(f"Available models: {holder.model_names}", flush=True)
    inference.create_inference_app(holder).launch(server_name="127.0.0.1",
        server_port=a.port, inbrowser=False, share=False, show_error=True)


if __name__ == "__main__":
    main()
