#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Check a reviewed release against local NovaOS objects. No fetch, build or execution of the payload."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess as sp
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
import assemble as a


def verify(source):
    check = a.require
    root, here = a.ROOT, a.META
    manifest = here / "SHA256SUMS"
    expected = {}
    for line in manifest.read_text().splitlines():
        digest, name = line.split("  ", 1)
        check(name not in expected, name)
        expected[name] = digest
    tracked = {}
    for row in a.git(root, "ls-tree", "-rz", "HEAD").split(b"\0"):
        if row:
            spec, path = row.decode().split("\t", 1)
            tracked[path] = spec.split()
    check(set(expected) == tracked.keys() - {"migration/SHA256SUMS"}, "manifest coverage")
    for name, (mode, kind, oid) in tracked.items():
        data, actual = a.safe(root, name)
        check(kind == "blob" and mode == actual and a.git(root, "cat-file", "blob", oid) == data, name)
        if name in expected:
            check(a.digest(data) == expected[name], name)
    lock, inv, imports, _, _ = a.inputs(argparse.Namespace(os=source, shell=root))
    check(len(inv) == 41 and len(imports) == 40, "scope")
    check({n for n in tracked if n.startswith(("components/", "novaOS/"))} == inv.keys(), "ownership")
    for name, row in inv.items():
        data, mode = a.safe(root, name)
        check(mode == row["mode"] and a.digest(data) == row["sha256"], name)
    check(a.read(here / "system-receipt.json", lock["receipt_sha256"]) == lock["assembly"], "system")
    for path, digest in lock["locks"].items():
        check(a.digest(a.git(source, "show", lock["revision"] + ":" + path)) == digest, path)
    sp.run([sys.executable, "-IB", here / "verify_history.py", source], check=True)

    def proof(name):
        return a.read(here / "evidence" / (name + ".json"))

    c, origin, graph = proof("comparison"), proof("origin"), proof("ownership")
    check(c["projection"] == origin["projection"] == lock["projection"], "projection")
    check(c["base"] == origin["base"] == lock["revision"], "base")
    check(c["inputs"] == origin["inputs"] == lock["assembled_inputs"], "paired inputs")
    check(origin["missing"] == sorted(inv[n]["blob"] for n in imports), "omissions")
    check(proof("overlay") == a.receipts(lock)[1], "overlay")
    check(c["overlay_receipt"] == a.digest((here / "evidence/overlay.json").read_bytes()), "receipt")
    check(graph["files"].keys() == inv.keys(), "matrix")
    recovery = proof("conservation")
    check(recovery["replay_mapping"] == lock["mapping_sha256"] and recovery["fsck"]["exit"] == 0,
          "restoration record")
    path = "components/raccordement/novadrivers/comparison.json"
    baseline = json.loads(a.git(source, "show", lock["revision"] + ":" + path))["ordinary"]
    counts = {"aarch64-unknown-none-softfloat": 55, "x86_64-unknown-none": 57}
    check(c["targets"].keys() == counts.keys(), "architectures")
    for isa, count in counts.items():
        row = c["targets"][isa]
        check(len(row["products"]) == count and row["products"] == baseline[isa]["sha256"], isa)
        check(row["differences_vs_05B"] == [] and len(row["imports_observed"]) == 32, "coverage")
        check(len(row["vi_memoire_darwin"]) == len(row["nova_cli_rlib"]) == 64, "extra products")
        for n in imports:
            readers = sorted(k for k, paths in row["dependencies"].items() if n in paths)
            check(graph["files"][n]["observed"][isa] == readers, n)
            check(bool(readers) == (n in row["imports_observed"]), n)
    neg = proof("negative")
    check(len(neg) == len({x["case"] for x in neg}) == 34, "fault coverage")
    check(sum(x["expected"] != "accept" for x in neg) == 31, "refusals")
    check({x["case"] for x in neg if x["invoked_make"]} == {"valid gate", "restored gate"}, "make")
    for label in ("ref", "final"):
        raw = (here / "evidence" / ("abi-" + label + ".txt")).read_text()
        check("48 sélecteurs" in raw and "Ran 9 tests" in raw and "Ran 5 tests" in raw
              and raw.count("\nOK\n") == 2, "ABI")
    failed = proof("catalogue")
    check(failed["stderr"].count("error[E0061]") == 3, "catalogue diagnostic")
    digest = hashlib.sha256(failed["stderr"].encode()).hexdigest()
    check(len(failed["runs"]) == 4 and all(r["exit"] == 1 and r["sha256"] == digest
                                         for r in failed["runs"]), "historical failure")
    print(len(expected), "hashes, 40 imports and one notice, 116 product pairs recorded")
    print("Historical documentation_catalogue compile failure retained. No runtime qualification.")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("source", type=Path)
    verify(cli.parse_args().source.resolve(strict=True))
