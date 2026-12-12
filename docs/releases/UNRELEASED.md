# PickCheck <version>

<One paragraph on what this release is for.>

## Changes

- `pickcheck update` installs the latest release after it checks the signed manifest, and keeps the old binary as `pickcheck.prev`. `pickcheck update --check` only reports (#84).
- A release binary tells you at most once a day that a newer release exists. It never installs one on its own. Hooks and CI stay offline, and `PICKCHECK_NO_UPDATE_CHECK=1` stops the check (#84).
- Releases now carry `update.json` and its minisign signature (#84).
- Directory scans (`pickcheck check <dir>` and `pickcheck tests`) now honor only `.gitignore` files inside the repository plus config `ignore` globs, ignoring the user's global Git ignore (`core.excludesFile`), `.git/info/exclude`, `.ignore` files, and ignore files above the repository root; scans may report files that local outside ignore files previously hid (#67).

## Validation

- <What was actually run, and where its evidence lives. Nothing aspirational.>

## Known limits

- `pickcheck update` needs the system `curl` and `tar`. It is not proven on a real Windows or macOS machine; the tests there cover the unpack and replace steps (#84).
- 0.5.0 and older do not have the command. Install this release once by hand or through npm.
