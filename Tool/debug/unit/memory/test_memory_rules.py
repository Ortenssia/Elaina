from Service.memory.rules import classify_intimacy_level, clamp_intimacy_score, sanitize_memory_key


def test_classify_intimacy_level_boundaries():
    assert classify_intimacy_level(-10) == "polite_cold"
    assert classify_intimacy_level(15) == "polite_cold"
    assert classify_intimacy_level(16) == "normal"
    assert classify_intimacy_level(50) == "normal"
    assert classify_intimacy_level(51) == "friendly"
    assert classify_intimacy_level(85) == "friendly"
    assert classify_intimacy_level(86) == "cherished"
    assert classify_intimacy_level(1000) == "cherished"


def test_clamp_intimacy_score_limits_range():
    assert clamp_intimacy_score(-1) == 0.0
    assert clamp_intimacy_score(42) == 42.0
    assert clamp_intimacy_score(101) == 100.0


def test_sanitize_memory_key_keeps_snake_case_only():
    assert sanitize_memory_key("Favorite Drink") == "favorite_drink"
    assert sanitize_memory_key("user-major!") == "user_major"
    assert sanitize_memory_key("中文 key") == "_key"
