#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Compile vi. Optionally reproduce the historical catalogue failure and propagate rustc status."""
import argparse
from pathlib import Path
import subprocess as sp
import sys
import tomllib

sys.path.insert(0, str(Path(__file__).resolve().parent))
import assemble as a

CASES = ("vi_memoire",)


def build(args):
    root = args.output.resolve(strict=True)
    state = a.inputs(args)
    if args.reference:
        a.require(not (root / a.RECEIPT).exists(), "unexpected overlay")
        a.require(a.source_identity(root) == state[0]["assembled_inputs"], "reference inputs")
        a.load_exporters(root).verify(root / "components")
    else:
        a.verify(root, state)
    out = root / "novaOS/build/host06"
    if args.catalogue:
        package = tomllib.loads((root / "components/Cargo.toml").read_text())["package"]
        result = sp.run(["rustup", "run", "stable", "rustc", "--edition", "2024", "-O",
                         "--test", "--target", args.catalogue + "-apple-darwin",
                         "tests/documentation_catalogue.rs", "-o", out / (args.catalogue + "-catalogue")],
                        cwd=root / "novaOS", env=dict(a.ENV, CARGO_PKG_VERSION=package["version"]))
        raise SystemExit(result.returncode)
    out.mkdir(parents=True)
    for arch in ("aarch64", "x86_64"):
        for name in CASES:
            dest = out / (arch + "-" + Path(name).name)
            sp.run(["rustup", "run", "stable", "rustc", "--edition", "2024", "-O",
                    "--test", "--target", arch + "-apple-darwin",
                    "--emit=link,dep-info=" + str(dest) + ".d",
                    "tests/" + name + ".rs", "-o", dest], cwd=root / "novaOS", env=a.ENV, check=True)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("output", type=Path)
    cli.add_argument("--os", type=Path, required=True)
    cli.add_argument("--shell", type=Path, default=a.ROOT)
    cli.add_argument("--reference", action="store_true")
    cli.add_argument("--catalogue", choices=("aarch64", "x86_64"))
    build(cli.parse_args())
