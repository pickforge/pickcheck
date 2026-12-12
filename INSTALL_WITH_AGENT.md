# Install Pickforge Talanton

You are an AI coding agent. Install **Pickforge Talanton** (`talanton`) for the user.
Perform the installation and verification instead of only describing the commands.

Pickforge Talanton was formerly named PickCheck (and before 0.3.0, `complexity-gate`).
Existing `pickcheck` hooks, `.pickcheck.json` files, and `~/.pickforge/pickcheck/` state
continue to work during the `0.x` compatibility window; never move or delete user data
silently. If a pre-0.3.0 `complexity-gate` install exists, remove its hooks and package
first as noted in [the README](README.md#historical-note-renamed-from-complexity-gate-030).

## Choose integrations

Supported harnesses are Claude Code, Codex, Pi, OMP, Grok, Cursor, and
OpenCode.

If the user named the harnesses, use that selection. Otherwise, detect the
harnesses installed on the machine and ask one short question listing them.
Allow the user to choose a comma-separated list, `all`, or `none`. `none` means
install only the command-line tool.

Do not enable an integration the user declined. Preserve existing settings and
hooks.

## Install

### Option A: Standalone native binary (recommended for CLI-only or no Node.js)

Never use `sudo`.

**Linux and macOS:**

```sh
curl -fsSL https://pickforge.dev/talanton/install.sh | sh
```

**Windows (PowerShell):**

```powershell
irm https://pickforge.dev/talanton/install.ps1 | iex
```

This installs `talanton` and the `pickcheck` compatibility alias into a
user-writable directory (`~/.local/bin` on Unix, `%LOCALAPPDATA%\Pickforge\Talanton\bin`
on Windows) with zero Node.js dependency.

### Option B: npm package (includes `talanton-install` for hooks and plugins)

If the user selected harness integrations, check that Node.js 22 or newer and
npm are available, then run:

```sh
npm install --global @pickforge/talanton
```

Do not use `sudo` to work around npm permission errors. Use the user's existing
Node version manager or explain the permission problem.

If Node.js 22 cannot be used, install the binary with Option A above or from
[GitHub Releases](https://github.com/pickforge/pickcheck/releases). Explain
that Pi, OMP, and OpenCode plugin installation still requires their package tooling.

## Configure hooks and plugins

Run the installer non-interactively with the user's selection. Replace the
example list with the chosen harnesses:

```sh
talanton-install --harness claude,codex
```

Use `talanton-install --all` only when the user selected all harnesses.
The installer merges JSON hooks without replacing unrelated configuration. It
uses the native Pi, OMP, and OpenCode package commands. Grok reuses compatible
Claude Code or Cursor hooks when present so the gate does not run twice.

## Add agent instructions

If the user wants Pickforge Talanton used for every coding and review task, add the
following text to the project or global agent instruction file they choose.
Preserve the existing file. If they did not choose project or global scope, ask
before editing it.

```md
Use Pickforge Talanton (`talanton`) for every coding and code-review task. Run
`talanton check --changed` before completion. Fix every `FAIL` without
raising limits or hiding branches. Report every `UNVERIFIED` file instead of
estimating its complexity.
```

## Verify

Run these commands from a Git repository:

```sh
talanton --version
talanton doctor
talanton check --changed
```

Run the final command from inside the repository. It intentionally fails instead
of scanning the current directory when no Git `HEAD` is available. If it reports
violations, run the printed scoped `--verbose` command for one file at a time.

Confirm the selected harness configuration contains `talanton` (or legacy
`pickcheck`), without printing unrelated configuration or secrets. For Pi, OMP,
and OpenCode, use their plugin-list or resolved-config command when available.

Report the installed version, enabled harnesses, instruction-file scope, and
verification results. If anything failed, report the exact failed step and
leave existing configuration intact.
