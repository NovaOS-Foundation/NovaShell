#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Compare four failed compilations. Exit zero means identical failures only."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess as sp
import sys
import tomllib

HERE = Path(__file__).resolve().parent
ORIGIN = "bcc84c7ea1916a2e56d7a6428666500e7f458b2b"


def compare(args):
    saved = None
    rows = []
    for side, root in (("base", args.before), ("projection", args.after)):
        version = tomllib.loads((root / "components/Cargo.toml").read_text())["package"]["version"]
        if version != "0.20.0":
            raise ValueError("package version")
        for arch in ("aarch64", "x86_64"):
            cmd = [sys.executable, "-IB", HERE / "host.py", root, "--os", args.os, "--catalogue", arch]
            if side == "base":
                cmd.append("--reference")
            proc = sp.run(cmd, capture_output=True)
            data = proc.stderr
            if (proc.returncode != 1 or proc.stdout or data.count(b"error[E0061]") != 3
                    or any(("tests/documentation_catalogue.rs:" + loc).encode() not in data
                           for loc in ("126:28", "130:17", "134:17"))
                    or (saved is not None and data != saved)):
                raise ValueError("different catalogue result")
            saved = data
            rows.append(dict(side=side, target=arch + "-apple-darwin", exit=proc.returncode,
                             CARGO_PKG_VERSION=version, sha256=hashlib.sha256(data).hexdigest()))
    return dict(status="historical compile failure; tests not run", origin=ORIGIN, runs=rows,
                normalization="none", stderr=saved.decode())


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("before", type=Path)
    cli.add_argument("after", type=Path)
    cli.add_argument("--os", type=Path, required=True)
    print(json.dumps(compare(cli.parse_args()), indent=2, sort_keys=True))
