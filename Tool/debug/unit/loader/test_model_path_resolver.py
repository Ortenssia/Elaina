# -*- coding: utf-8 -*-
from __future__ import annotations

from types import SimpleNamespace

from Loader.model_path_resolver import ModelPathResolver


def _runtime_with_skin(skin: str):
    companion = SimpleNamespace(skin=skin)
    config = SimpleNamespace(companion=companion)
    return SimpleNamespace(config=config)


def test_resolve_configured_skin_relative_to_elaina(tmp_path):
    model_path = tmp_path / "Characters" / "Elaina" / "skins" / "hat" / "model.model3.json"
    model_path.parent.mkdir(parents=True)
    model_path.write_text("{}", encoding="utf-8")

    resolver = ModelPathResolver(tmp_path)

    assert resolver.resolve(_runtime_with_skin("skins/hat/model.model3.json")) == model_path


def test_resolve_legacy_skin_filename_by_searching_elaina_tree(tmp_path):
    model_path = tmp_path / "Characters" / "Elaina" / "Clothing" / "academy" / "seethrough_00001.psd"
    model_path.parent.mkdir(parents=True)
    model_path.write_text("psd", encoding="utf-8")

    resolver = ModelPathResolver(tmp_path)

    assert resolver.resolve(_runtime_with_skin("seethrough_00001.psd")) == model_path


def test_resolve_skin_directory_to_renderable_psd(tmp_path):
    model_path = tmp_path / "Characters" / "Elaina" / "Clothing" / "学院私服" / "学院私服.psd"
    depth_path = tmp_path / "Characters" / "Elaina" / "Clothing" / "学院私服" / "学院私服_depth.psd"
    model_path.parent.mkdir(parents=True)
    depth_path.write_text("depth", encoding="utf-8")
    model_path.write_text("psd", encoding="utf-8")

    resolver = ModelPathResolver(tmp_path)

    assert resolver.resolve(_runtime_with_skin("Clothing/学院私服")) == model_path


def test_fallback_ignores_fixing_and_depth_psds(tmp_path):
    fixing_path = tmp_path / "Characters" / "Elaina" / "Clothing" / "Fixing" / "seethrough_00001.psd"
    depth_path = tmp_path / "Characters" / "Elaina" / "Clothing" / "学院私服" / "学院私服_depth.psd"
    model_path = tmp_path / "Characters" / "Elaina" / "Clothing" / "学院私服" / "学院私服.psd"
    fixing_path.parent.mkdir(parents=True)
    model_path.parent.mkdir(parents=True)
    fixing_path.write_text("old", encoding="utf-8")
    depth_path.write_text("depth", encoding="utf-8")
    model_path.write_text("psd", encoding="utf-8")

    resolver = ModelPathResolver(tmp_path)

    assert resolver.resolve() == model_path


def test_resolve_falls_back_to_haru_when_no_elaina_model_exists(tmp_path):
    haru_path = tmp_path / "Characters" / "Haru" / "Haru.model3.json"
    haru_path.parent.mkdir(parents=True)
    haru_path.write_text("{}", encoding="utf-8")

    resolver = ModelPathResolver(tmp_path)

    assert resolver.resolve() == haru_path
