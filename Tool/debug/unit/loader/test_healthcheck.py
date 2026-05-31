from Loader.healthcheck import healthcheck


def test_healthcheck() -> None:
    result = healthcheck()
    assert result["status"] in ("ok", "degraded")
    assert "root_dir" in result
    assert "checks" in result
    assert "config_exists" in result["checks"]
