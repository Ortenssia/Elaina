import pytest

from Service.dialogue.json_parser import extract_json_object_text, parse_json_object_response


def test_parse_json_object_response_accepts_plain_json():
    assert parse_json_object_response('{"ok": true}') == {"ok": True}


def test_parse_json_object_response_accepts_fenced_json():
    response = """```json
{"keywords": "灰之魔女", "lore": "伊蕾娜"}
```"""

    assert parse_json_object_response(response) == {
        "keywords": "灰之魔女",
        "lore": "伊蕾娜",
    }


def test_extract_json_object_text_handles_unlabeled_fence():
    assert extract_json_object_text('```\n{"ok": true}\n```') == '{"ok": true}'


def test_parse_json_object_response_rejects_non_object_json():
    with pytest.raises(ValueError):
        parse_json_object_response("[1, 2, 3]")
