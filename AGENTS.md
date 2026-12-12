`docs/spec.md` is the contract. Explain deviations in the PR.

Do not lower metric limits, coverage floors or clippy thresholds to get green. Coverage is a ratchet: raise the floor to actual coverage rounded down. Changes to language tables or metric rules need a golden fixture in `tests/fixtures/<language>/expected.json`, including a negative case. They must also regenerate `tests/corpus/snapshot.json` and show its diff in the PR. From the workspace root, run `scripts/fetch-corpus.sh target/corpus`, then `TALANTON_CORPUS_UPDATE=1 TALANTON_CORPUS_DIR=target/corpus cargo test -p pickforge-talanton-core --test corpus --release --locked -- --ignored` (see Repository gates in `docs/spec.md`).

`--changed` uses Git diff post-images plus untracked files, resolved against the repo root. Do not walk the current directory or let `.gitignore` filter that set. Classify syntax by tree-sitter node kinds and fields, never text prefixes or operator substrings.

Loop-guard state lives in `~/.pickforge/talanton/` (falling back untouched to an existing `~/.pickforge/pickcheck/` when `~/.pickforge/talanton/` does not exist yet); `TALANTON_HOME` (falling back to `PICKCHECK_HOME`) overrides it. A workspace version bump also needs the exact `pickforge-talanton-core` dependency pin in `crates/cli/Cargo.toml` and the pinned default `version` in `action.yml`.
