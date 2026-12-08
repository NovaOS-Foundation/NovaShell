#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Join the paired compiler inputs to reviewed ownership and mixed-reader decisions."""
import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import assemble as a

MIXED = {
    "components/shell/doc_options.rs": ["novaOS/tests/documentation_catalogue.rs"],
    "components/shell/netctl_command.rs": ["novaOS/user/ethernet/client.rs", "novaOS/user/ethernet/config_app.rs"],
    "components/shell/exec_reference_lab.rs": ["novaOS/user/novaauth/autorite_qemu/test_sonde_reference.py"],
    "components/shell/session_auth_lab.rs": ["novaOS/user/novaauth/service/exec_admission_profile.py"],
    "components/vi/main.rs": ["novaOS/tests/novafs_t5/probes.py", "novaOS/tests/novafs_t5/meters.py"],
    "novaOS/tests/vi_memoire.rs": ["novaOS/Makefile"],
}
EXPERIMENTS = {
    "bail_client_lab": "lease probe",
    "exec_reference_lab": "admission replay probe",
    "exec_threads_lab": "admission thread probe",
    "redirect_lab": "private stream handle probe used by session_auth_lab",
    "selection_vfs_lab": "VFS selection probe",
    "session_auth_lab": "authenticated launcher probe",
    "transactions_probe": "transactions-t3-probe, including dependent profiles",
    "stream_display": "support for session_auth_lab, not an eighth probe",
}


def matrix(root):
    inv = a.read(a.META / "inventory.json")
    results = a.read(a.META / "evidence/comparison.json")["targets"]
    owners = {}
    for package in ("novasdk", "novakernel", "novadrivers"):
        for name in a.read(root / ("components/" + package + ".lock.json"))["files"]:
            a.require(name not in owners and name not in inv, name)
            owners[name] = package
    files, shared, dependencies = {}, {}, {}
    for name in inv:
        probes = {isa: sorted(k for k, paths in row["dependencies"].items() if name in paths)
                  for isa, row in results.items()}
        role = "shared MIT notice" if not a.owned(name) else "compiled input"
        special = EXPERIMENTS.get(Path(name).stem)
        if special:
            role = special
        a.require(all(bool(p) == (role == "compiled input") for p in probes.values()), name)
        files[name] = dict(role=role, observed=probes, other_edges=MIXED.get(name, []))
        for reader in MIXED.get(name, []):
            a.safe(root, reader)
    files["components/shell/doc_options.rs"]["mixed_test"] = {
        "status": "historical compile failure E0061, tests not run",
        "origin": "bcc84c7ea1916a2e56d7a6428666500e7f458b2b",
        "proof": "catalogue.json",
    }
    for isa, row in results.items():
        for name, spec in row["direct_and_transitive"].items():
            if name in inv:
                continue
            dependencies[name] = dict(owner=owners.get(name, "NovaOS"), mode=spec[0], sha256=spec[1])
    for path in sorted((root / "components/libraries").glob("*.rs")):
        name = path.relative_to(root).as_posix()
        readers = {isa: sorted(k for k, paths in row["shared_readers"].items() if name in paths)
                   for isa, row in results.items()}
        shared[name] = dict(owner=owners.get(name, "NovaOS"), cargo_closure=readers,
                            sha256=a.digest(a.safe(root, name)[0]))
    a.require(len(shared) == 13 and shared["components/libraries/vi_wire.rs"]["owner"] == "novasdk"
              and sum(v["owner"] == "NovaOS" for v in shared.values()) == 12, "shared library")
    return dict(files=files, common_library=shared, observed_external=dependencies,
                scope="Cargo and rustc dep-info closures, plus reviewed mixed source and test links. "
                      "No execution or exhaustive discovery of dynamic readers is implied.")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("assembly", type=Path)
    print(json.dumps(matrix(cli.parse_args().assembly.resolve()), indent=2, sort_keys=True))
