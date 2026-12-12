<p align="center">
  <img src="docs/assets/branding/talanton-lockup-horizontal.svg" alt="Pickforge Talanton — complexity gate for coding agents" width="100%">
</p>

# Pickforge Talanton

A complexity gate for coding agents. **Talanton** measures every function an agent
changes with tree-sitter, for JavaScript, TypeScript, TSX, Svelte, Dart, Rust,
Python, Go, Shell, Kotlin, Swift, Java, C#, C, C++, Ruby, and PHP, without external linters. Its hooks block completion while a
changed function exceeds its limits, up to a configured retry cap.

Pickforge Talanton is part of [Pickforge Studio](https://pickforge.dev).

Pickforge Talanton was formerly named **PickCheck** (and before 0.3.0, `complexity-gate`).
The `pickcheck` CLI alias, `.pickcheck.json` fallback, and `~/.pickforge/pickcheck/` state
directory remain supported during the `0.x` compatibility window; see
[Renamed from PickCheck](#renamed-from-pickcheck).

## Install

Want your coding agent to handle the setup? Send it the
[AI installation guide](INSTALL_WITH_AGENT.md). It tells the agent how to install the
binary, choose integrations, configure hooks and plugins, update agent instructions, and
verify the result.

### Standalone native installer (no Node.js, no `sudo`)

**Linux and macOS:**

```sh
curl -fsSL https://pickforge.dev/talanton/install.sh | sh
```

**Windows (PowerShell):**

```powershell
irm https://pickforge.dev/talanton/install.ps1 | iex
```

Both installers verify the signed release manifest (`update.json` + `update.json.minisig`
when `minisign` is on `PATH`, plus mandatory byte-size and SHA-256 checks) and install
both `talanton` and the `pickcheck` compatibility alias into a user-writable directory.

### npm and harness hook installer

If you want the interactive harness hook and plugin installer alongside the binary
(requires Node.js 22 or newer):

```sh
npm install --global @pickforge/talanton
talanton-install
```

The installer supports Claude Code, Codex, Pi, OMP, Grok, Cursor, and OpenCode.
The second command prompts for a comma-separated harness list, `all`, or `none`.
Choose non-interactively with `talanton-install --harness claude,codex`
or `--all`. It preserves existing configuration and can print changes first
with `--print`.

### Self-update and building from source

To update, run `talanton update`. Talanton tells you at most once a day that
a newer release exists, and it never installs one on its own.

To install only the binary manually, download the archive for your platform from
[GitHub Releases](https://github.com/pickforge/pickcheck/releases), verify
its checksum, and place `talanton` on `PATH`. To build from source:

```sh
cargo install --git https://github.com/pickforge/pickcheck --package pickforge-talanton --locked
```

## Quickstart

```sh
talanton check src                             # check a directory
talanton check --changed                       # only functions touched by the Git diff
talanton check --changed --verbose src/auth.ts # details for one failing file
talanton check --base origin/main              # everything since the branch forked
talanton check --base origin/main --fail-on new,worsened,unmatched  # fail only on new or worse debt
talanton check --format json .                 # machine-readable report
talanton check --format sarif --base origin/main  # SARIF 2.1.0 for GitHub Code Scanning
talanton explain src/auth.ts:42                # where one function's cognitive score comes from
talanton tests --base origin/main              # test lines per source line, against the merge base
talanton doctor --coverage                     # config chain, grammars, unclassified syntax
```

`check` exits 0 when clean, 1 for violations, and 2 for usage/runtime errors.
Unsupported extensions are reported as `UNVERIFIED` without failing.
`--changed` prints a summary capped at 20 paths and never scans outside a Git
repository with `HEAD`. `--base <ref>` widens the diff to start where the
branch forked from `<ref>`, like a pull request. Use the `DETAILS` command to
inspect one failing file. With `--base`, each violation is also compared with
the merge base and gets a status (`new`, `worsened`, `unmatched`, `improved`,
`unchanged`); `--fail-on` limits which statuses fail, and the rest print as
`WARN`.
Explicit paths remain detailed by default; `--summary` makes them compact.

### GitHub Action

Run the same pull request gate in GitHub Actions and annotate violations inline
through Code Scanning:

```yaml
name: Pickforge Talanton

on:
  pull_request:

permissions:
  actions: read
  contents: read
  security-events: write

jobs:
  complexity:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
        with:
          fetch-depth: 0
      - uses: pickforge/pickcheck@v0.6.0
```

`fetch-depth: 0` is required so Git can resolve the pull request merge base.
The action installs a pinned, SHA-256-verified release binary, runs
`talanton check --base <pr-base> --fail-on new,worsened,unmatched --format sarif`,
uploads the SARIF 2.1.0 report, and exits with Talanton's exit code. Set
`upload-sarif: 'false'` if you only want the SARIF file without Code Scanning.

### Hooks

Hooks are the recommended mode. They check edited files during the turn and
block completion while changed functions exceed the limits. The npm installer
configures them automatically. Native adapters are available through
`talanton hook claude|codex|cursor|grok`; Pi and OMP use their extension
API, and OpenCode uses its plugin API. A Stop is blocked at most
`hook.max_blocks` times in a row (default 3). Hooks compare the session's
changes with the commit where the session started, so a commit does not hide
a change, and only `new`, `worsened`, or `unmatched` violations block by
default (`hook.fail_on`). Field mappings and limitations are in
[`docs/hooks.md`](docs/hooks.md).

<p align="center">
  <img src="docs/assets/branding/talanton-stop-hook-mock.svg" alt="Pickforge Talanton — Stop hook diptych showing Athena and annotated cognitive complexity trace" width="100%">
</p>

### Test budget

Coding agents add tests faster than code. `talanton tests` counts the
non-blank lines of test files (`tests.patterns`) and of the other supported
source files, and reports the ratio. Set a ceiling in `.talanton.json` with
`"tests": {"budget": {"max_ratio": 1.5}}`; the command then exits 1 when test
lines exceed 1.5 per source line. With `--base <ref>` it also measures the
merge base and reports `new`, `worsened`, `improved`, or `unchanged`, and
`--fail-on` picks which of them fail, as in `check`. The measure is by file,
so Rust unit tests inside a source file count as source. It measures size
only and does not judge whether a test is good.

## CLI reference

| Command | Does |
|---|---|
| `talanton check [paths]` | Measures functions in files and directories. `--changed` and `--base <ref>` limit it to a Git diff. |
| `talanton explain <file>[:<line>]` | Shows which lines add to one function's cognitive score. |
| `talanton tests [path]` | Counts test lines against source lines and holds the `tests.budget.max_ratio` ceiling. |
| `talanton hook claude\|codex\|cursor\|grok` | Runs as a native hook for that harness and reads the event from stdin. |
| `talanton init` | Writes the current effective config to `.talanton.json` in the working directory and refuses to overwrite one. |
| `talanton doctor` | Prints the config chain and loaded grammars; `--coverage` lists syntax with no rule. |
| `talanton update` | Installs the latest release after it checks its signature and expiry; `--check` only reports. Talanton never updates without this command. |
| `talanton-install` | Installs hooks or plugins for the chosen harnesses; comes with the npm package. |

## Metrics

Each function is measured on its own. A violation is `value > limit`.

| Metric | Measures | Default limit |
|---|---|---|
| `cognitive` | Cognitive complexity: flow breaks weighted by nesting | 15 |
| `complexity` | Cyclomatic complexity: 1 + decision points | off (`null`) |
| `depth` | Deepest control-flow nesting | 4 |
| `lines` | Significant lines, without blanks and comments | 100 |
| `params` | Declared parameters | 6 |
| `bool_ops` | Short-circuit operators in one expression | 3 |
| `widget_depth` | Dart `build` methods: nested widget constructors | 7 |

A `null` limit turns that check off; set `"complexity": 15` in `limits` to
restore the cyclomatic gate. Test files are exempt from `lines` only. Counting rules per language are in
[`docs/spec.md`](docs/spec.md).

## Renamed from PickCheck

PickCheck became **Pickforge Talanton**. Existing installs keep working without
silent data migration:

| Surface | Previous (`PickCheck`) | New (`Pickforge Talanton`) | Compatibility |
|---|---|---|---|
| Binary and installer | `pickcheck`, `pickcheck-install` | `talanton`, `talanton-install` | `pickcheck` alias kept at least 6 months and through `0.x` until `v1.0.0` (silent on `hook`, JSON, SARIF, and non-TTY) |
| Standalone installer | — | `curl -fsSL https://pickforge.dev/talanton/install.sh \| sh` / `irm https://pickforge.dev/talanton/install.ps1 \| iex` | Installs both `talanton` and `pickcheck` |
| npm package | `@pickforge/pickcheck` | `@pickforge/talanton` | Transition package forwards to Talanton |
| Cargo packages | `pickcheck`, `pickcheck-core` | `pickforge-talanton`, `pickforge-talanton-core` | Updated on release |
| Repo config | `.pickcheck.json` | `.talanton.json` | `.pickcheck.json` still read as fallback; `.talanton.json` wins if both exist (with a `note:`) |
| User config | `~/.config/pickcheck/config.json` | `~/.config/talanton/config.json` | Fallback read when Talanton config is absent |
| Hook & update state | `~/.pickforge/pickcheck/`, `PICKCHECK_HOME` | `~/.pickforge/talanton/`, `TALANTON_HOME` | Existing `~/.pickforge/pickcheck/` is kept untouched when `~/.pickforge/talanton/` does not exist yet |
| Env opt-out | `PICKCHECK_NO_UPDATE_CHECK` | `TALANTON_NO_UPDATE_CHECK` | Both respected |

Existing `pickcheck update` binaries self-update cleanly across the rename through
signed compatibility bridge archives published in the same `update.json`.

### Historical note: renamed from `complexity-gate` (0.3.0)

Releases before 0.3.0 shipped under `complexity-gate` (`@pickforge/complexity-gate`,
`.complexity-gate.json`, `~/.pickforge/complexity-gate/`). Those pre-0.3.0 names are
not read or migrated automatically; remove any leftover `complexity-gate` hook entries
and packages before installing Talanton.

## Configuration

Run `talanton init` to write `.talanton.json`. Resolution order is
built-in defaults, user config, nearest repo config, then `--config`; later
values win. Defaults and language overrides are documented in
[`docs/spec.md`](docs/spec.md).

## Architecture

| Path | Role |
|---|---|
| `crates/core` | `pickforge-talanton-core`: tree-sitter parsing, metrics per language, config, Git diffs and base pairing. |
| `crates/cli` | `pickforge-talanton` (`talanton` + `pickcheck` alias): commands, reports, harness hooks, self-update, and session state. |
| `scripts/install.sh`, `scripts/install.ps1` | Standalone POSIX `sh` and PowerShell installers (no Node.js, no `sudo`). |
| `config.default.json` | Built-in defaults: limits, test patterns, ignore globs and hook policy. |

## Privacy

- Complexity checks run locally and do not need an external analysis service.
- The standalone and npm installers download the release binary from GitHub and verify its checksum (and Ed25519 signature when `minisign` is installed).
- A release binary asks GitHub at most once a day whether a newer release exists.
  GitHub sees your IP address and a `talanton/<version>` user agent, and nothing
  about your code. Hooks and CI never ask. Set `TALANTON_NO_UPDATE_CHECK=1` to stop it.
- `talanton update` installs a release only when its manifest has a valid,
  unexpired Ed25519 signature from the key built into Talanton, and keeps the old binary as `talanton.prev`.
- Nothing is written into the checked repository, except by `init`.
- Hook loop counters and session state live in `~/.pickforge/talanton/` (or an existing `~/.pickforge/pickcheck/`).
- Git runs with external diff, textconv, fsmonitor, and hooks disabled.

## Development

```sh
cargo test --workspace --locked --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo run -- check crates
cargo llvm-cov --workspace --locked --fail-under-lines 97
scripts/fuzz.sh
```

## License

MIT — see [LICENSE](LICENSE).

---

<p align="center">
  <a href="https://pickforge.dev">
    <img src="docs/assets/branding/pickforge-studio-footer.svg" alt="Pickforge Studio" width="100%">
  </a>
</p>
