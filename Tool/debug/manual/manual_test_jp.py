import sys
sys.path.insert(0, "F:/Elaina/Voice/Engines/GPT-SoVITS/GPT_SoVITS")
from sudachipy import Dictionary, SplitMode
tokenizer = Dictionary().create()
for text in ["こんにちは", "イレイナ", "今日はいい天気"]:
    print("TEXT:", text)
    for m in tokenizer.tokenize(text, SplitMode.C):
        print(" ", m.surface(), "->", m.reading_form())
