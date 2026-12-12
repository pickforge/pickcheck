# PickCheck <version>

<One paragraph on what this release is for.>

## Changes

- Added Shell (`.sh`, `.bash`) language support using `tree-sitter-bash` 0.25.1,
  covering function definitions (including attached redirects and heredocs),
  `if`/`elif`/`else`, loops (`for`, `select`, C-style `for`, `while`, `until`),
  `case` arms (excluding bare `*` wildcards), arithmetic ternaries, command
  lists (`&&`, `||`), and test/arithmetic boolean expressions (`&&`, `||`, `-a`,
  `-o`), with `languages.shell.limits` overrides (#55).

## Validation

- <What was actually run, and where its evidence lives. Nothing aspirational.>

## Known limits

- In `tree-sitter-bash` 0.25.1, bare `for`, `while`, `until`, and `case`
  function bodies without enclosing `{ ... }` or `( ... )` do not produce a
  `function_definition` node and are not measured, and single `=` inside test
  expressions has lower precedence than `&&`/`||`/`-a`/`-o` (#55).
