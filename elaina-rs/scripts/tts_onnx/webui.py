"""Official synthesis UI backed by the same resident ONNX runtime as the API."""
from pathlib import Path


def mount_webui(app, voice, lock, default_model):
    import gradio as gr
    from gradio_tabs import inference
    from model_catalog import refresh_catalog
    from rp_adapter import is_rp, model_factory
    from style_bert_vits2.tts_model import TTSModelHolder
    from style_bert_vits2_rp.nlp.japanese.normalizer import normalize_text as rp_normalize
    from style_bert_vits2_rp.nlp.japanese.g2p_utils import g2kata_tone as rp_tones

    class ModelView:
        def __init__(self, identity, model):
            self.identity, self.model = identity, model

        def __getattr__(self, name):
            return getattr(self.model, name)

        def infer(self, **kwargs):
            if kwargs.pop("null_model_params", None):
                raise ValueError("Export merged weights before using null models with ONNX")
            kwargs.pop("force_reload_model", None)
            if kwargs.get("language", "JP") != "JP":
                raise ValueError("This voice supports Japanese only")
            with lock:
                return voice.infer(self.identity, **kwargs)

    class Holder(TTSModelHolder):
        def __init__(self):
            self.root_dir = voice.engine / "model_assets"
            self.current_model = None
            self.refresh()

        def refresh(self):
            catalog = []
            refresh_catalog(catalog, voice.engine, voice.providers, model_factory)
            catalog.sort(key=lambda entry: entry[0] != default_model)
            self.model_names, self.model_files_dict, self.identities = [], {}, {}
            for identity, model in catalog:
                family = identity.split("/")[0]
                if family not in self.model_files_dict:
                    self.model_names.append(family)
                    self.model_files_dict[family] = []
                self.model_files_dict[family].append(model.model_path)
                self.identities[str(model.model_path)] = identity

        def get_model(self, model_name, model_path_str):
            if Path(model_path_str) not in self.model_files_dict.get(model_name, []):
                raise ValueError("Choose an installed ONNX model")
            identity = self.identities[model_path_str]
            with lock:
                self.current_model = ModelView(identity, voice.load(identity))
            return self.current_model

        def get_model_for_gradio(self, model_name, model_path_str):
            model = self.get_model(model_name, model_path_str)
            styles, speakers = list(model.style2id), list(model.spk2id)
            return (gr.Dropdown(choices=styles, value=styles[0]),
                    gr.Button(interactive=True, value="音声合成"),
                    gr.Dropdown(choices=speakers, value=speakers[0]))

    holder = Holder()
    legacy_normalize, legacy_tones = inference.normalize_text, inference.g2kata_tone

    def use_rp():
        return holder.current_model is not None and is_rp(holder.current_model.config_path)

    inference.normalize_text = lambda text: (rp_normalize if use_rp() else legacy_normalize)(text)
    inference.g2kata_tone = lambda text: (rp_tones if use_rp() else legacy_tones)(text)
    inference.languages = ["JP"]
    inference.examples = [row for row in inference.examples if row[1] == "JP"]
    inference.GRADIO_THEME = gr.themes.Default()
    inference.initial_md = "# Elaina 音声合成\nモデルを選んでロードし、日本語の文章を入力してください。"
    ui = inference.create_inference_app(holder)
    for component in ui.blocks.values():
        if getattr(component, "label", None) == "ヌルモデル":
            component.visible = False
    app.state.webui_holder = holder
    return gr.mount_gradio_app(app, ui.queue(), path="/ui", show_error=True)
