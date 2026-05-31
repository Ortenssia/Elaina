from Service.dialogue.bilingual_parser import BilingualStreamParser, parse_bilingual


def test_parse_bilingual_tagged_reply():
    reply = parse_bilingual("【JA】\nこんにちは。\n【ZH】\n你好。")

    assert reply.ja_text == "こんにちは。"
    assert reply.zh_text == "你好。"


def test_parse_bilingual_chinese_only_does_not_feed_tts():
    reply = parse_bilingual("这是一句只有中文的回复。")

    assert reply.ja_text == ""
    assert reply.zh_text == "这是一句只有中文的回复。"


def test_stream_parser_emits_zh_tokens_and_ja_sentence():
    parser = BilingualStreamParser()

    events = []
    events.extend(parser.add_chunk("【JA】こんにちは。"))
    events.extend(parser.add_chunk("【ZH】你好"))
    events.extend(parser.finalize())

    assert {"type": "ja_sentence", "text": "こんにちは。"} in events
    assert "".join(event["text"] for event in events if event["type"] == "zh_token") == "你好"
