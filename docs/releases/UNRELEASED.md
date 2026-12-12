# PickCheck 0.6.0

This release brings pull-request CI gating with SARIF 2.1.0 annotations and a
composite GitHub Action, signed self-updates (`pickcheck update`), a 5x speedup
across large scans, and fixes across Windows paths, repository ignore isolation,
and the session gate's known limits.

## Changes

- `pickcheck update` installs the latest release after it checks the signed
  manifest, and keeps the old binary as `pickcheck.prev`. `pickcheck update
  --check` only reports. A release binary tells you at most once a day that a
  newer release exists and never installs one on its own; hooks and CI stay
  offline, and `PICKCHECK_NO_UPDATE_CHECK=1` stops the check. Releases now
  carry `update.json` and its minisign signature (#84).
- `pickcheck check --format sarif` writes SARIF 2.1.0 output with per-metric
  rule IDs (`pickcheck/<metric>`), repository-root-relative RFC 3986 URIs,
  baseline status properties, and `warning` level for `WARN` violations. The
  repository ships a composite GitHub Action (`action.yml`) that installs a
  pinned, SHA-256-verified release binary, uploads SARIF to GitHub Code
  Scanning, and enforces PickCheck's exit code (#56).
- Directory scans, `--changed`, `--base`, and `pickcheck tests` now measure
  files in parallel with zero extra dependencies, cache resolved configs per
  directory and commit, reuse thread-local tree-sitter parsers, share parsed
  Svelte expression trees, fuse AST walks without `Node::parent()`, compute
  `lines` in O(1) via prefix sums, and batch base-blob reads via `git ls-tree
  -z` + `git cat-file --batch` — cutting the 14-repo pinned corpus scan from
  24.31s to 4.65s (#88, #63, #89, #90).
- `Stop` hooks now pass recorded session paths as bounded pathspecs to Git,
  defer rename-source lookups with count/byte caps, and sanitize reserved
  Windows device names in `session_id` state filenames (#72).
- Base blob lookups use `:(top,literal)` pathspecs so paths containing colons
  work on Windows (#65).
- Machine-readable JSON output (`check --format json`, `explain --format json`,
  `tests --format json`) now always uses `/` separators for path fields
  (`file`, `scope`) on Windows, matching Linux, macOS, and Git paths; text
  reports keep native OS separators (#64).
- Directory scans (`pickcheck check <dir>` and `pickcheck tests`) now honor
  only `.gitignore` files inside the repository plus config `ignore` globs,
  ignoring the user's global Git ignore (`core.excludesFile`),
  `.git/info/exclude`, `.ignore` files, and ignore files above the repository
  root; scans may report files that local outside ignore files previously hid
  (#67).
- Narrowed session-gate pairing limits so moving a closure over plain
  statements preserves base pairing, uncommented new closures are classified as
  `new`, removing a prefix line such as Rust `move` before a closure keeps its
  base, and transformed Git hunk coordinates under `working-tree-encoding`
  preserve fallback pairing (#76).
- Closed four known limits of the session gate: state notes are deferred until
  after loop-counter writes succeed, base config symlinks inside directories
  with newlines follow through one NUL-delimited `cat-file --batch
  --follow-symlinks -Z` call, working-tree and inherited user/parent configs
  are snapshotted once per event, and `Stop` checks recorded plainly tracked
  regular files missing from the diff (such as files hidden by a `clean`
  filter) (#73).
- Refactored language rules into per-language declarative data tables under
  `crates/core/src/languages/` with zero metric changes across all golden
  fixtures and the 14-repo corpus (#55, Step 1).
- Added a standalone `cargo-fuzz` target (`fuzz/`, `scripts/fuzz.sh`) with
  Clang ASan + coverage instrumentation across Rust and tree-sitter C parsers
  and a deterministic `fuzz` CI job (#54), and scoped `gitleaks` CI scans to
  PR/push commit ranges with `--diff-merges=first-parent` (#71).

## Validation

- `cargo test --workspace --locked --all-targets`, `cargo clippy --workspace
  --all-targets -- -D warnings`, `cargo run -- check crates`, and
  `cargo llvm-cov --workspace --locked --fail-under-lines 97` pass on `main` at
  `16a9f8f` across Ubuntu, macOS, and Windows runners:
  https://github.com/pickforge/pickcheck/actions/runs/48935085012
- The same CI run measures all 14 pinned open-source repositories against
  `tests/corpus/snapshot.json` with zero diff, and runs the deterministic
  `fuzz` job (1,500 coverage-guided ASan iterations across all 8 languages,
  34,689 counters) with zero crashes.
- Generated SARIF 2.1.0 reports (clean and mixed `--base --fail-on`) validate
  against the official OASIS SARIF 2.1.0 JSON Schema, and `scripts/action-install.sh`
  and `scripts/action-check.sh` are covered end-to-end by integration tests (#56).

## Known limits

- `pickcheck update` needs the system `curl` and `tar`. It is not proven on a
  real Windows or macOS machine; the tests there cover the unpack and replace
  steps (#84).
- 0.5.0 and older do not have `pickcheck update`. Install 0.6.0 once by hand or
  through npm.
- A Svelte file with millions of nested template literals can still abort the
  process inside the grammar's C scanner (#66).
- Accepted session-gate limits documented in `docs/spec.md` "Hook sessions"
  remain: unrecorded files changed outside edit hooks, non-plainly-tracked
  files outside the diff, base configs committed under another case spelling,
  30-day idle session prune races, agents modifying `~/.pickforge/pickcheck/`,
  checkout-rewritten text (`ident`), and unmeasurable changed files on `Stop`.
- `tests` counts by file. Rust unit tests inside a source file count as source
  lines, and a `.pickcheck.json` below the measured directory is not read.
