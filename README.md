<p align="center">
  <img src="docs/assets/branding/pickcheck-lockup-horizontal.svg" alt="PickCheck" width="560">
</p>

# PickCheck

A complexity gate for coding agents. PickCheck measures every function an agent
changes with tree-sitter, for JavaScript, TypeScript, TSX, Svelte, Dart, Rust,
Python, Go, Shell, Kotlin, Swift, Java, and C#, without external linters. Its hooks block completion while a
changed function exceeds its limits, up to a configured retry cap.

Pickforge lets agents run and test apps. PickCheck checks the complexity of the
code they change.

Local-first. Open source. Built for people who ship.

PickCheck was formerly named complexity-gate. Since 0.3.0 every command,
package, config path, and environment variable uses the new name; see
[Renamed from complexity-gate](#renamed-from-complexity-gate).

## Install

Want your coding agent to handle the setup? Send it the
[AI installation guide](INSTALL_WITH_AGENT.md). It tells the agent how to choose
integrations, install hooks and plugins, update agent instructions, and verify
the result.

Install the binary, then choose the coding harness integrations you want:

```sh
npm install --global @pickforge/pickcheck
pickcheck-install
```

The installer supports Claude Code, Codex, Pi, OMP, Grok, Cursor, and OpenCode.
The second command prompts for a comma-separated harness list, `all`, or `none`.
Choose non-interactively with `pickcheck-install --harness claude,codex`
or `--all`. It preserves existing configuration and can print changes first
with `--print`.

The npm package requires Node.js 22 or newer. It downloads the matching binary,
verifies its SHA-256 checksum, and installs the selected hooks or plugins.

To update, run `pickcheck update`. PickCheck tells you at most once a day that
a newer release exists, and it never installs one on its own.

To install only the binary, download the archive for your platform from
[GitHub Releases](https://github.com/pickforge/pickcheck/releases), verify
its checksum, and place `pickcheck` on `PATH`. To build from source:

```sh
cargo install --git https://github.com/pickforge/pickcheck --package pickcheck --locked
```

## Quickstart

```sh
pickcheck check src                             # check a directory
pickcheck check --changed                       # only functions touched by the Git diff
pickcheck check --changed --verbose src/auth.ts # details for one failing file
pickcheck check --base origin/main              # everything since the branch forked
pickcheck check --base origin/main --fail-on new,worsened,unmatched  # fail only on new or worse debt
pickcheck check --format json .                 # machine-readable report
pickcheck check --format sarif --base origin/main  # SARIF 2.1.0 for GitHub Code Scanning
pickcheck explain src/auth.ts:42                # where one function's cognitive score comes from
pickcheck tests --base origin/main              # test lines per source line, against the merge base
pickcheck doctor --coverage                     # config chain, grammars, unclassified syntax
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
name: PickCheck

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
`pickcheck check --base <pr-base> --fail-on new,worsened,unmatched --format sarif`,
uploads the SARIF 2.1.0 report, and exits with PickCheck's exit code. Set
`upload-sarif: 'false'` if you only want the SARIF file without Code Scanning.

### Hooks

Hooks are the recommended mode. They check edited files during the turn and
block completion while changed functions exceed the limits. The npm installer
configures them automatically. Native adapters are available through
`pickcheck hook claude|codex|cursor|grok`; Pi and OMP use their extension
API, and OpenCode uses its plugin API. A Stop is blocked at most
`hook.max_blocks` times in a row (default 3). Hooks compare the session's
changes with the commit where the session started, so a commit does not hide
a change, and only `new`, `worsened`, or `unmatched` violations block by
default (`hook.fail_on`). Field mappings and limitations are in
[`docs/hooks.md`](docs/hooks.md).

<p align="center">
  <img src="docs/assets/branding/pickcheck-stop-hook-mock.svg" alt="PICKCHECK · STOP HOOK — a changed function over the complexity limit blocks the agent's Stop" width="900">
</p>

### Test budget

Coding agents add tests faster than code. `pickcheck tests` counts the
non-blank lines of test files (`tests.patterns`) and of the other supported
source files, and reports the ratio. Set a ceiling in `.pickcheck.json` with
`"tests": {"budget": {"max_ratio": 1.5}}`; the command then exits 1 when test
lines exceed 1.5 per source line. With `--base <ref>` it also measures the
merge base and reports `new`, `worsened`, `improved`, or `unchanged`, and
`--fail-on` picks which of them fail, as in `check`. The measure is by file,
so Rust unit tests inside a source file count as source. It measures size
only and does not judge whether a test is good.

## CLI reference

| Command | Does |
|---|---|
| `pickcheck check [paths]` | Measures functions in files and directories. `--changed` and `--base <ref>` limit it to a Git diff. |
| `pickcheck explain <file>[:<line>]` | Shows which lines add to one function's cognitive score. |
| `pickcheck tests [path]` | Counts test lines against source lines and holds the `tests.budget.max_ratio` ceiling. |
| `pickcheck hook claude\|codex\|cursor\|grok` | Runs as a native hook for that harness and reads the event from stdin. |
| `pickcheck init` | Writes the current effective config to `.pickcheck.json` in the working directory and refuses to overwrite one. |
| `pickcheck doctor` | Prints the config chain and loaded grammars; `--coverage` lists syntax with no rule. |
| `pickcheck update` | Installs the latest release after it checks its signature; `--check` only reports. PickCheck never updates without this command. |
| `pickcheck-install` | Installs hooks or plugins for the chosen harnesses; comes with the npm package. |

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

## Renamed from complexity-gate

Releases before 0.3.0 shipped under the complexity-gate name. Nothing is
migrated automatically; existing files are left in place.

| Surface | Old name | New name |
|---|---|---|
| Repository | `pickforge/complexity-gate` | [`pickforge/pickcheck`](https://github.com/pickforge/pickcheck) |
| npm package | `@pickforge/complexity-gate` | `@pickforge/pickcheck` |
| Binary and installer | `complexity-gate`, `complexity-gate-install` | `pickcheck`, `pickcheck-install` |
| Cargo packages | `complexity-gate`, `complexity-gate-core` | `pickcheck`, `pickcheck-core` |
| Repo config | `.complexity-gate.json` | `.pickcheck.json` |
| User config | `~/.config/complexity-gate/config.json` | `~/.config/pickcheck/config.json` |
| Hook state | `~/.pickforge/complexity-gate/`, `COMPLEXITY_GATE_HOME` | `~/.pickforge/pickcheck/`, `PICKCHECK_HOME` |
| Installer overrides | `COMPLEXITY_GATE_BIN`, `COMPLEXITY_GATE_VERSION` | `PICKCHECK_BIN`, `PICKCHECK_VERSION` |

To move an existing install, remove the old integrations before installing the
new ones; the installer only adds entries and never removes old ones, so a
leftover `complexity-gate hook <harness>` entry keeps calling a command that
no longer exists.

1. Delete every `complexity-gate hook <harness>` entry from
   `~/.claude/settings.json`, `~/.codex/hooks.json`, and `~/.cursor/hooks.json`,
   including hooks you wrote by hand, and delete `~/.grok/hooks/complexity-gate.json`.
2. Remove the old plugin and package registrations:
   `claude plugin uninstall complexity-gate@pickforge`, the
   `@pickforge/complexity-gate` entry in Pi, OMP, and OpenCode settings, and the
   `~/.codex/skills/complexity-gate` copy.
3. Uninstall `@pickforge/complexity-gate`, install `@pickforge/pickcheck`, and
   run `pickcheck-install` for your harnesses.
4. Rename `.complexity-gate.json` to `.pickcheck.json` in each repository and
   move `~/.config/complexity-gate/config.json` to
   `~/.config/pickcheck/config.json` if you have one.

## Configuration

Run `pickcheck init` to write `.pickcheck.json`. Resolution order is
built-in defaults, user config, nearest repo config, then `--config`; later
values win. Defaults and language overrides are documented in
[`docs/spec.md`](docs/spec.md).

## Architecture

| Path | Role |
|---|---|
| `crates/core` | `pickcheck-core`: tree-sitter parsing, metrics per language, config, Git diffs and base pairing. |
| `crates/cli` | `pickcheck` binary: commands, reports, harness hooks and session state. |
| `config.default.json` | Built-in defaults: limits, test patterns, ignore globs and hook policy. |

## Privacy

- Complexity checks run locally and do not need an external analysis service.
- The npm installer downloads the release binary from GitHub and verifies its checksum.
- A release binary asks GitHub at most once a day whether a newer release exists.
  GitHub sees your IP address and a `pickcheck/<version>` user agent, and nothing
  about your code. Hooks and CI never ask. Set `PICKCHECK_NO_UPDATE_CHECK=1` to stop it.
- `pickcheck update` installs a release only when its manifest has a valid
  signature from the key built into PickCheck, and keeps the old binary as `pickcheck.prev`.
- Nothing is written into the checked repository, except by `init`.
- Hook loop counters and session state live in `~/.pickforge/pickcheck/`.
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
    <img src="docs/assets/branding/pickforge-studio-footer.svg" alt="Pickforge Studio — local-first, open source, built for people who ship" width="560">
  </a>
</p>
