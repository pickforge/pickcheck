# PickCheck 0.5.0

This release makes the hooks judge what an agent session changed, not the
whole file. A hook now compares each violation with the commit where the
session started and blocks only new or worsened debt, so a small edit in a
legacy function no longer blocks on debt that was already there.
`pickcheck explain` shows where a `cognitive` score comes from, and
`pickcheck tests` holds a ceiling on test lines per source line. Hooks and
changed-file checks now also work on Windows, through symlinked paths, and on
files that Git used to report as binary.

## Changes

- An unknown or non-object per-language limit key in `.pickcheck.json` is now
  reported with its `languages.<name>` path, for example
  `languages.go.limits.widgetdepth`, instead of a bare `limits.widgetdepth`.
  (#41)
- An unknown language name or a non-object `languages.<name>` entry is now
  reported with the config file it came from, so it is clear whether the user
  or the repo config holds the typo. An unknown language is reported before
  any error inside its entry. (#43)
- A config value of the wrong type, such as a string limit or a negative
  `hook.max_blocks`, is now reported with its full key and the config file it
  came from, instead of a generic type error after the files are merged. (#46)
- Hooks find the state directory through the platform home directory, so a
  `Stop` hook no longer fails with `cannot determine home directory` on
  Windows, where `HOME` is usually unset. `PICKCHECK_HOME` still takes
  precedence. (#50)
- A repository reached through a symlink, such as a macOS temporary directory
  under `/var`, or a Windows short path, now gives the same results as its
  canonical path. Before, `check --changed <path>` could find no changes,
  `ignore` globs could miss, and hook reports could show long `../` paths.
  An explicit path now follows directory links before `..` applies. (#50)
- On Windows, `--changed` and `--base` reports now use `\` in every path
  instead of mixing it with the `/` that Git prints. (#50)
- Svelte `<script>` blocks and their `lang` now come from the Svelte syntax
  tree, so a `<script>` inside an HTML comment is no longer measured. A script
  is measured from its start tag to its end tag, and a script that the grammar
  cannot close, as with a string such as `"</scripture>"`, is reported
  `UNVERIFIED <file>  script block could not be parsed` instead of being
  dropped. Template `complexity` and `bool_ops` now count operator nodes in
  every parsed template expression, bindings included, with the component's
  script grammar, so a `?` or `||` inside a regular expression, string, or
  comment no longer adds a decision. Each text is parsed in the position its
  role in the Svelte tree gives it, so operators in snippet parameter
  defaults, `{@const}` declarations, and destructuring defaults of bindings
  still count. (#49)
- A function or Svelte template unit whose syntax tree is more than 3,000
  levels high, such as a generated 20,000-term expression, is now left out,
  and its file is reported `UNVERIFIED <file>  syntax nesting too deep to
  measure`. The other units of the file are still measured, and the scan
  continues, instead of aborting the process with a stack overflow in `check`
  and in every hook. A hook run that does not block now writes a
  `note: UNVERIFIED` line to stderr for each unverified file, so such a file
  never passes in silence. (#49)
- `lines` now indexes each file's lines and comments once instead of
  rescanning the file for every function, so a 100,000-line file with 20,000
  functions is measured in about a second instead of tens of seconds. (#49)
- New `pickcheck explain <file>[:<line>]` prints where a unit's `cognitive`
  score comes from, one line per increment with its line, amount, construct,
  and nesting level, as text or JSON. Detailed `check` output ends with an
  `EXPLAIN` hint when it lists a `cognitive` violation. (#51)
- Hooks now anchor the gate to the agent session (#53). The first hook event
  of a session records `HEAD`, and `Stop` checks the diff from the merge base
  of that commit and `HEAD`, restricted to the files the session touched. A
  violation the agent commits before it stops still blocks, and a commit that
  a merge or rebase brings in counts only where it touches a session file.
  Session state lives in `sessions/` under the state directory, and state
  older than 30 days is deleted. A state failure, such as an unwritable state
  directory or a corrupt anchor, is one `note:` line on stderr, and the hook
  then works as without a session; it never changes the exit code or stdout.
  An edit of a file outside the repository still checks the whole file, and
  an edit of a file that Git ignores checks the whole file with no base, so
  its violations are new. A session run that does not block writes the same
  `note: UNVERIFIED` lines on stderr as a run outside a session.
- Default change: hooks now compare every violation with the session base and
  block only the statuses in the new `hook.fail_on` key, by default
  `["new", "worsened", "unmatched"]`. A legacy violation that an edit leaves
  `unchanged` or `improved` is listed as `WARN` when something else blocks and
  never blocks alone. `PostToolUse` reports only what the session changed in
  the edited file, not its old debt. To restore the old
  strictness, set
  `"hook": {"fail_on": ["new", "worsened", "unmatched", "improved", "unchanged"]}`.
- When a session changes any `.pickcheck.json`, or a config that a hook
  reads differs from the session base, hooks scan with the base configs and
  with the working-tree configs and block when either scan blocks. Loosening
  a limit therefore no longer empties the gate, and a stricter working-tree
  config, such as one in a renamed directory or a nested repository, still
  applies. The block reason carries a note that names the config side, and
  `hook.max_blocks` comes from the base. (#53)
- In a session, hooks no longer trust Git's hunks alone to find the changed
  functions. Every file that the session diff lists, a pure rename or a mode
  change included, is measured whole against its base. A function that no
  hunk touches blocks only when it is new, worsened, or unmatched, so a
  change that an encoding attribute, a clean filter, or a renamed link hides
  from the hunks still blocks, and old debt that the session leaves as it
  was is still never listed. A file with any violation now reads its base content. (#53)
- In a session, a function that no hunk touches keeps the base function at
  the same lines, also when a new function takes its old name, as after a
  class is renamed and a wrapper is added under the old name. An anonymous
  function in lines that a hunk only adds is new unless it moved with its
  text, so it no longer pairs by position with a function that the same
  edit removes. A function that the session removes is no base of a
  function that stays: a function that grows where it is no longer passes
  in the place of a removed one, and a copy of a function that the session
  edits where it is blocks, also under the same name. (#74)
- `check --changed`, `check --base`, and hooks now read each hunk by the line
  counts in its header, so an added line such as `++ /dev/null` inside a
  comment no longer drops the rest of the file's changes. A path that Git
  quotes, such as one with a `"` or a tab, is now decoded, so its changes
  are checked instead of skipped. (#53)
- `check --changed`, `check --base`, and hooks now diff every file as text.
  Before, a `-diff` or `binary` attribute, or a NUL byte in a source file,
  made Git report the file as binary with no changed lines, so its changes
  were not checked. (#53)
- New `pickcheck tests [<dir>]` reports the test lines and the source lines
  of a directory and their ratio, as text or JSON. A repository can set a
  ceiling with `tests.budget.max_ratio` in `.pickcheck.json`, and the command
  then exits 1 when the ratio is above it. With `--base <ref>` the command
  also measures the merge base and fails only on the statuses in `--fail-on`,
  as `check --base` does. `check`, `explain`, and the hooks do not use the
  ceiling. A binary older than this release rejects the key as unknown, so
  set it only where every user and CI job has 0.5.0. (#79)

## Validation

- `cargo test --workspace --locked --all-targets`, `cargo clippy --workspace
  --all-targets -- -D warnings`, `cargo run -- check crates`, and
  `cargo llvm-cov --workspace --locked --fail-under-lines 96` (96.82% lines)
  pass on `main` at 95a5628. The tests also pass on the macOS and Windows
  runners: https://github.com/pickforge/pickcheck/actions/runs/47747226684
- The same run measures 14 pinned open-source repositories and matches
  `tests/corpus/snapshot.json`, so no metric value moved without a recorded
  diff (#52).
- The session gate is covered by CLI tests over real Git repositories:
  commits before `Stop`, merges and rebases, renames, changed configs, state
  failures, and the pairing cases of #74.
- `tests` is covered by CLI tests for the ceiling boundary, the base
  statuses, `--fail-on`, submodules, and config errors, and it ran against a
  real repository in text and JSON (#79).

## Known limits

- The session gate sees only what the hook events record. A file that a
  shell command changes and that is committed before any later hook event is
  not attributed to the session. An agent that can write to the state
  directory or to `.git/config` can change the base or hide a file from the
  diff. `docs/spec.md` "Hook sessions" lists every accepted limit (#73).
- Session pairing follows the hunks that Git reports. A closure that moves
  while the lines beside it change can be `new` or `unmatched` and block. A
  function that takes the name of a removed function can pair with its base
  and pass as `unchanged` (#76).
- After a pull or a rebase over many commits, `Stop` parses the diff of the
  whole tree before it keeps the session files (#72).
- On Windows, JSON reports use `\` in `file` values (#64), and `--base`
  cannot read a base path that contains a colon (#65).
- `check <dir>` still honors the user's global Git ignore and ignore files
  above the repository, so two machines can scan different files (#67).
- A Svelte file with millions of nested template literals can still abort
  the process inside the grammar scanner (#66). Functions nested close to
  the 3,000-level limit can take seconds to measure (#63).
- `tests` counts by file. Rust unit tests inside a source file count as
  source lines, and a `.pickcheck.json` below the measured directory is not
  read.
- The `--base` limits of 0.4.0 still hold: functions pair by name within a
  file, Git picks the merge base in a criss-cross history, and paths that
  are not UTF-8 are decoded lossily.
