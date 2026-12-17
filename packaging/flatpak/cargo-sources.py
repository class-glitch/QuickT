#!/usr/bin/env python3
"""Write flatpak-builder sources for every crates.io package in Cargo.lock (offline build).

Equivalent to flatpak-builder-tools' flatpak-cargo-generator.py for registry-only lockfiles,
using only the standard library. Usage: cargo-sources.py Cargo.lock cargo-sources.json
"""
import json
import sys
import tomllib

CRATES_IO = "registry+https://github.com/rust-lang/crates.io-index"


def main(lock_path, out_path):
    with open(lock_path, "rb") as f:
        lock = tomllib.load(f)
    sources = []
    for pkg in lock["package"]:
        if "source" not in pkg:
            continue  # the workspace crate itself
        if pkg["source"] != CRATES_IO:
            sys.exit(f"unsupported source for {pkg['name']}: {pkg['source']}")
        name, version, checksum = pkg["name"], pkg["version"], pkg["checksum"]
        dest = f"cargo/vendor/{name}-{version}"
        sources.append({
            "type": "archive",
            "archive-type": "tar-gzip",
            "url": f"https://static.crates.io/crates/{name}/{name}-{version}.crate",
            "sha256": checksum,
            "dest": dest,
        })
        sources.append({
            "type": "inline",
            "contents": json.dumps({"package": checksum, "files": {}}),
            "dest": dest,
            "dest-filename": ".cargo-checksum.json",
        })
    sources.append({
        "type": "inline",
        "contents": '[source.vendored-sources]\ndirectory = "cargo/vendor"\n\n'
                    '[source.crates-io]\nreplace-with = "vendored-sources"\n',
        "dest": "cargo",
        "dest-filename": "config.toml",
    })
    with open(out_path, "w", encoding="utf-8") as f:
        json.dump(sources, f, indent=2)
        f.write("\n")
    print(f"{len(sources) // 2} crates written to {out_path}")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(sys.argv[1], sys.argv[2])
