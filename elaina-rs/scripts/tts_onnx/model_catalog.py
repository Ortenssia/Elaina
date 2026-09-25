"""Append newly committed exports without renumbering existing HTTP model IDs."""


def refresh_catalog(catalog, engine, providers, model_factory):
    graph_root = engine / "onnx-runtime/models"
    known = {identity for identity, _ in catalog}
    for graph in sorted(graph_root.glob("*/*.onnx")):
        identity = graph.relative_to(graph_root).with_suffix("").as_posix()
        if identity in known or not graph.with_name(graph.name + ".data").is_file():
            continue
        assets = engine / "model_assets" / graph.parent.name
        if not (assets / "config.json").is_file() or not (assets / "style_vectors.npy").is_file():
            continue
        model = model_factory(graph, assets / "config.json", assets / "style_vectors.npy",
                              device="cuda", onnx_providers=providers)
        catalog.append((identity, model))
        known.add(identity)
    return catalog
