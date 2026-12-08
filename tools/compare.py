#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Compare successive cold builds made at the exact same absolute path."""
import argparse
import json
import os
from pathlib import Path
import runpy
import subprocess as sp
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import assemble as a


def equal(left, right):
    x = left.read_bytes()
    a.require(x == right.read_bytes(), str(right))
    return a.digest(x)


def dependencies(left, right, base):
    equal(left, right)
    files = right.read_text().splitlines()[0].split()[1:]
    return sorted({Path(os.path.normpath(base / f)).relative_to(base.parent).as_posix() for f in files})


def compare(args):
    old, new = args.before.resolve(), args.after.resolve()
    state = a.inputs(args)
    lock, inventory = state[:2]
    a.verify(new, state)
    a.require(not (old / a.RECEIPT).exists(), "unexpected reference overlay")
    equal(old / a.SYSTEM, new / a.SYSTEM)
    rows = a.inputs_tree(new)
    a.require(rows == a.inputs_tree(old), "different assembly")
    # Use the already byte-verified comparator from the base integrator.
    module = runpy.run_path(str(new / "components/raccordement/novakernel/compare.py"))
    ordinary = module["compare"](old, new, new)["targets"]
    prior = a.read(new / "components/raccordement/novadrivers/comparison.json")["ordinary"]
    result = {}
    for isa, record in ordinary.items():
        arch = isa.split("-unknown")[0]
        deps = {}
        for program in ("nsh", "vi", "libnova_cli"):
            rel = Path("novaOS/target", isa, "release/build")
            recipe, = (new / rel).glob("novaos-*/out/service-target/" + isa + "/release/" + program + ".d")
            deps[program] = dependencies(old / recipe.relative_to(new), recipe, new / "novaOS")
        # Cargo records the shared library in every command's dep-info.
        cli = recipe.parent
        shared = {}
        for path in sorted(cli.glob("*.d")):
            files = dependencies(old / path.relative_to(new), path, new / "novaOS")
            shared[path.stem] = sorted(n for n in files if n.startswith("components/libraries/"))
        library = cli / "libnova_cli.rlib"
        lib_hash = equal(old / library.relative_to(new), library)
        host = Path("novaOS/build/host06", arch + "-vi_memoire")
        deps["vi_memoire"] = dependencies((old / host).with_suffix(".d"),
                                         (new / host).with_suffix(".d"), new / "novaOS")
        hashes = record["sha256"]
        a.require(hashes["nsh.elf"] == hashes["shell.elf"] != hashes["vi.elf"], "ELF roles")
        for group in deps.values():
            a.require(set(group) <= rows.keys(), "dependency outside verified inputs")
        previous = prior[isa]["sha256"]
        delta = sorted(n for n in hashes.keys() | previous.keys() if hashes.get(n) != previous.get(n))
        used = sorted(set().union(*deps.values()) & inventory.keys())
        inactive = {"components/shell/" + n + ".rs" for n in (
            "bail_client_lab", "exec_reference_lab", "exec_threads_lab", "redirect_lab",
            "selection_vfs_lab", "session_auth_lab", "transactions_probe", "stream_display")}
        a.require(state[2].keys() - set(used) == inactive, "unexpected profile coverage")
        result[isa] = dict(machine=record["machine"], products=hashes, differences_vs_05B=delta,
                           nova_cli_rlib=lib_hash, shared_readers=shared,
                           vi_memoire_darwin=equal(old / host, new / host), dependencies=deps,
                           direct_and_transitive={n: rows[n] for n in sorted(set().union(*deps.values()))},
                           imports_observed=used, imports_not_observed=sorted(state[2].keys() - set(used)))
    versions = {tool: sp.check_output([*command], env=a.ENV, text=True).strip() for tool, command in (
        ("rustc", ["rustup", "run", "stable", "rustc", "-Vv"]),
        ("cargo", ["rustup", "run", "stable", "cargo", "-V"]),
        ("git", ["git", "--version"]), ("make", ["make", "--version"]),
        ("clang_registry", ["/usr/bin/clang", "--version"]))}
    # Avoid recording local install paths.
    versions["clang_registry"] = versions["clang_registry"].splitlines()[0]
    return dict(base=lock["revision"], projection=lock["projection"], inputs=lock["assembled_inputs"],
                system_receipt=lock["receipt_sha256"], overlay_receipt=a.digest((new / a.RECEIPT).read_bytes()),
                versions=versions, targets=result)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("before", type=Path)
    cli.add_argument("after", type=Path)
    cli.add_argument("--os", type=Path, required=True)
    cli.add_argument("--shell", type=Path, default=a.ROOT)
    print(json.dumps(compare(cli.parse_args()), indent=2, sort_keys=True))
