# NovaShell · Extraction 06A

[Français](README.md) · [Replay, verification and recovery](replay.md) · [Exact scope](scope.json) · [Checksums](SHA256SUMS)

[Provider checks, timings and limitations](evidence/checks.json) · [Cargo cache](evidence/cache.json)

**Decision.** The source extraction qualifies for the ordinary build compared here. All 116 product pairs match. One historical mixed catalogue witness still fails to compile. A full build requires the external assembly. NovaOS retains its copies and five locks.

## Provenance and history

- [NovaOS baseline](https://github.com/NaviStorm/NovaOS/tree/0a13fe404f891e7ddf6b88e80aa0db30d312ec5e), tree `ea48e0668b91e56853f63163a984a9c7d7639aa0`.
- NovaShell projection `de3276825dab515996b5da8b08866e06de646c7a`, tree `f268d72b64eff4ed613eea4f07f7b0c1d12c8e76`. The delivery commit adds evidence and tooling. Pin the full verified delivery SHA at production integration.
- The [inventory](inventory.json) covers 40 imports and the shared [MIT notice](../components/LICENSE). Preserve the notice on distribution. Relative paths, modes, Git blobs and SHA-256 match. Sources and licensing are unchanged.
- The [mapping](history.json) covers 643 baseline ancestors including the tip. It projects 40 commits, collapses 558 unchanged states onto their projected ancestry and records 45 outside the scope. Independent checks cover trees, projected parents, authors, committers, dates, encodings and messages. Object IDs change with trees and parents. Any original signatures belong to the original objects. The projection follows selected paths within the accepted ancestry.
- [Recovery](evidence/conservation.json) from the encrypted external SSD chain into a separate object store covered 124 recorded refs, ten workspace states, 1,131 commits including 86 private commits, and 27,783 objects. The increment added 131 objects. Full strict Git verification passed. Reprojection from the restored history reproduced the commit and mapping byte for byte. Of 29 other commits touching these paths outside the selected ancestry, two were private. They remain archived separately. Ignored caches and automatic session refs are outside this inventory. Keys and private side branches stay outside this release.

## Ownership and dependencies

| Location | Role |
|---|---|
| `components/shell/` | 31 Rust modules for nsh, including entry, lexer, parser, execution, scripts, environment, terminal interaction, built-ins, help, service clients and probes. |
| `components/vi/` | Eight modules for the separate companion ELF. Private dialogue with nsh. The shell retains the save decision. |
| `novaOS/tests/vi_memoire.rs` | Darwin memory witness for vi, compiled only. |
| `components/LICENSE` | Shared notice checked in both repositories. The assembly keeps the NovaOS copy. |
| `migration/`, `tools/` | Provenance, evidence and offline extraction tools. |

The [matrix](evidence/ownership.json) separates measured compiler dependencies from reviewed mixed readers. The [dep-info closures](evidence/comparison.json) identify files per target. Runtime use remains untested. The [proof lock](source.lock.json) and [system receipt](system-receipt.json) pin the inputs.

- NovaOS retains the shared Cargo manifest and lock and 12 local files of `nova-cli`. CoreUtils commands including `more` share this library. Revisit ownership at final consolidation, particularly `focused_input`, `terminal_decode` and `terminal_key`. The decoder also reads the input layout. The mixed `nsh_6e/decoder.rs` test consumes shared modules and remains outside this projection.
- NovaSDK owns `vi_wire`, public contracts and clients, file interfaces and the network client. NovaKernel owns EXEC mechanisms, the kernel and its builder. The builder orchestrates userspace in the external assembly. There is no reciprocal production lock.
- NovaShell owns `netctl_command.rs`. Its readers `novaOS/user/ethernet/client.rs` and `config_app.rs` remain in NovaOS pending NovaNet. The stack stays outside. Service protocols, userspace heap, storage integration and system recipes keep their owners. NovaFS and NovaDrivers remain pinned. Drivers, VFS, policies and distribution stay outside.
- The shell keeps its client dialogue. Authentication, signatures, authorization and R2 stay outside. Experimental NovaAuth injections and T4/T5 recipes, including private vi instrumentation, need their original paths in the assembly or historical revision. No suspended work resumed.
- The seven probes are `bail_client_lab`, `exec_reference_lab`, `exec_threads_lab`, `redirect_lab`, `selection_vfs_lab`, `session_auth_lab` and `transactions_probe`. The auxiliary module `stream_display` is also outside the observed ordinary profile. Compiler dependencies of the programs and memory witness cover the other 32 imports.
- Public contracts, manuals and system evidence remain in NovaOS, including [commands](https://github.com/NaviStorm/NovaOS/blob/0a13fe404f891e7ddf6b88e80aa0db30d312ec5e/novaOS/docs/cli-v0.15.1.md), [vi](https://github.com/NaviStorm/NovaOS/blob/0a13fe404f891e7ddf6b88e80aa0db30d312ec5e/novaOS/docs/vi-v0.16.2.md), [6E](https://github.com/NaviStorm/NovaOS/blob/0a13fe404f891e7ddf6b88e80aa0db30d312ec5e/novaOS/docs/nsh-6e.en.md) and [6F](https://github.com/NaviStorm/NovaOS/blob/0a13fe404f891e7ddf6b88e80aa0db30d312ec5e/novaOS/docs/nsh-novafs-6f.en.md).

## Differential qualification

| New observation | AArch64 | x86_64 |
|---|---:|---:|
| Matching ordinary outputs including kernel, nsh, shell alias, vi and one generated catalogue | 55/55 | 57/57 |
| Matching nova-cli library | 1/1 | 1/1 |
| Matching Darwin vi_memoire executable, never run | 1/1 | 1/1 |
| Darwin catalogue witness on both trees | Historical failure | Historical failure |

Both cold builds used the same path, tools and flags. The 112 ordinary outputs also match the 05B records. The historical comparator and hashes served as cross-checks. The new source boundary, shared readers and provenance justified fresh comparisons. All 8,140 compared inputs and modes match outside JSON receipts and build outputs. The system receipt matches separately. The [additional receipt](evidence/overlay.json) assumes a trusted reviewed tool and lock. Local digests provide no signature.

The [fixture](evidence/origin.json) lacks all 40 historical shell blobs. An early Git archive export consulted an excluded object during attribute processing. The final exporter reads only retained object IDs. We repeated the candidate comparison with this exporter and checked the same receipt using the full base. [34 cases](evidence/negative.json) include 31 refusals before Make and three acceptances. Git itself can reject corrupt objects before Python rehashes them. The tests distinguish these diagnostics. A Make stand-in checks allowed arguments. Actual builds also used `-j8`.

The [reference](evidence/abi-ref.txt) and [projection](evidence/abi-final.txt) passed nine ABI and five registry checks with a private index. Coverage includes 862 paths, 48 selectors, 257 functions, 17 domains and 12 bilingual record pairs. Contracts are unchanged.

**Coverage gap.** [Historical compilation failure, tests not run](evidence/catalogue.json). The [6E change](https://github.com/NaviStorm/NovaOS/commit/bcc84c7ea1916a2e56d7a6428666500e7f458b2b) added `focused` to `doc_options::answer`. The [mixed witness](https://github.com/NaviStorm/NovaOS/blob/0a13fe404f891e7ddf6b88e80aa0db30d312ec5e/novaOS/tests/documentation_catalogue.rs#L126) still supplies three arguments at lines 126, 130 and 134. An initial direct invocation also omitted the Cargo version. With manifest-derived `CARGO_PKG_VERSION=0.20.0`, all four compilations report exactly the same three E0061 errors, byte for byte without normalization. MOE accepted this migration limitation. Repair requires a separate decision. Help and man gain no new functional qualification.

Paths affect hashes. Earlier unreproduced SDK 0.2.0 ELFs, the Apple Clang registry profile and the Homebrew libc++ discrepancy remain limitations. Experimental profiles, P9 and prior hardware evidence retain their scope. No QEMU, physical, visual, performance or guest runtime tests were warranted by identical inputs and outputs. A8 remains closed. The freeze on `33bfa7c6`, paused utilities and EXEC_TICKET remain unchanged.

## Proposed integration for review

Add a sixth delivery lock to NovaOS with tree, projection and inventory. Exclude the 40 paths from its export, verify local objects, restore relative paths and check the shared notice. Reject overlap and publish the receipt after full verification. Extend pre-tool checks, private registry index, network readers, host witnesses and current recipes. Keep historical recipes at immutable revisions. This 06A tool pins its baseline and remains specific to that proof. Compare at the same path before any separate removal. No production connection, removal or builder change was made.
