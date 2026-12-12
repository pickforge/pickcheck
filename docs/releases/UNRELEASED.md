# Pickforge Talanton <version>

PickCheck adopts Pickforge Studio Brand v3 ("Marble and Ember") and becomes
**Pickforge Talanton** (`talanton`), shipping standalone native installers
alongside signed self-update hardening and compatibility aliases for existing
`pickcheck` installs.

## Changes

- Adopted Pickforge Studio Brand v3 (frameless `#0A0A0B` monograph plates with
  outlined typography, 1-bit Bayer 4×4 Athena bust and scales marks, and
  canonical studio colophon footer) and renamed the product to **Pickforge
  Talanton** (`pickforge-talanton` / `pickforge-talanton-core`, primary binary
  `talanton`, SARIF rule IDs `talanton/<metric>`).
- Preserved backward compatibility across the rename without silent data
  migration: `pickcheck` compatibility alias (kept at least 6 months and
  through `0.x` until `v1.0.0`; silent on `hook`, JSON, SARIF, and non-TTY),
  `.talanton.json` with read-only `.pickcheck.json` fallback, `~/.pickforge/talanton/`
  with untouched `~/.pickforge/pickcheck/` fallback, `TALANTON_*` / `PICKCHECK_*`
  environment variables, and dual-feed release archives so existing `pickcheck update`
  installs upgrade seamlessly.
- Added standalone native installers (`scripts/install.sh` in POSIX `sh` for
  Linux/macOS and `scripts/install.ps1` in PowerShell for Windows) requiring no
  Node.js and no `sudo`, with manifest expiry, SHA-256, and `minisign`
  verification, plus `rust-linux-arm64` CI coverage (#109).
- Hardened `talanton update` (#86): added signed `expires` timestamp on
  `update.json` (90-day window + monthly `.github/workflows/refresh-update-manifest.yml`),
  5-second timeout on `--version` probe, Windows `.prev` preservation on
  rollback, Unix `.prev` copy-fallback setuid/setgid stripping, and bounded
  lock wait on concurrent update notices.
- Added Shell (`.sh`, `.bash`) language support using `tree-sitter-bash` 0.25.1,
  covering function definitions (including attached redirects and heredocs),
  `if`/`elif`/`else`, loops (`for`, `select`, C-style `for`, `while`, `until`),
  `case` arms (excluding bare `*` wildcards), arithmetic ternaries, command
  lists (`&&`, `||`), and test/arithmetic boolean expressions (`&&`, `||`, `-a`,
  `-o`), with `languages.shell.limits` overrides (#55).
- Added Kotlin (`.kt`, `.kts`) language support using `tree-sitter-kotlin-sg`
  0.4.1, covering functions, methods, secondary constructors, `init` blocks,
  getters/setters, lambdas, `if`/`else if`/`else`, `for`/`while`/`do-while`,
  `when` arms (including Kotlin 2.1 guards, excluding `else`), `try`/`catch`,
  labeled `break@`/`continue@`, and `&&`/`||`/`?:` (Elvis) sequences, with
  `languages.kotlin.limits` overrides (#55).
- Added Swift (`.swift`) language support using `tree-sitter-swift` 0.7.4,
  covering functions, methods, `init`/`deinit`, computed properties/accessors,
  `willSet`/`didSet` observers, closures, `if`/`else if`/`else`, `guard`,
  `for`/`while`/`repeat-while`, `switch` cases (excluding `default`),
  `do`/`catch`, ternaries, labeled `break`/`continue`, and `&&`/`||`/`??`
  sequences, with `languages.swift.limits` overrides (#55).
- Added Java (`.java`) language support using `tree-sitter-java` 0.23.5,
  covering concrete methods, constructors, record compact constructors,
  `static` initializers, lambdas, `if`/`else if`/`else`, `for`/enhanced `for`,
  `while`/`do-while`, `switch` statements and expressions (excluding `default`),
  `try`/`try`-with-resources/`catch`, ternaries, labeled `break`/`continue`,
  and `&&`/`||` sequences, with `languages.java.limits` overrides (#55).
- Added C# (`.cs`) language support using `tree-sitter-c-sharp` 0.24.0,
  covering concrete methods, constructors, destructors, operators, local
  functions, property/indexer accessors and expression-bodied members, lambdas,
  anonymous methods, `if`/`else if`/`else`, `for`/`foreach`/`while`/`do`,
  `switch` statements and expressions (excluding `default` and unguarded `_`),
  `try`/`catch`, ternaries, `goto`, and `&&`/`||`/`??`/`??=` sequences, with
  `languages.csharp.limits` overrides (#55).
- Added C (`.c`) and C++ (`.cc`, `.cpp`, `.cxx`, `.h`, `.hh`, `.hpp`, `.hxx`)
  language support using `tree-sitter-c` 0.24.2 and `tree-sitter-cpp` 0.23.4,
  covering functions, inline and out-of-line C++ methods/destructors/operators,
  lambdas, `if`/`else if`/`else`, `for`/range-`for`/`while`/`do`, `switch`
  `case` labels (excluding `default`), `try`/`catch`, ternaries, `goto`, and
  `&&`/`||` (plus C++ `and`/`or`) sequences, with `languages.c.limits` and
  `languages.cpp.limits` overrides (#55).
- Added Ruby (`.rb`) language support using `tree-sitter-ruby` 0.23.1,
  covering methods, singleton methods, stabby lambdas (`->`), `if`/`elsif`/
  `else`/`unless`, postfix `if`/`unless`/`while`/`until`/`rescue` modifiers,
  `for`/`while`/`until`, `case`/`when` and `case`/`in` pattern matching
  (excluding `else`), `begin`/`rescue`, ternaries, and `&&`/`||`/`and`/`or`/
  `&&=`/`||=` sequences, with `languages.ruby.limits` overrides (#55).
- Added PHP (`.php`) language support using `tree-sitter-php` 0.25.2,
  covering functions, concrete methods, anonymous and arrow functions,
  `if`/`elseif`/`else if`/`else`, `for`/`foreach`/`while`/`do`, `switch` cases
  and PHP 8 `match` arms (excluding `default`), `try`/`catch`, ternaries and
  Elvis `?:`, `goto`, and `&&`/`||`/`and`/`or`/`??`/`??=` sequences, with
  `languages.php.limits` overrides (#55).

## Validation

- <What was actually run, and where its evidence lives. Nothing aspirational.>

## Known limits

- On Unix, POSIX extended ACLs on the old binary are not preserved across
  `talanton update` atomic replacement (owner, group, and permission bits are
  preserved without setuid/setgid).
- In `tree-sitter-bash` 0.25.1, bare `for`, `while`, `until`, and `case`
  function bodies without enclosing `{ ... }` or `( ... )` do not produce a
  `function_definition` node and are not measured, and single `=` inside test
  expressions has lower precedence than `&&`/`||`/`-a`/`-o` (#55).
