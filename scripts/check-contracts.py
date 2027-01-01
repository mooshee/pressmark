#!/usr/bin/env python3
"""Verify Pressmark release, SQLite, allocator, and discovery route contracts.

Author: Daniel Hallman
"""

from __future__ import annotations

import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def parse_version_tuple(raw: str) -> tuple[int, ...]:
    cleaned = re.sub(r"^[~^=<>!\s]+", "", raw.strip())
    parts = re.findall(r"\d+", cleaned)
    if not parts:
        raise ValueError(f"cannot parse semver from {raw!r}")
    return tuple(int(p) for p in parts[:3])


def main() -> int:
    errors: list[str] = []

    cargo_toml = ROOT / "Cargo.toml"
    data = tomllib.loads(cargo_toml.read_text(encoding="utf-8"))

    # 1. [profile.release] contract
    release = data.get("profile", {}).get("release", {})
    expected_release = {
        "opt-level": 3,
        "lto": "thin",
        "codegen-units": 1,
        "strip": "symbols",
    }
    for key, expected in expected_release.items():
        if release.get(key) != expected:
            errors.append(
                f"Cargo.toml [profile.release].{key} expected {expected!r}, got {release.get(key)!r}"
            )

    # 2. Dev SQLite package opt-levels
    dev_pkg = data.get("profile", {}).get("dev", {}).get("package", {})
    if dev_pkg.get("libsqlite3-sys", {}).get("opt-level") != 3:
        errors.append("Cargo.toml [profile.dev.package.libsqlite3-sys].opt-level must be 3")
    if dev_pkg.get("rusqlite", {}).get("opt-level") != 2:
        errors.append("Cargo.toml [profile.dev.package.rusqlite].opt-level must be 2")

    # 3. rusqlite >= 0.43 with bundled + cache and default-features = false
    rusqlite = data.get("dependencies", {}).get("rusqlite")
    if not isinstance(rusqlite, dict):
        errors.append("Cargo.toml dependencies.rusqlite must be a table")
    else:
        ver_str = rusqlite.get("version", "")
        try:
            ver = parse_version_tuple(ver_str)
            if ver < (0, 43):
                errors.append(f"Cargo.toml rusqlite version must be >= 0.43, got {ver_str!r}")
        except ValueError as exc:
            errors.append(str(exc))
        if rusqlite.get("default-features") is not False:
            errors.append("Cargo.toml rusqlite must set default-features = false")
        features = set(rusqlite.get("features", []))
        for req_feat in ("bundled", "cache"):
            if req_feat not in features:
                errors.append(f"Cargo.toml rusqlite missing required feature {req_feat!r}")

    # 4. Linux glibc libc dependency
    target_deps = (
        data.get("target", {})
        .get('cfg(all(target_os = "linux", target_env = "gnu"))', {})
        .get("dependencies", {})
    )
    if "libc" not in target_deps:
        errors.append(
            "Cargo.toml missing libc dependency under [target.'cfg(all(target_os = \"linux\", target_env = \"gnu\"))'.dependencies]"
        )

    # 5. bound_heap() in src/main.rs before Tokio starts
    main_rs = (ROOT / "src/main.rs").read_text(encoding="utf-8")
    for token in (
        "fn bound_heap()",
        "MALLOC_ARENA_MAX",
        "GLIBC_TUNABLES",
        "libc::mallopt",
        "M_ARENA_MAX",
        "M_MMAP_THRESHOLD",
    ):
        if token not in main_rs:
            errors.append(f"src/main.rs missing required allocator tuning token {token!r}")

    if "#[tokio::main]" in main_rs:
        errors.append("src/main.rs must not use #[tokio::main] so bound_heap() runs before Tokio starts")

    fn_main_match = re.search(r"fn main\(\)[^{]*\{(?P<body>[^}]*)\}", main_rs, re.S)
    if not fn_main_match:
        errors.append("src/main.rs missing synchronous fn main()")
    else:
        body = fn_main_match.group("body")
        bh_pos = body.find("bound_heap()")
        rt_pos = body.find("tokio::runtime::Builder")
        if bh_pos == -1 or rt_pos == -1 or bh_pos > rt_pos:
            errors.append("src/main.rs must call bound_heap() before tokio::runtime::Builder")

    # 6. Discovery and diagnostics routes parity
    server_rs = (ROOT / "src/server.rs").read_text(encoding="utf-8")
    discovery_rs = (ROOT / "src/server_discovery.rs").read_text(encoding="utf-8")
    seo_pages_rs = (ROOT / "src/seo_pages.rs").read_text(encoding="utf-8")
    rate_limit_rs = (ROOT / "src/rate_limit.rs").read_text(encoding="utf-8")

    for route in ('"/llms.txt"', '"/llms-full.txt"', '"/catalog.json"', '"/api/v1/diagnostics"'):
        if route not in server_rs:
            errors.append(f"src/server.rs missing route {route}")
        if route not in rate_limit_rs:
            errors.append(f"src/rate_limit.rs missing rate-limit exemption for {route}")

    if "pub async fn handle_llms_txt()" not in seo_pages_rs:
        errors.append("src/seo_pages.rs missing handle_llms_txt()")
    if "/catalog.json" not in seo_pages_rs:
        errors.append("src/seo_pages.rs /llms.txt should reference /catalog.json")
    if "pub async fn handle_catalog_json(" not in discovery_rs:
        errors.append("src/server_discovery.rs missing handle_catalog_json()")
    if "DocumentType::all()" not in discovery_rs:
        errors.append("src/server_discovery.rs must derive catalog metadata from DocumentType::all()")
    if "pub async fn handle_diagnostics(" not in discovery_rs:
        errors.append("src/server_discovery.rs missing handle_diagnostics()")
    if "std::env::vars(" in discovery_rs or "std::env::vars_os(" in discovery_rs:
        errors.append("src/server_discovery.rs must never dump environment variables")

    # 7. Source modularity guard (< 1,800 lines per src/*.rs file)
    for rs_file in sorted((ROOT / "src").rglob("*.rs")):
        line_count = len(rs_file.read_text(encoding="utf-8").splitlines())
        if line_count >= 1800:
            errors.append(f"{rs_file.relative_to(ROOT)} has {line_count} lines (must stay < 1800)")

    if errors:
        for err in errors:
            print(f"CONTRACT FAIL: {err}", file=sys.stderr)
        return 1

    print("OK: all Pressmark release, SQLite, allocator, and discovery contracts verified.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
