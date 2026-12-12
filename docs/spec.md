# Pickforge Talanton — specification v1

Pickforge Talanton (`talanton`) was formerly named PickCheck (and before 0.3.0,
`complexity-gate`). During the `0.x` compatibility window (at least 6 months and
through all `0.x` releases until `v1.0.0`), the `pickcheck` CLI alias,
`.pickcheck.json` fallback, and existing `~/.pickforge/pickcheck/` state
directory remain supported without silent migration. Pre-0.3.0 `complexity-gate`
files are neither read nor migrated.

One static binary that measures function complexity with tree-sitter and blocks
coding agents from finishing while the functions they
changed exceed the limits. No external linters. Manual counting by a model is
never an accepted measurement.

This document is the contract. Implementation, tests, and the harness installer
package follow it; deviations are reported in the PR, not decided silently.

## Non-goals

- Exact parity with ESLint, clippy, radon, gocyclo, or DCM. We are deterministic
  and at least as strict as those tools on the golden fixtures; small counting
  differences are expected and documented per language.
- Replacing repo-level CI gates (ESLint/clippy). Those stay; this is the
  agent-side gate.

`talanton` measures how hard code is to *read*. It does not enforce policy.
Rules of the form "this API is banned", "errors must be typed", "no `any`", or
"no `unwrap()`" belong to clippy, ESLint, oxlint, and `dart analyze`, which
already own them, resolve types, and see the whole program. Such rules need
per-language allowlists and cross-file resolution that a single-file syntactic
analyzer cannot provide honestly, so they stay out of scope even when the
underlying problem is real.

The test budget (`talanton tests`) is a size measure of the repository: test
lines against source lines, held under a ceiling the repository sets. It is
not a policy rule about APIs, and it does not judge whether a test is good,
covers anything, or should exist.

## Metrics (per function)

| Metric | Definition | Default limit |
|---|---|---|
| `complexity` | cyclomatic: `1 + decision points` in the function body, excluding nested functions | off (`null`); see Cognitive complexity |
| `cognitive` | cognitive complexity: flow breaks weighted by nesting (see below) | 15 |
| `depth` | max nesting of control-flow constructs (see below), nested functions reset to 0 | 4 |
| `lines` | lines from the function's first to last line inclusive, minus blank lines and comment-only lines (every non-whitespace byte inside comment nodes); nested functions included | 100 |
| `params` | declared parameters; a destructuring pattern counts as 1; receiver/`self`/`this` excluded | 6 |
| `bool_ops` | max short-circuit boolean operators in a single expression (see below) | 3 |
| `widget_depth` | Dart only: max nesting of widget constructors in a `build` method (see below) | 7 |

A violation is `value > limit`. A `null` limit turns that metric's check off. Test files (see config) are exempt from `lines`
only.

### Decision points (common rules)

Each of the following adds 1:

- `if`, `else if` / `elif` (a bare `else` adds 0)
- every loop: `for`, `for-in/of`, `while`, `do-while`, Rust `loop` and `while let`, Python comprehension `for`
- every non-default `case`/arm in `switch` / `match` / Go `select` / Shell `case` / Kotlin `when`; `default`, `_`, `*`, and bare `else` arms add 0
- every `catch` / `except` clause (a `finally` adds 0)
- every conditional expression: ternary `a ? b : c`, Python `x if c else y`, comprehension `if` filter
- every short-circuit boolean operator: `&&`, `||`, `??`, Kotlin `?:`, Python `and`/`or`, Shell `test` `-a`/`-o`, and the assignment forms `&&=`, `||=`, `??=`
- Rust `if let`, `let … else` (counted as an `if`)

Not counted: optional chaining `?.`, Rust `?`, null assertions, `finally`,
`else`, default arms, `assert`, default parameter values, `try` itself.

### Depth

Constructs that open a level: `if`/`else` bodies, loops, `switch`/`match`, `try`
(the `try` body and every `catch`/`except`/`finally` body sit at the same level,
as in ESLint `max-depth`), Python `with`. An `else if` / `elif` chain stays at the level
of its first `if`. Conditional expressions and boolean operators do not add depth.
A nested function starts again at 0 and its body does not contribute to the
enclosing function's depth.

### Boolean operator density

`bool_ops` measures the widest single boolean expression in a function, not the
function's total. A function can sit far below the `complexity` limit and still
contain one opaque five-clause condition; cyclomatic spreads those operators
across the whole function, this metric does not.

A *boolean chain root* is a short-circuit boolean operator node (the same
operators the decision-point rules list: `&&`, `||`, `??`, Kotlin `?:`, Python `and`/`or`,
Shell `test` `-a`/`-o`, and the assignment forms `&&=`, `||=`, `??=`) whose parent is not itself one of
those operators. For each chain root, count every short-circuit boolean operator
in its subtree, not descending into nested function or closure bodies or into
conditional expressions.
`bool_ops` is the maximum over all chain roots in the function; a function with
no boolean operator scores 0.

Parenthesised grouping does not break a chain: `a && (b || c)` is one chain of
2. A conditional expression does break one, because a ternary is not a boolean
operator: in `(a && b) ? (c || d) : e` the two chains score 1 each.

Nested functions are measured separately, as with every other metric.

### Widget depth

`widget_depth` applies only to Dart, and only to methods named `build`. Every
other function scores 0. The existing `depth` metric counts control flow, so a
`build` method with no branching can nest ten visual layers and stay green;
this metric measures that nesting.

A *constructor-like node* is:

- a `const_object_expression` or `new_expression`; or
- a `constructor_invocation` whose type starts with an ASCII uppercase letter; or
- a call/invocation whose callee is an identifier whose first character is an
  ASCII uppercase letter (`Column(...)`); or
- a call/invocation whose callee is a member/selector expression whose leftmost
  identifier starts with an ASCII uppercase letter (`Theme.of(...)`).

Leading underscores are trimmed before the uppercase test, so a private widget
(`_Card(...)`, idiomatic for sub-widgets in a single file) counts like any
other.

A call whose callee subtree contains another call is a method chain, not a new
layer: `Text('x').animate().fadeIn()` counts once, and
`Container(child: Text('x')).animate()` counts two. Without this rule every
chain link would add a layer, which would penalise `flutter_animate` and
extension-method styles for nesting they do not create.

One known undercount, inherent to the pinned grammar: for an arrow-bodied
builder the grammar strands the returned widget inside the closure body while
its arguments dangle on an outer call, so that widget itself is not counted
(`Builder(builder: (c) => Wrapper(child: Center(child: Text('x'))))` scores 3,
where the block-bodied equivalent scores 4). The error is one-sided and
lenient, which is the safe direction for a gate.

Counting the whole expression tree would inflate the score with value
constructors — `EdgeInsets.all`, `BorderRadius.circular`, `BoxDecoration`,
`TextStyle` — which are configuration, not visual nesting. Roughly a fifth of
constructor-like nodes in a typical Flutter corpus are such values. Depth is
therefore carried only through *widget slots*:

- every positional argument of a constructor-like node; and
- every named argument whose name is in the widget-slot list below; and
- collection elements (`children: [...]`) and the bodies of closures passed
  into either of the above (`itemBuilder: (c, i) => ...`).

Widget-slot argument names:

`child`, `children`, `body`, `appBar`, `title`, `subtitle`, `leading`,
`trailing`, `icon`, `content`, `actions`, `bottomNavigationBar`,
`floatingActionButton`, `drawer`, `endDrawer`, `flexibleSpace`, `bottom`,
`header`, `footer`, `label`, `prefix`, `suffix`, `prefixIcon`, `suffixIcon`,
`separator`, `placeholder`, `builder`, `itemBuilder`, `separatorBuilder`.

Starting at 0, increment on entering a constructor-like node reached through a
widget slot, and report the maximum reached on any path. Do not descend into
nested *named* function declarations; do descend into closures passed to widget
slots. A named argument whose label is not a widget slot (`padding:`, `decoration:`,
`style:`, `duration:`) is not counted and its subtree is not traversed for this
metric. This test is applied to every named argument encountered during the
walk, not only to the arguments of a recognised constructor: the Dart grammar
leaves the argument list dangling for arrow-bodied builders
(`builder: (c) => Foo(padding: ...)`), so filtering only at the constructor
would let those subtrees through.

This is deliberately a syntactic proxy. Without type resolution the analyzer
cannot prove that `Foo(...)` returns a `Widget`; the slot restriction is what
keeps the proxy honest. Calibrated against 258 Flutter `build` methods (ConstruApp, 3d_portfolio,
pickarena): median 4, p90 6, p95 7, max 10. The default of 7 fails 6 methods
(2.3%) — the genuine outliers; a limit of 6 would fail 23 (8.9%) and 5 would
fail 48 (18.6%). Both the uppercase rule and the slot list are part of
this contract — changing either changes every score, so they change only with a
fixture update.

### Cognitive complexity

`cognitive` scores how hard a function's control flow is to follow. It follows
SonarSource's Cognitive Complexity (G. Ann Campbell, white paper version 1.7)
with the deviations listed at the end of this section. Where `complexity`
counts paths, `cognitive` counts breaks in the reading flow and charges more
for each one the deeper it sits. A `switch` or `match` costs 1 however many
arms it has, so a flat 30-arm dispatch scores 1. Fifty-four sequential guard
clauses still score 54, because each guard is its own break; that function is
a table or a loop waiting to happen, and failing it is intended.

The metric has its own traversal beside the one behind `complexity`; neither
reuses the other's classification. The walk starts at the function body with a
nesting level of 0 and adds increments of two sizes:

| Construct | Adds | Nesting inside it |
|---|---|---|
| structural: `if`, every loop, `switch` / `match` / `select`, each catch handler, conditional expression, Dart collection `if` / `for` | 1 + current nesting | raised by 1 for its body parts |
| structural, flat: Python comprehension `for` / `if` clause | 1 + current nesting | unchanged |
| `else if` / `elif` | 1 | its consequence sits at the chain's level + 1 |
| `else` | 1 | its body sits at the chain's level + 1 |
| labeled `break` / `continue`, Go `goto` | 1 | unchanged |
| boolean sequence | 1 | unchanged |

Nothing else increments or raises nesting. In particular `try`, `finally`,
`default` and `_` arms, case and arm guards themselves, unlabeled `break` and
`continue`, `return`, `throw`, Go `fallthrough` and `defer`, Python `with`,
`?.`, Rust `?`, and blocks (`async`, `unsafe`, bare braces) add 0 and leave the
nesting level alone. Boolean operators inside a guard still count as sequences.

Header rule. The parts of a structural construct that run before control
enters it stay at the construct's own nesting level: the condition of an `if`
or `while`, a loop's initializer, condition, update, pattern, and iterable, a
`switch` or `match` subject, and a conditional expression's condition. The
rest (bodies, cases, arms with their guards, both branches of a conditional
expression) sits one level deeper. A `try` body and a `finally` body stay at
the level of the `try`; only handler bodies are raised, and each handler is
itself a structural increment at the level of the `try`.

`else if` chains. An `if` is an `else if` when it is the alternative of
another `if`, directly or through the grammar's `else_clause` wrapper. It adds
a flat 1, takes the nesting level of the first `if` in the chain, and its
consequence sits one level deeper than that. Any other statement after `else` is a
plain `else`: flat 1, with its statement at the chain's level + 1. An unbraced
`else for (...)` is therefore `else` (+1) followed by a loop scored as
structural at the chain's level + 1, never an `else if`.

Boolean sequences. The operators are the ones `bool_ops` counts: `&&`, `||`,
`??`, Kotlin `?:`, Python `and` / `or`, Shell `test` `-a` / `-o`, and the assignment forms `&&=`, `||=`, `??=`. A
binary short-circuit operator node adds 1 unless its nearest ancestor, looking
through `parenthesized_expression` nodes only, is a binary short-circuit
operator node with the same operator. A run of like operators therefore costs 1
and every change of operator costs 1 more: `a && b && c` scores 1,
`a && b || c` scores 2, `a && (b && c)` scores 1, and `a && !(b && c)` scores 2
because the negation ends the run. An assignment form adds 1 and never
continues a run. The operator comes from the grammar's operator token or node
kind, so an operator inside a string literal adds nothing.

Nested functions. A nested function, closure, or lambda is scored on its own
from nesting 0, and nothing inside it counts toward the enclosing function.

Worked example:

```js
function visit(items) {                   // cognitive
  for (const x of items) {                // +1  loop, nesting 0
    if (x.a && x.b) {                     // +2  if, nesting 1; +1 sequence
      continue;                           //  0  unlabeled
    } else if (x.c) {                     // +1  else if
      try { save(x); } catch (e) {        // +3  handler, nesting 2
        log(e ? e.message : x);           // +4  conditional, nesting 3
      }
    }
  }
}                                         // total 12
```

#### Rule tables

Node kinds are those of the grammar versions pinned in `Cargo.toml`. A header
field not named here is the set of children that precede the construct's first
body part.

JavaScript, TypeScript, TSX, and Svelte `<script>` blocks:

| Rule | Node kinds |
|---|---|
| structural | `if_statement`, `for_statement`, `for_in_statement`, `while_statement`, `do_statement`, `switch_statement`, `catch_clause`, `ternary_expression` |
| header | `condition`, `initializer`, `increment`, `left`, `right` of loops; `value` of `switch_statement`; `condition` of `ternary_expression` |
| else if / else | `if_statement` inside the `else_clause` of an `if_statement` / any other `else_clause` |
| labeled jump | `break_statement`, `continue_statement` with a `label` field |
| sequence | `binary_expression` with operator `&&`, `\|\|`, `??`; `augmented_assignment_expression` with `&&=`, `\|\|=`, `??=` |

Dart:

| Rule | Node kinds |
|---|---|
| structural | `if_statement`, `if_element`, `for_statement`, `for_element`, `while_statement`, `do_statement`, `switch_statement`, `switch_expression`, `conditional_expression`; each catch handler: every `block` child of `try_statement` other than its `body` field, which covers `on T {}`, `catch (e) {}`, and `on T catch (e) {}` |
| header | children before `consequence` of `if_statement`; `condition` of `if_element`; children before `body` of `for_statement` and `for_element`; `condition` of `while_statement` and `do_statement`; `condition` of switches; first named child of `conditional_expression` |
| else if / else | `if_statement` in the `alternative` field of an `if_statement`, or `if_element` in the `alternative` field of an `if_element` / any other `alternative` of either |
| labeled jump | `break_statement`, `continue_statement` with an `identifier` child |
| sequence | `logical_and_expression`, `logical_or_expression`, `if_null_expression` (the node kind is the operator); `assignment_expression` with `??=` |
| guard, adds 0 | the expression after the anonymous `when` token in `switch_statement_case` and `switch_expression_case`; the grammar has no guard node |

Rust:

| Rule | Node kinds |
|---|---|
| structural | `if_expression` (including `if let`), `for_expression`, `while_expression` (including `while let`), `loop_expression`, `match_expression`, `let_declaration` with an `alternative` field (`let ... else`, whose `alternative` block is its body and adds no separate `else`) |
| header | `condition` of `if_expression` and `while_expression`; `pattern` and `value` of `for_expression` and `let_declaration`; `value` of `match_expression` |
| else if / else | `if_expression` inside the `else_clause` of an `if_expression` / any other `else_clause` |
| labeled jump | `break_expression`, `continue_expression` with a `label` child |
| sequence | `binary_expression` with operator `&&`, `\|\|`; a `let_chain` (`if let Some(a) = x && let Some(b) = y`), whose `&&` tokens are anonymous children, adds 1 for its whole run of `&&`, and a `binary_expression` operand inside it follows the normal rule, so `if let Some(a) = x && (b \|\| c)` scores 2 for sequences |
| guard, adds 0 | `condition` field of `match_pattern` |

Macro invocations are opaque token trees in the grammar and add nothing.

Python:

| Rule | Node kinds |
|---|---|
| structural | `if_statement`, `for_statement`, `while_statement`, `match_statement`, `except_clause`, `conditional_expression`; `for_in_clause` and `if_clause` inside a comprehension, which take the comprehension's nesting and raise it for nothing in the comprehension |
| header | `condition` of `if_statement`, `elif_clause`, `while_statement`; `left` and `right` of `for_statement`; `subject` of `match_statement`; the middle child of `conditional_expression` (`a if cond else b`) |
| else if / else | `elif_clause` / `else_clause` in the `alternative` of an `if_statement` |
| not counted | `else_clause` of a loop or `try`, whose body stays at the level of the loop body or `try` body |
| sequence | `boolean_operator` with operator `and`, `or` |
| guard, adds 0 | `if_clause` in the `guard` field of `case_clause` |

Go:

| Rule | Node kinds |
|---|---|
| structural | `if_statement`, `for_statement`, `expression_switch_statement`, `type_switch_statement`, `select_statement` |
| header | `initializer` and `condition` of `if_statement`; children before `body` of `for_statement`; `initializer`, `value`, `alias` of switches |
| else if / else | `if_statement` in the `alternative` field of an `if_statement` / a `block` there |
| labeled jump | `break_statement`, `continue_statement` with a `label_name` child; every `goto_statement` |
| sequence | `binary_expression` with operator `&&`, `\|\|` |

A tagless `switch` is still one structural increment, like any other.

Shell:

| Rule | Node kinds |
|---|---|
| structural | `if_statement`, `for_statement`, `c_style_for_statement`, `while_statement`, `case_statement`, `ternary_expression` |
| header | children before `then` of `if_statement` and `elif_clause`; `variable` and `value` of `for_statement`; `initializer`, `condition`, `update` of `c_style_for_statement`; `condition` of `while_statement`; `value` of `case_statement`; `condition` of `ternary_expression` |
| else if / else | `elif_clause` / `else_clause` |
| sequence | `list` with `&&`, `\|\|`; `binary_expression` with `&&`, `\|\|`, `-a`, `-o` |

Kotlin:

| Rule | Node kinds |
|---|---|
| structural | `if_expression`, `for_statement`, `while_statement`, `do_while_statement`, `when_expression`, `catch_block` |
| header | `condition` of `if_expression`; children other than `control_structure_body` of `for_statement`, `while_statement`, `do_while_statement`; `when_subject` of `when_expression`; children other than `statements` of `catch_block` |
| else if / else | `if_expression` inside the `alternative` `control_structure_body` of an `if_expression` / any other `alternative` there |
| labeled jump | `jump_expression` with `break@` or `continue@` (`return@` adds 0) |
| sequence | `conjunction_expression` (`&&`), `disjunction_expression` (`\|\|`), `elvis_expression` (`?:`) |
| guard, adds 0 | `guard_condition` inside `when_entry` |

Swift:

| Rule | Node kinds |
|---|---|
| structural | `if_statement`, `guard_statement` (`if`), `for_statement`, `while_statement`, `repeat_while_statement` (`do`), `switch_statement`, `catch_block`, `ternary_expression` |
| header | `condition` of `if_statement`, `guard_statement`, `while_statement`, `repeat_while_statement`, `ternary_expression`; `item`, `collection`, and `where_clause` of `for_statement`; `expr` of `switch_statement`; `error` and `where_clause` of `catch_block` |
| else if / else | `if_statement` after the `else` child of an `if_statement` / any other branch (or empty `else {}`) there |
| labeled jump | `control_transfer_statement` with `break` or `continue` and a `result` label (`return` and `throw` add 0) |
| sequence | `conjunction_expression` (`&&`), `disjunction_expression` (`\|\|`), `nil_coalescing_expression` (`??`) |

Java:

| Rule | Node kinds |
|---|---|
| structural | `if_statement`, `for_statement`, `enhanced_for_statement` (`for`), `while_statement`, `do_statement` (`do`), `switch_expression` (`switch`), `catch_clause`, `ternary_expression` |
| header | `condition` of `if_statement`, `while_statement`, `do_statement`, `switch_expression`, `ternary_expression`; `init`, `condition`, and `update` of `for_statement`; `value` of `enhanced_for_statement` |
| else if / else | `if_statement` in `alternative` of an `if_statement` / any other `alternative` |
| labeled jump | `break_statement` and `continue_statement` with an `identifier` child |
| sequence | `binary_expression` with `&&` or `\|\|` |

C#:

| Rule | Node kinds |
|---|---|
| structural | `if_statement`, `for_statement`, `foreach_statement` (`for`), `while_statement`, `do_statement` (`do`), `switch_statement` (`switch`), `switch_expression` (`switch`), `catch_clause`, `conditional_expression` (`ternary`) |
| header | `condition` of `if_statement`, `while_statement`, `do_statement`, `conditional_expression`; `initializer`, `condition`, and `update` of `for_statement`; `left` and `right` of `foreach_statement`; `value` of `switch_statement`; subject expression (first named child) of `switch_expression`; `catch_declaration` and `catch_filter_clause` of `catch_clause` |
| else if / else | `if_statement` in `alternative` of an `if_statement` / any other `alternative` |
| flat | `goto_statement` (`goto`) |
| sequence | `binary_expression` with `&&`, `\|\|`, or `??`; `assignment_expression` with `??=` |

C:

| Rule | Node kinds |
|---|---|
| structural | `if_statement`, `for_statement`, `while_statement`, `do_statement` (`do`), `switch_statement` (`switch`), `conditional_expression` (`ternary`) |
| header | `condition` of `if_statement`, `while_statement`, `do_statement`, `switch_statement`, `conditional_expression`; `initializer`, `condition`, and `update` of `for_statement` |
| else if / else | `if_statement` inside `else_clause` / any other `else_clause` |
| flat | `goto_statement` (`goto`) |
| sequence | `binary_expression` with `&&` or `\|\|` |

C++:

| Rule | Node kinds |
|---|---|
| structural | `if_statement`, `for_statement`, `for_range_loop` (`for`), `while_statement`, `do_statement` (`do`), `switch_statement` (`switch`), `catch_clause`, `conditional_expression` (`ternary`) |
| header | `condition` of `if_statement`, `while_statement`, `do_statement`, `switch_statement`, `conditional_expression`; `initializer`, `condition`, and `update` of `for_statement`; `initializer` and `right` of `for_range_loop` |
| else if / else | `if_statement` inside `else_clause` / any other `else_clause` |
| flat | `goto_statement` (`goto`) |
| sequence | `binary_expression` with `&&`, `\|\|`, `and`, or `or` |

Ruby:

| Rule | Node kinds |
|---|---|
| structural | `if`, `unless` (`if`), `if_modifier` (`if`), `unless_modifier` (`if`), `for`, `while`, `while_modifier` (`while`), `until` (`while`), `until_modifier` (`while`), `case` (`switch`), `case_match` (`switch`), `rescue` (`catch`), `rescue_modifier` (`catch`), `conditional` (`ternary`) |
| header | `condition` of `if`, `unless`, `if_modifier`, `unless_modifier`, `while`, `while_modifier`, `until`, `until_modifier`, `conditional`; `pattern` and `value` of `for`; `value` of `case` and `case_match`; `body` of `rescue_modifier` |
| else if / else | `elsif` / `else` in `alternative` of `if` or `unless` |
| sequence | `binary` with `&&`, `\|\|`, `and`, or `or`; `operator_assignment` with `&&=` or `\|\|=` |

PHP:

| Rule | Node kinds |
|---|---|
| structural | `if_statement`, `for_statement`, `foreach_statement` (`for`), `while_statement`, `do_statement` (`do`), `switch_statement` (`switch`), `match_expression` (`match`), `catch_clause`, `conditional_expression` (`ternary`) |
| header | `condition` of `if_statement`, `while_statement`, `do_statement`, `switch_statement`, `match_expression`, `conditional_expression`; `initialize`, `condition`, and `update` of `for_statement`; non-`body` children of `foreach_statement` |
| else if / else | `else_if_clause` or `else_clause` containing an `if_statement` / any other `else_clause` in `alternative` of `if_statement` |
| flat | `goto_statement` (`goto`) |
| sequence | `binary_expression` with `&&`, `\|\|`, `and`, `or`, or `??`; `augmented_assignment_expression` with `??=` |

Svelte `<template>`. Block structure is scored from the Svelte grammar,
independently of the script rules:

| Rule | Node kinds |
|---|---|
| structural | `if_statement`, `each_statement`, `await_statement` |
| nesting | every child of those statements other than the start tag sits one level deeper; inside `else_if_block` and `else_block`, the `else_if_start` / `else_start` tag and its `condition` stay at the statement's level and the block's other children sit one level deeper, like the statement's own body |
| else if / else | `else_if_block` / `else_block`, flat 1 each, in both `{#if}` and `{#each}` |
| adds 0 | `then_block`, `catch_block`, `key_statement`, which also leave nesting alone |

An `{#await}` block is one structural increment for all its branches, like a
`switch` over the promise's states. The `{#each}` grammar puts the content
after `{:else}` beside the `else_block` rather than inside it; it still sits one
level deeper by the first nesting rule.

Template expressions are scored from these `svelte_raw_text` nodes only: the
`condition` of `if_start` and `else_if_start`, the `identifier` of
`each_start`, the text of `await_start` and `key_start`, the content of every
`expression` node (element content and attribute values), and the text of
`{@const}`, `{@html}`, and `{@render}` tags. Bindings are not scored: the
`parameter` of `each_start`, `then_start` and `catch_start` bindings, and
snippet parameters. Each scored text is wrapped as
`function expression() { return (<text>); }`, the expression wrapper of
`complexity` and `bool_ops`, whatever the text's role, parsed with the
component's script grammar (TypeScript when a
`<script lang="ts">` is present, otherwise JavaScript), and scored with the
JavaScript rules at the nesting level of its enclosing block, so an `{#if}`
condition sits at the block's own level and an expression in its body one level
deeper. Nodes inside an `ERROR` subtree add nothing, so an `{#await p then v}`
text that does not parse as an expression scores 0. Functions inside template
expressions are not reported on their own, so their bodies count toward the
enclosing template unit at that same level instead of being excluded.

Each template unit (see Svelte) is scored on its own from nesting 0. A
top-level block unit's own `{#if}`, `{#each}`, or `{#await}` is a structural
increment at nesting 0. A `{#snippet}` unit's contents start at nesting 0, and
a snippet inside another unit adds nothing to that unit, like a nested
function. The root `<template>` unit scores the expressions outside every other
unit.

#### Deviations from the white paper

Nested functions are scored separately and do not raise nesting in the
enclosing function; the paper nests lambdas into their parent. Keeping every
metric on the same function boundary matters more here than matching the paper,
and callback-heavy code would otherwise be charged twice. The one exception is
a function inside a Svelte template expression, which is never reported on its
own and so counts toward its template unit without raising nesting.

Recursion is not counted. The paper adds 1 per method in a recursion cycle,
which needs call resolution. A single-file syntactic pass cannot tell a
self-call from a same-named method on another receiver and cannot see indirect
cycles, so any answer it gave would be a guess.

Boolean sequences follow the parse tree rather than the token stream. The two
agree on the paper's examples, but `a || b && c || d` scores 2 here where a
token reading gives 3, because `b && c` is one operand of a single `||` run.

`??` and the logical assignment forms count as sequences, matching `complexity`
and `bool_ops`. The paper does not cover these constructs, which are defined
above: Rust `loop`, `while let`, `let ... else` (scored as an `if`), and let
chains; Dart `on T` handlers and collection `if` / `for`; Python comprehension
clauses; Go `select` and `goto`; and Svelte template blocks.

#### Limits and rollout

`cognitive` defaults to 15 and applies to every language, including Svelte
template units, and to test files. It is configured like every other metric
(`limits.cognitive`, `languages.<name>.limits.cognitive`), reported with
`metric` set to `cognitive`, and leaves the JSON shape and exit codes unchanged.

`cognitive` replaces `complexity` as the default gate. `complexity` is still
measured, but its default limit is `null`, so it fails nothing unless a user or
repo config sets a number (`"limits": {"complexity": 15}` restores the old
gate). Existing repo overrides of `complexity` therefore turn the check back on
for that repo and can be removed. The release notes call out the change, since
a new default gate can fail existing code on upgrade.

Measured on 32,805 functions across 19 repositories of the corpus behind issue
#6: `complexity` 15 fails 118 functions and `cognitive` 15 fails 220. 27 stop
failing, most of them flat dispatch, and 129 start, because they nest
conditions that cyclomatic counting could not see. A `complexity` backstop was
considered and dropped: at 40 it would fail only two functions that pass
`cognitive`, and both are single boolean chains that `bool_ops` already fails.

### Function identification

Functions are: function declarations, methods, constructors, getters/setters,
arrow functions, closures/lambdas, Python `def`/`async def`, Rust `fn` and
closures, Go `func` and function literals, Dart functions/methods/closures,
Shell function definitions, Kotlin functions/methods/constructors/initializers/getters/setters/lambdas,
Swift functions/methods/initializers/deinitializers/computed properties/accessors/observers/closures,
Java methods/constructors/compact constructors/static initializers/lambdas,
C# methods/constructors/destructors/operators/local functions/accessors/expression-bodied properties and indexers/lambdas/anonymous methods,
C function definitions,
C++ functions/methods/constructors/destructors/operators/lambdas,
Ruby methods/singleton methods/lambdas,
PHP functions/methods/property hooks/anonymous functions/arrow functions.

Names:

- named function/method → `name`; methods → `Type.name` when the type is known.
  The type is the enclosing class, Dart mixin, extension, or extension type,
  Python class, Rust `impl` target, Go receiver, Kotlin class/object/companion object,
  Swift class/struct/enum/actor/extension/protocol, Java class/interface/enum/record/annotation type,
  C# class/struct/interface/record/enum, C++ class/struct (out-of-line C++ definitions keep `Class::name`),
  Ruby class/module, or PHP class/interface/trait/enum
- anonymous assigned to a binding → the binding name (`const handler = () => …` → `handler`; `foo: () => …` → `foo`)
- anonymous otherwise → `<anonymous>`
- Svelte template → `{#if}`, `{#each}`, `{#await}`, `{#snippet name}`, and the
  root `<template>` (synthetic units; see Svelte)

Each function is reported once with its own metrics. Nested functions are reported
separately; their decisions and depth are excluded from the parent, their lines
are included in the parent's `lines`.

## Languages (v1)

| Language | Extensions | Grammar |
|---|---|---|
| JavaScript | `.js .mjs .cjs .jsx` | tree-sitter-javascript |
| TypeScript | `.ts .mts .cts` | tree-sitter-typescript (typescript) |
| TSX | `.tsx` | tree-sitter-typescript (tsx) |
| Svelte | `.svelte` | tree-sitter-svelte-ng (or equivalent) + TS grammar for `<script>` |
| Dart | `.dart` | tree-sitter-dart |
| Rust | `.rs` | tree-sitter-rust |
| Python | `.py .pyi` | tree-sitter-python |
| Go | `.go` | tree-sitter-go |
| Shell | `.sh .bash` | tree-sitter-bash |
| Kotlin | `.kt .kts` | tree-sitter-kotlin-sg |
| Swift | `.swift` | tree-sitter-swift |
| Java | `.java` | tree-sitter-java |
| C# | `.cs` | tree-sitter-c-sharp |
| C | `.c` | tree-sitter-c |
| C++ | `.cc .cpp .cxx .h .hh .hpp .hxx` | tree-sitter-cpp |
| Ruby | `.rb` | tree-sitter-ruby |
| PHP | `.php` | tree-sitter-php |

Anything else → `UNVERIFIED`. Grammar versions are pinned in `Cargo.toml`;
`doctor --coverage` (below) reports node kinds that look like control flow but are
not classified, so a grammar upgrade that introduces new syntax is visible.

### Svelte

- `<script>` and `<script context="module">` / `<script module>` blocks are
  the `script_element` nodes of the Svelte syntax tree, so a `<script>` inside
  an HTML comment is not measured. The content of each element, from the end
  of its start tag to the start of its end tag, is parsed with the TypeScript
  grammar when its start tag has a `lang` attribute of `ts` or `typescript`,
  otherwise with the JavaScript grammar. Functions inside are reported
  normally with their real line numbers in the `.svelte` file. As in Svelte, a
  `</script>` end tag ends the script even inside a string. A string such as
  `"</scripts>"` can make the grammar split the content into `raw_text` and an
  `ERROR` node, which the content range still covers, or leave the `<script>`
  start tag outside any `script_element`. Such a script is not measured, and
  the file is `UNVERIFIED` (`script block could not be parsed`).
- The template is split into synthetic units, so a report points at a block
  rather than at line 1 and scales with the block, not the file:
  - each top-level `{#if}`, `{#each}`, or `{#await}` block is a unit named
    after its tag (`{#if}`) at the line of its opening tag. It includes its
    `{:else if}`, `{:else}`, `{:then}`, and `{:catch}` branches and every block
    nested inside it. Top-level means outside any other template unit;
    elements and `{#key}` blocks are transparent.
  - each `{#snippet name(…)}` is a unit named `{#snippet name}` at its opening
    line, wherever it appears. Its contents, including the blocks inside it,
    count toward the snippet and are excluded from the enclosing unit, like a
    nested function.
  - the root `<template>` unit at line 1 holds expressions outside any other
    unit.
- Every unit starts at complexity 1. Decision points are `{#if}`,
  `{:else if}`, `{#each}`, `{#await}`, `{:catch}`, and the boolean / ternary
  operators inside `{…}` expressions, counted in the unit that contains them.
  Expressions are all `svelte_raw_text` nodes, bindings included: `{#each}`
  parameters and keys, `{:then}` and `{:catch}` values, and snippet
  parameters. `cognitive` scores only the subset listed under Cognitive
  complexity. Each text is parsed with the component's script grammar inside
  a function, in the position that its role in the Svelte tree gives it. The
  role comes from the parent kind and field of the `svelte_raw_text` node:

  | Text | Parent | Wrappers, in order |
  |---|---|---|
  | snippet parameters | `snippet_start` | parameters |
  | `{:then}` and `{:catch}` values | `then_start`, `catch_start` | parameters |
  | `{#each}` binding: pattern, index, key | `parameter` of `each_start` | parameters, expression |
  | `{@const}` declaration | `const_tag` | declaration |
  | spread attribute (`{...props}`) | `attribute_name` | spread |
  | conditions, the `{#each}` list, `{#await}` and `{#key}` text, element content, attribute values, `{@html}`, `{@render}`, `{@debug}` | `if_start`, `else_if_start`, `each_start`, `await_start`, `key_start`, `expression`, `html_tag`, `render_tag`, `debug_tag` | expression |
  | any other parent | | expression, parameters, declaration |

  The wrappers are `function expression() { return (<text>); }` (expression),
  `function expression(<text>) {}` (parameters),
  `function expression() { const <text>; }` (declaration), and
  `function expression() { return [<text>]; }` (spread, because a spread
  parses only as an array element). The first wrapper whose tree has no
  `ERROR` or `MISSING` node is scored. When none parses cleanly, the
  error-recovered tree of the expression wrapper is scored, or that of the
  spread wrapper for a spread. So an `{#each}` binding with a key, such as
  `item, i (item.id)`, is read as an expression, and so is an inline
  `{#await p then v}` or `{#await p catch e}`, where the promise and the
  binding share one text. Each `ternary_expression`
  and each short-circuit operator node (`&&`, `||`, `??`, `&&=`, `||=`, `??=`)
  adds 1, including inside a function in the expression and inside an `ERROR`
  subtree of a recovered tree; `bool_ops` takes its chains from the same
  tree. Operator characters inside a string, a regular expression, or a
  comment are not operator nodes.
  Depth follows `{#if}`/`{#each}`/`{#await}` nesting within a unit, so a block
  unit has depth at least 1; snippets and `{#key}` add no depth. Template
  units are exempt from `lines` and `params`.
- Style blocks are ignored.

### Per-language notes (record any others found during implementation here)

- Rust: `match` arms count individually for `complexity` (a 20-arm `match` on an
  enum is 20). `cognitive` scores the same `match` 1, and `complexity` is off
  by default, so large dispatch matches no longer need repo overrides.
- Go: no ternary; `switch` with no tag counts each `case`; `select` counts each
  `case`.
- Python: `match` `case` arms count; `case _` does not. Comprehension `for` and
  `if` each count. `with` adds depth but no complexity.
- Dart: `switch` statements and switch expressions count each case; `??`, `??=`
  count; `?.` does not; cascade `..` does not.
- Svelte: `tree-sitter-svelte-ng` 1.0.2 is compatible. It exposes template
  expression contents as `svelte_raw_text`, so block structure comes from the
  grammar, and boolean/ternary classification parses only those expression
  nodes with the script grammar and classifies the resulting node kinds.
- JS/TS: matches ESLint `complexity` rule semantics (including `??` and logical
  assignment); `max-depth` semantics for depth; `max-lines-per-function` with
  `skipBlankLines` + `skipComments` for lines.
- Shell: measures `function_definition` units (top-level script statements
  outside a function are not units). Attached function redirects (both direct
  `redirect` fields on `function_definition` and enclosing `redirected_statement`
  wrappers for heredocs or multiple redirects) are measured with the function
  and included in its span. Shell functions do not declare parameters in their
  signature, so `params` is always `0`. `while_statement` covers `while` and
  `until`; `for_statement` covers `for` and `select`; `c_style_for_statement`
  covers `for ((...))`. Every `case_item` counts for `complexity` except a bare
  `*` wildcard arm (multi-pattern arms like `*|foo)` and quoted `"*"` count).
  Short-circuit operators cover command lists (`&&`, `||`) and test/arithmetic
  `binary_expression` (`&&`, `||`, `-a`, `-o`); note that `tree-sitter-bash`
  0.25.1 gives single `=` lower precedence than `&&`/`||`/`-a`/`-o` inside test
  expressions. An `if` inside an `else` clause is a nested `if`, not an `elif`.
  Known pinned-grammar limit: `tree-sitter-bash` 0.25.1 parses `{ ... }`,
  `( ... )`, `(( ... ))`, `[ ... ]`, `[[ ... ]]`, and `if ... fi` as function
  bodies; bare `for`, `while`, `until`, or `case` bodies without enclosing
  `{ ... }` or `( ... )` do not produce a `function_definition` node and are
  not measured.
- Kotlin: measures concrete `function_declaration`, `secondary_constructor`
  (with a `{ ... }` body), `anonymous_initializer` (`init`), `getter` and
  `setter` (with bodies), `anonymous_function`, and `lambda_literal` units;
  bodyless abstract/interface signatures, modifier-only accessors (`private
  set`), and bodyless delegating constructors are skipped. `when_entry` arms
  count for `complexity` when they carry a `when_condition` (`else` adds 0);
  Kotlin 2.1 `guard_condition` clauses add 0 themselves while scoring any
  boolean operators inside them. Elvis `?:` counts as a short-circuit operator;
  safe calls `?.` and not-null assertions `!!` do not. `if_expression`,
  `when_expression`, and `try_expression` break a `bool_ops` chain just like
  conditional expressions in other languages. Default parameter values are
  excluded from the function body walk. Labeled `break@label` and
  `continue@label` add 1 to `cognitive`; labeled `return@label` adds 0.
- Swift: measures `function_declaration`, concrete `init_declaration`,
  `deinit_declaration`, shorthand `subscript_declaration`, shorthand
  `computed_property`, `computed_getter`, `computed_setter`, `computed_modify`,
  `willset_clause`, `didset_clause`, and `lambda_literal` units; protocol
  requirements and bodyless accessors are skipped. `guard_statement` counts as
  an `if` (single structural increment, no extra `else` charge) and opens
  depth. `switch_entry` counts for `complexity` when it carries a
  `switch_pattern` (`default` and `fallthrough` add 0). `do_statement` opens
  depth only when it has a `catch_block` (bare `do { ... }` blocks add 0 depth
  and 0 cognitive). Single-element unnamed `tuple_expression` nodes act as
  parenthesised grouping for `bool_ops` and `cognitive`, while `if_statement`
  and `switch_statement` expressions break outer `bool_ops` chains. Default
  parameter values, optional chaining `?.`, and force unwraps `!` are not
  counted; comma-separated `if`/`guard` condition clauses share one `if`
  decision while any `&&`/`||`/`??` inside them still counts.
- Java: measures concrete `method_declaration`, `constructor_declaration`,
  `compact_constructor_declaration`, `static_initializer` (named `static`), and
  `lambda_expression` units; abstract and interface methods without a body are
  skipped, and bare instance initializer blocks are not separate units. Explicit
  `receiver_parameter` (`Type this`) is excluded from `params`, while
  `spread_parameter` (`Type... args`) counts as one parameter. `switch_expression`
  covers both switch statements and switch expressions, breaks outer `bool_ops`
  chains, and counts each `case` `switch_label` for `complexity` (`default` adds
  0); `try_statement` and `try_with_resources_statement` open `depth` while
  `finally_clause` and `assert_statement` add 0.
- C#: measures concrete `method_declaration`, `constructor_declaration`,
  `destructor_declaration` (named `destructor`), `operator_declaration` and
  `conversion_operator_declaration` (named `operator`), `local_function_statement`,
  concrete `accessor_declaration` (`get`/`set`/`init`/`add`/`remove`),
  expression-bodied `property_declaration` and `indexer_declaration` (named `this`),
  `lambda_expression`, and `anonymous_method_expression` units; abstract,
  interface, extern, partial, and bodyless auto-accessor declarations are skipped.
  `params` parameter arrays count as one parameter and default parameter values
  are excluded from the body walk. `switch_statement` counts each `case`
  `switch_section` (`default` adds 0); `switch_expression` breaks outer `bool_ops`
  chains and counts each `switch_expression_arm` except an unguarded `_` discard.
  `??` and `??=` count as boolean operators, while null-conditional `?.` / `?[]`,
  `finally_clause`, and `using_statement` add 0; `goto_statement` adds flat 1 to
  `cognitive`.
- C: measures `function_definition` units (skipping forward prototypes). A sole
  unnamed `void` parameter (`int f(void)`) counts as 0 parameters; `void *p`
  counts as 1. Pointer- and function-pointer-returning declarators resolve to
  the function's own name and parameter list. `case_statement` counts for
  `complexity` when its `value` field is present (`default:` adds 0),
  preprocessor `#if`/`#elif` condition expressions are excluded while branch
  bodies are measured, and `goto_statement` adds flat 1 to `cognitive`.
- C++: parses `.cc`, `.cpp`, `.cxx`, `.h`, `.hh`, `.hpp`, and `.hxx` (`.h`
  headers use the C++ grammar so both C and C++ headers parse cleanly). Measures
  concrete `function_definition` units (including constructor function-try-blocks,
  skipping `= default` and `= delete`) and `lambda_expression` units. Default
  parameter values and preprocessor `#if`/`#elif` condition expressions are
  excluded from the body walk; a sole unnamed `void` parameter counts as 0. Both
  `&&`/`||` and the ISO C++ alternative tokens `and`/`or` count as boolean
  operators; `try_statement` opens `depth`, `catch_clause` adds complexity and
  cognitive nesting, and `goto_statement` adds flat 1 to `cognitive`.
- Ruby: measures `method`, `singleton_method`, and `lambda` (`->`) units; blocks
  (`do ... end` and `{ ... }`) stay inside their enclosing method so iterator
  branches contribute to the method that owns them. Default parameter values are
  excluded from the body walk (including empty-bodied methods). `if`/`elsif`/
  `unless`, postfix `if`/`unless`/`while`/`until`/`rescue` modifiers, `for`,
  `while`, `until`, `case` (`when` arms, `else` adds 0), `case ... in` pattern
  matching (`in_clause` arms; unguarded `_` and `else` add 0), `rescue`, and `?:` ternaries are
  counted; `begin` opens `depth` only when paired with a `rescue` (`ensure` adds
  0). `&&`, `||`, `and`, `or`, `&&=`, and `||=` count as boolean operators,
  single-expression `parenthesized_statements` preserve boolean chains, and
  `if`/`unless`/`case`/`case_match`/ternary expressions break outer `bool_ops`
  chains.
- PHP: measures `function_definition`, concrete `method_declaration` and
  `property_hook`, `anonymous_function`, and `arrow_function` units; abstract
  and interface declarations without a body are skipped. Constructor property
  promotion parameters and variadic parameters each count as 1 parameter, and
  default parameter values are excluded from the body walk. Both `elseif`
  (`else_if_clause`) and two-word `else if` share the `if_statement` depth and
  score flat `+1 else if`. Case-insensitive `and`/`or` keywords are classified
  by their grammar operator token kinds alongside `&&`, `||`, `??`, and `??=`.
  `switch_statement` counts each `case_statement` (`default_statement` adds 0);
  `match_expression` breaks outer `bool_ops` chains and counts each
  `match_conditional_expression` (`match_default_expression` adds 0). `&&`, `||`,
  `and`, `or`, `??`, and `??=` count as boolean operators; nullsafe `?->`,
  `finally_clause`, and unlabeled `break`/`continue` add 0; `goto_statement` adds
  flat 1 to `cognitive`.

## CLI

Primary binary: `talanton`. The compatibility alias `pickcheck` ships alongside
it (kept for at least 6 months and through all `0.x` releases until `v1.0.0`)
so existing agent hook configurations continue working without interruption;
`pickcheck hook *`, `--format json`, and `--format sarif` emit zero deprecation
text.

```
talanton [--color auto|always|never] check [--changed] [--base <ref> [--fail-on <statuses>]] [--verbose|--summary] [--format text|json|sarif] [--config <path>] [paths…]
talanton [--color auto|always|never] explain <file>[:<line>] [--function <name>] [--format text|json] [--config <path>]
talanton [--color auto|always|never] tests [--base <ref> [--fail-on <statuses>]] [--format text|json] [--config <path>] [path]
talanton hook claude
talanton hook codex
talanton hook cursor
talanton hook grok
talanton init
talanton [--color auto|always|never] doctor [--coverage]
talanton update [--check]
talanton --version
```

### Terminal styling (`--color`)

Text output uses the Marble and Ember palette when writing to an interactive
terminal: ember (`#FF7A1A`) on `FAIL` labels, over-limit `explain` verdicts,
and `error:` prefixes; marble (`#E9E6DF`) on `PASS` labels and the `doctor`
header; and muted (`#8B8B93`) on `WARN`, `UNVERIFIED`, `DETAILS` / `EXPLAIN`
hints, `nesting` labels, `base` summary lines, `doctor` labels, and `note:`
lines. Stripping ANSI SGR sequences always produces the exact plain text output.

`--color` accepts `auto` (default), `always`, and `never`:

- `auto` enables styling only when the target stream (stdout or stderr) is a
  TTY, `NO_COLOR` is unset or empty, and `TERM` is not `dumb`.
- `always` enables styling on text streams even when piped.
- `never` disables styling unconditionally.
- `hook` commands, `--format json`, and `--format sarif` always emit plain text
  regardless of `--color`.

### `check`

- With `paths`: check those files/directories (directories recurse, honoring
  only `.gitignore` files inside the Git repository and config `ignore` globs;
  global Git ignore files such as `core.excludesFile`, `.git/info/exclude`,
  `.ignore` files, and ignore files above the repository root never hide
  files).
- With `--changed`: only functions touched by the working-tree diff against `HEAD`
  (staged + unstaged) plus untracked files in full. Paths are resolved against
  the repository root (`git rev-parse --show-toplevel`), so the result is the same
  from any cwd inside the repository; reported paths are relative to the cwd. A function is "touched" when
  its line span intersects the post-image range of any added/modified hunk. Pure
  deletions touch nothing. Outside a Git repository, or with no `HEAD`, `--changed`
  exits 2 with a short error and does not scan. Hook mode
  (`hook claude|codex|cursor|grok`) remains nonblocking: it prints a
  `note: hook skipped` line, emits no block, and a Stop resets the loop counter.
  The changed file set comes straight from Git: `git diff HEAD` post-image paths
  (which already include tracked files that a later `.gitignore` rule covers)
  plus untracked files from `git ls-files --others --exclude-standard`; config
  `ignore` applies before any language lookup, so ignored paths never appear as
  `UNVERIFIED`. Explicit paths are resolved as the file system resolves them
  before intersecting: symbolic links in the directory part are followed, then
  `.` and `..` apply. A link to a file keeps its own name, which is the path
  Git lists and the one that selects the language. Every other existing path
  gets the name the file system stores, so a Windows short name or another
  letter case matches. A path whose directory does not exist is normalized
  lexically first. The working directory and
  the repository root are resolved the same way, so config lookup, `ignore`
  globs, and report paths follow the real directories.
  Non-UTF-8 diff output is decoded lossily; hunk headers are ASCII. Git is invoked with
  `--no-ext-diff --no-textconv --find-renames`, external diff, textconv, fsmonitor, and hooks
  disabled, and `GIT_DIR`/`GIT_WORK_TREE`/`GIT_EXTERNAL_DIFF`/`GIT_CONFIG_*`
  removed from its environment. Rename detection is explicit so a renamed file
  reports only the functions its edits touch, whatever `diff.renames` says.
  The hunk diff also passes `--text`, so a `-diff` or `binary` attribute or a
  NUL byte never hides the changed lines of a file.
- With `--base <ref>`: the same as `--changed`, which it implies, but the diff
  starts at the merge base of `<ref>` and `HEAD` instead of `HEAD`, so branch
  commits count together with staged, unstaged, and untracked work. This is the
  three-dot rule of a pull request diff: a branch stacked on another branch and
  checked against it reports only its own functions. The ref is resolved with
  `git rev-parse --verify <ref>^{commit}` and then `git merge-base <commit> HEAD`,
  and the resulting commit replaces `HEAD` in `git diff`. A ref starting with
  `-`, a ref that names no commit, or no merge base (for example in a shallow
  clone) exits 2 with a short error and does not scan; it never falls back to
  `HEAD`. When a criss-cross history has several merge bases, Git's choice is
  used. Hooks diff against the session base instead (see Hook sessions).
- `--changed` and explicit `paths` together: intersection (changed functions within
  those paths).
- Text output for explicit paths is detailed by default, one line per violation,
  sorted by file then line. `--verbose` selects the same output explicitly and
  never prints passing functions. With `--changed` or `--base`, `--verbose` requires at least
  one explicit file and rejects directories:

```
FAIL src/auth.ts:42 authenticate  complexity 18 > 15
FAIL src/auth.ts:42 authenticate  depth 5 > 4
UNVERIFIED src/Foo.zig  no grammar for .zig
```

  When at least one listed violation has metric `cognitive`, the detailed
  output ends with the line `EXPLAIN pickcheck explain <file>:<line>`, with
  those literal placeholders (see `explain`). The summary and JSON outputs
  never print it.

- Text output for `--changed` is summarized by default. `--summary` requests the
  same output for explicit paths. It reports total failing files, functions,
  violations, and unverified files; lists failing paths before unverified paths;
  caps the combined list at 20 paths; reports the omitted count; and ends with a
  scoped `DETAILS` command, which repeats `--base <ref>` when given. Clean output
  is empty and never prints `PASS`:

```
FAIL 2 changed files, 3 functions, 4 violations
UNVERIFIED 1 changed file
FAIL src/auth.ts  2 functions, 3 violations
FAIL src/order.ts  1 function, 1 violation
UNVERIFIED src/Foo.zig  no grammar for .zig
DETAILS pickcheck check --changed --verbose <file>
```

  `--summary` and `--verbose` conflict with each other and with `--format json`
  and `--format sarif`.

- Output `json` (path fields such as `file` always use `/` separators on every
  OS, relative to the same base as text output; text output keeps native path
  separators):

```json
{
  "version": "0.2.1",
  "checked": 12,
  "violations": [
    {"file": "src/auth.ts", "line": 42, "function": "authenticate",
     "metric": "complexity", "value": 18, "limit": 15}
  ],
  "unverified": [{"file": "src/Foo.zig", "reason": "no grammar for .zig"}]
}
```

- Output `sarif` (available on `check` only) writes a SARIF 2.1.0 document
  (`"$schema": "https://json.schemastore.org/sarif-2.1.0.json"`,
  `"version": "2.1.0"`) with one run:
  - `tool.driver` identifies `Pickforge Talanton` (`version`, `informationUri`) and
    declares one rule per metric (`talanton/complexity`, `talanton/cognitive`,
    `talanton/depth`, `talanton/lines`, `talanton/params`,
    `talanton/bool_ops`, `talanton/widget_depth`).
  - `results` holds one entry per violation with `ruleId` (`talanton/<metric>`),
    `ruleIndex`, `level` (`"error"` when the violation fails the run,
    `"warning"` when `--fail-on` turns it into `WARN`), `message.text`,
    `locations[0].physicalLocation` (`artifactLocation.uri` as an RFC 3986 URI
    reference with `/` separators on every OS, relative to the Git repository
    root inside a repository or to `cwd` outside Git, with percent-encoded path
    segments, no leading `./`, and `file://` URIs preserving Windows drives and
    UNC authorities for files outside that root; `region.startLine` at
    the function's 1-based line), and `properties` (`function`, `metric`,
    `value`, `limit`, plus under `--base`: `status`, `base_metrics`, and
    `limits` in the same shapes as `--format json`).
  - `invocations` holds `[{"executionSuccessful": true}]`, and `run.properties`
    carries `checked`, `unverified`, `notes`, and (under `--base`) `base` and
    `fail_on`.
  - Clean runs emit `"results": []` and exit 0. Exit codes match `text` and
    `json`.

  The repository root ships a composite GitHub Action (`action.yml`) that
  installs a pinned PickCheck release binary (verified against its release
  `.sha256` file or an explicit `sha256` input, and checked with `--version`),
  runs `pickcheck check --base <base> --fail-on <fail-on> --format sarif`,
  uploads the SARIF file to GitHub Code Scanning when `upload-sarif` is
  `'true'`, and exits with PickCheck's exit code. Runtime errors (exit 2) fail
  immediately without uploading a SARIF file.

- Exit codes: `0` no violations; `1` at least one violation; `2` usage or runtime
  error (bad config, unreadable path). `UNVERIFIED` alone never fails. With
  `--fail-on`, only violations whose status is in the fail set count (see
  Baseline).
- `UNVERIFIED` is emitted for a file that is explicitly named on the command
  line, or that has a known source-code extension with no grammar (`.scala .lua
  .zig .m .mm .ex .exs .hs .clj .pl .r`), or that cannot be decoded as UTF-8,
  or that has a unit the scan left out. Non-source files found while walking a directory
  (`.md`, `.json`, `.toml`, images, …) are skipped silently. A file that cannot
  be read never aborts the scan.
- A unit is left out when its syntax subtree is more than 3,000 levels high
  (`syntax nesting too deep to measure`). A function's subtree includes its
  nested functions. A Svelte template unit's subtree leaves out scripts,
  styles, and the units inside it, and each template expression in it counts
  as its own subtree, from the highest node of the parsed text, without the
  levels its wrapper adds. A Svelte script can also be left out (see Svelte). The other
  units of the file are measured and reported as usual, so a file can be listed
  under both `FAIL` and `UNVERIFIED`. A file with both reasons lists them
  joined by `; `. The `pickcheck` binary measures on a 64 MiB stack, which
  holds any unit within this limit. A library caller of
  `parse_source` or `scan` gets that guarantee only inside
  `on_measurement_stack`. Known limits: a Svelte file with millions of nested
  template literals still overflows the stack inside the grammar's scanner,
  before any tree exists (#66), and deeply nested Svelte elements (thousands of
  nested tags) spend seconds inside `tree-sitter-svelte-ng`'s parser before
  PickCheck walks the tree.

### Baseline (`--base`)

With `--base`, every violation is also compared with the same function at the
merge base, so a caller can tell new or worsened debt from debt the branch only
touched. Explicit paths combined with `--base` restrict the changed set as usual
and still compare. Checks without `--base` never compare and keep the output
above unchanged. Hooks compare inside a session (see Hook sessions).

Base content:

- The merge base is resolved once. The same commit is used for the diff, for
  every base read, and for JSON `base.commit`.
- Base content is read only for files with at least one violation. The base
  path of a file is its old path when the diff renames it (the `--name-status`
  rename map), otherwise the same path. Untracked files and files the base does
  not contain have no base, without a note.
- The base content is read with `git ls-tree` (using `:(top,literal)` pathspecs
  so paths with colons work on Windows) and `git cat-file --batch`, with the
  same Git hardening as the diff, so no textconv or filter runs.
- The base content is measured with the grammar of the base path, the same way
  as a current file, including recovered syntax errors. Limits and exemptions
  are never applied at the base; status compares measured values, so a limit
  change in the diff never looks like a code change.
- A base file that cannot be read, is not UTF-8, has no grammar for its base
  path, or fails to parse has no base, and the report adds
  `note: <path> has no readable base; its functions count as new`, where
  `<path>` is the reported path.
- A unit that the scan leaves out, such as one too deep to measure, still
  takes part in matching at either revision, with its name and span. It keeps
  its place among units of the same name and still owns the anonymous units
  inside it. A unit paired with a base unit that was left out counts as
  unpaired. This adds no note.

Matching, per file, runs over every unit of both complete files, before any
filtering by touched spans or violations, and ownership follows the syntax tree
rather than line spans:

- Units named anything but `<anonymous>` match by reported name (`Type.name`
  for methods, the Svelte unit names), at any nesting level. When a name occurs
  more than once at either revision, occurrences pair in source order and the
  extras stay unpaired. A renamed function does not match its old name.
- An `<anonymous>` unit belongs to its innermost enclosing named unit, at any
  depth through other anonymous units, or to the file when none encloses it.
  A named unit that was left out still owns its anonymous units, so a closure
  inside it never pairs with a closure of another owner.
  The file owner is paired whenever the file has a base. Anonymous units pair
  in source order when their owner is paired and has the same number of
  anonymous units at both revisions.

Status is decided per violation, in this order:

1. `new`: the file has no base, or the function is unpaired, unless the next
   case applies.
2. `unmatched`: the function is an anonymous unit whose owner is paired but has
   a different number of anonymous units at the base.
3. Otherwise the violated metric is compared with its value in the paired base
   unit: `worsened` when higher, including a value that was within its limit
   there; `improved` when lower; `unchanged` when equal.

Violations of one function can differ: a one-line edit that raises `cognitive`
fails as `worsened` while the function's untouched `lines` violation stays
`unchanged`.

`--fail-on <statuses>` takes a comma-separated subset of `new`, `worsened`,
`unmatched`, `improved`, and `unchanged`, default all five, so exit codes match
the output above unless it is given. Unknown or empty values, or `--fail-on`
without `--base`, exit 2. Exit 1 needs at least one violation whose status is in
the fail set; violations outside it are reported but never fail.

Text output under `--base` labels a violation `FAIL` when its status is in the
fail set and `WARN` otherwise, and every detailed line ends with the status,
plus `from <base value>` when the base value differs:

```
FAIL src/auth.ts:42 authenticate  cognitive 18 > 15  worsened from 16
FAIL src/auth.ts:90 refresh  params 7 > 6  new
WARN src/auth.ts:42 authenticate  lines 140 > 100  unchanged
WARN src/legacy.ts:12 notify  cognitive 22 > 15  improved from 25
```

The summary prints totals for `FAIL`, then `UNVERIFIED`, then `WARN`, and lists
paths in the same order. A file with both kinds of violation is listed under
`FAIL` with its failing functions and violations and again under `WARN` with
its warned ones, and a function can count in both. Every listed row counts
toward the 20-path cap, and the omitted count counts rows. The `DETAILS`
command is printed whenever a row is listed and repeats `--fail-on` when given.
A run with only warnings exits 0 and still prints its summary. A mixed run:

```
FAIL 1 changed file, 2 functions, 2 violations
WARN 2 changed files, 2 functions, 2 violations
FAIL src/auth.ts  2 functions, 2 violations
WARN src/auth.ts  1 function, 1 violation
WARN src/legacy.ts  1 function, 1 violation
DETAILS pickcheck check --base origin/main --fail-on new,worsened,unmatched --verbose <file>
```

JSON under `--base` adds top-level `base` (`ref` as given and the full
merge-base `commit`) and `fail_on`, the effective fail set, all five when
defaulted. Each violation gains `status`, `base_metrics` (every metric's value
in the paired base unit, or `null` for `new` and `unmatched`), and `limits`
(every metric's effective limit for that function, `null` when the check is off
or does not apply, as with a test file's `lines`, a Svelte template unit's
`lines` and `params`, or `widget_depth` outside a Dart `build` method).
Violations outside the fail set stay in `violations`, and the other fields are
unchanged. An excerpt:

```json
{
  "base": {"ref": "origin/main", "commit": "4f1c2e9a7b3d5e6f8091a2b3c4d5e6f708192a3b"},
  "fail_on": ["new", "worsened", "unmatched"],
  "violations": [
    {"file": "src/auth.ts", "line": 42, "function": "authenticate",
     "metric": "lines", "value": 140, "limit": 100, "status": "unchanged",
     "base_metrics": {"complexity": 19, "cognitive": 16, "depth": 3,
                      "lines": 140, "params": 2, "bool_ops": 1, "widget_depth": 0},
     "limits": {"complexity": null, "cognitive": 15, "depth": 4, "lines": 100,
                "params": 6, "bool_ops": 3, "widget_depth": null}}
  ]
}
```

### `explain`

`explain` prints where a unit's `cognitive` score comes from: one line per
increment, recorded by the same walk that produces the score, so the
increments always sum to `cognitive`. It reports and never gates.

Selection:

- `<file>:<line>` selects every unit that starts at that line, or else the
  innermost unit (smallest byte span) whose lines contain it.
- `--function <name>` selects every unit with that reported name, in source
  order.
- Units are always printed in source order (start byte), also when several
  start on one line.
- When a line or name matches measured units and also units `check` left out,
  it explains the measured units; the `note:` line names the units left out.
- A line inside a measured unit that sits inside a unit left out selects the
  measured unit. A line where only a unit left out starts selects no unit.
- Giving both is a usage error.
- With neither, it selects every unit whose `cognitive` exceeds its effective
  limit. When none does, the text output prints
  `no unit in <file> exceeds the cognitive limit` to stderr, the JSON output
  prints its document with `"units": []`, and both exit 0.
- When the whole argument names an existing file, it is the file, even when it
  ends in `:<digits>`. Otherwise the text after the last `:` is the line. An
  editor position `<file>:<line>:<column>` is also accepted when
  `<file>:<line>` names no existing file; the column is ignored.
- In a Svelte file, a line of a top-level `<script>` or `<style>` element that
  no function contains selects no unit.

Effective limits come from the same config resolution `check` uses for that
file, including `--config`, the language override, and test-file exemptions.

Text output, per unit, a header and then the increments in source order. Units
are separated by a blank line, and columns are aligned:

```
src/auth.ts:42 authenticate  cognitive 12 <= 15
  43  +1  for          nesting 0
  44  +2  if           nesting 1
  44  +1  sequence &&
  46  +1  else if
  47  +3  catch        nesting 2
  48  +4  ternary      nesting 3
```

The header reads `cognitive <value> > <limit>` when over the limit,
`cognitive <value> <= <limit>` when within it, and `cognitive <value>` when the
limit is off. Each row gives the file line, the amount added, the construct,
and, for increments that depend on nesting, the nesting level they paid for.
Lines are real file lines, also in Svelte `<script>` blocks and in template
expressions.

Constructs are a fixed vocabulary chosen from node kinds (see Rule tables):
`if`, `else if`, `else`, `for`, `while`, `do`, `loop`, `switch`, `match`,
`select`, `catch`, `ternary`, `let else`, `comprehension for`,
`comprehension if`, `labeled break`, `labeled continue`, `goto`, `sequence`
followed by its operator (`sequence &&`, `sequence ||`, `sequence ??`,
`sequence ?:`, `sequence and`, `sequence or`, `sequence -a`, `sequence -o`,
`sequence &&=`, `sequence ||=`, `sequence ??=`), and for Svelte templates `{#if}`, `{:else if}`, `{:else}`,
`{#each}`, `{#await}`. Every catch handler, including a Dart `on T` block and
a Python `except`, is `catch`; every conditional expression is `ternary`; a
Dart collection `if` / `for` is `if` / `for`.

Output `json`; `file` uses `/` separators on every OS, and `metrics` and
`limits` use the same shapes as `base_metrics` and `limits` under `--base`. Each
increment adds `column`, the 1-based byte column where its node starts in the
file, also in Svelte `<script>` blocks and template expressions. A sequence
starts at its operator token, and an `else` or `else if` at its `else` keyword.
`nesting` is `null` for flat increments:

```json
{
  "version": "0.6.0",
  "file": "src/auth.ts",
  "units": [
    {"function": "authenticate", "line": 42, "cognitive": 12, "limit": 15,
     "metrics": {"complexity": 7, "cognitive": 12, "depth": 3, "lines": 11,
                 "params": 1, "bool_ops": 1, "widget_depth": 0},
     "limits": {"complexity": null, "cognitive": 15, "depth": 4, "lines": 100,
                "params": 6, "bool_ops": 3, "widget_depth": null},
     "increments": [
       {"line": 43, "column": 3, "add": 1, "construct": "for", "nesting": 0},
       {"line": 44, "column": 5, "add": 2, "construct": "if", "nesting": 1},
       {"line": 44, "column": 13, "add": 1, "construct": "sequence &&",
        "nesting": null},
       {"line": 46, "column": 7, "add": 1, "construct": "else if",
        "nesting": null},
       {"line": 47, "column": 24, "add": 3, "construct": "catch", "nesting": 2},
       {"line": 48, "column": 13, "add": 4, "construct": "ternary", "nesting": 3}
     ]}
  ]
}
```

Exit codes: `0` whenever it explains, whatever the scores. `2` with a one-line
`error:` for a missing or unreadable file, a file with no grammar, a line or
name that matches no unit, a malformed `<file>:<line>` (an empty, non-numeric,
or zero line after an existing file), both a line and `--function`, a line or
name that selects only a unit `check` left out (deeper than 3,000 levels), and a
file whose units `check` all left out, with the `UNVERIFIED` reason. A unit
that is not measured has no increments.

`explain` traces every unit that `check` measures, also in a file that `check`
reports `UNVERIFIED`. For such a file it writes one line to stderr,
`note: <file> is UNVERIFIED: <reason>`, followed by
`, left out <name> at line <line>` for each unit left out, and exits 0. The
reason is the one `check` gives: syntax nesting too deep to measure, or a
Svelte script block that could not be parsed.

### `tests`

`tests` measures the test budget of one directory: how many test lines it
holds per source line. It holds the ceiling `tests.budget.max_ratio` when the
config sets one and only reports otherwise.

Scope and config:

- `path` names one directory. The default is the Git repository root of the
  cwd, or the cwd outside Git. A path that is not a directory exits 2.
- Files are found as `check <dir>` finds them: the walk honors `.gitignore`
  and config `ignore`. Only files whose extension has a grammar count (see
  Languages). Other files are neither counted nor reported. Files inside a
  submodule are left out, at both revisions.
- One config applies to the whole scope: built-in defaults, user config, then
  the nearest `.pickcheck.json` from the scope directory up, or `--config`.
  A `.pickcheck.json` deeper in the scope is not read, so its `ignore` and
  patterns do not apply; run the command on that directory to measure it
  with its own config.
- `ignore` and `tests.patterns` match paths relative to the Git repository
  root of the scope, or outside Git to the nearest directory with a
  `.pickcheck.json`, else the scope.

Measure:

- A line counts when it has at least one non-whitespace character. Comments
  count. A file that is not UTF-8 is decoded lossily. A file that cannot be
  read exits 2.
- `test_lines` is the counted lines of files that match `tests.patterns`, and
  `source_lines` of the other counted files.
- `ratio = test_lines / source_lines`. Without source lines the ratio is
  undefined: `null` in JSON and `n/a` in text.
- The scope is above the ceiling when `ratio > max_ratio`. Equal is not
  above: 29 test lines for 100 source lines pass a ceiling of 0.29. Without
  source lines, any test line is above.
- The measure is by file. Rust unit tests inside a source file
  (`#[cfg(test)] mod tests`) and doctests count as source lines.

With `--base <ref>`, the scope is also measured at the merge base of `<ref>`
and `HEAD`, which is resolved as in `check --base`, with the same errors: a
ref that names no commit, no merge base, or no repository with `HEAD` exits 2.
The base side reads the regular files that the merge-base tree holds inside
the scope with one `git ls-tree` and one `git cat-file --batch`. Links and
submodules are left out. It uses the current config, so the same `ignore`,
patterns, and grammars apply at both revisions. A tracked file that
`.gitignore` covers counts at the base but not in the working tree. The
current side is always the working tree.

Status, decided only when a ceiling is set:

- `ok`: at or below the ceiling, or no ceiling.
- `over`: above the ceiling, without `--base`.
- `new`: above the ceiling, and the base is at or below it.
- `worsened`: the base is above too, and the current ratio is higher.
- `improved`: the base is above too, and the current ratio is lower.
- `unchanged`: the base is above too, with an equal ratio.

Ratios compare exactly, as fractions, so 8/10 and 16/20 are `unchanged`.
`--fail-on` takes a comma-separated subset of `new`, `worsened`, `improved`,
and `unchanged`, default all four. Unknown or empty values, or `--fail-on`
without `--base`, exit 2. `over` always fails.

Text output prints one status line and the counts. The status line reads
`PASS` for `ok`, `FAIL` for a status that fails, and `WARN` for a status
above the ceiling outside the fail set. Ratios have three decimals. With
`--base`, a status line above the ceiling ends with the status, plus
`from <base ratio>` when the ratio differs, and the counts show line deltas
against the base:

```
FAIL tests .  ratio 0.900 > 0.500  worsened from 0.800
source 10 lines, 1 files  +0 lines
tests 9 lines, 1 files  +1 lines
base source 10 lines, tests 8 lines, ratio 0.800
```

Without a ceiling the status line reads `PASS tests .  ratio 0.782, no max_ratio`.

Output `json`; `scope` is relative to the cwd (`.` for the cwd itself) and uses
`/` separators on every OS, `ratio` is unrounded, and `base` is `null` without
`--base`:

```json
{
  "version": "0.6.0",
  "scope": ".",
  "source_lines": 10,
  "test_lines": 9,
  "source_files": 1,
  "test_files": 1,
  "ratio": 0.9,
  "max_ratio": 0.5,
  "status": "worsened",
  "base": {"source_lines": 10, "test_lines": 8, "ratio": 0.8}
}
```

Exit codes: `0` when no status fails, also always without a ceiling; `1` for
`over` or a status in the fail set; `2` for a usage or runtime error.

### `hook claude`

Reads the Claude Code hook JSON from stdin and dispatches on `hook_event_name`:

- `PostToolUse` with `tool_name` `Edit`, `Write`, or `MultiEdit` checks
  `<tool_input.file_path>`: in a session, that file compared with the
  session base (see Hook sessions), otherwise the whole file. On violations
  that block it prints JSON
  `{"decision":"block","reason":"<summary>"}` and exits 0. `<summary>` is the
  `--summary` text report, including its `UNVERIFIED` lines, under the same
  20-path cap; it returns feedback without undoing the edit. No violations
  produce no stdout output. Each unverified file then gets a
  `note: UNVERIFIED <file>  <reason>` line on stderr, at most 20, followed by
  `note: ... <n> more files` when more are omitted. In a session, a run whose
  violations are all `WARN` does not block and writes the same notes.
- `Stop` → in a session, the session's changed set; otherwise
  `check --changed` in `cwd`. On violations that block print the same
  summary, `UNVERIFIED` lines included, in
  `{"decision":"block","reason":"<summary>Fix the listed files, then finish."}`
  and exit 0, which prevents the agent from stopping. Loop guard: consecutive
  blocks per `session_id` are counted in the state directory. The hook blocks at most `hook.max_blocks` times
  (default 3); every later Stop with violations is allowed and prints the compact report
  prefixed with `UNRESOLVED` to stderr, exit 0. Only a clean run resets the
  counter (an `UNRESOLVED` release does not). A Stop that does not block
  writes the same stderr notes for unverified files as `PostToolUse`. State
  file names derive from a sanitized `session_id`, never from a
  toolchain-dependent hash.
- Any other event → exit 0, no output. It still records the session (see
  Hook sessions). Missing optional fields (`session_id`,
  `cwd`) never cause a non-zero exit: `cwd` defaults to the process cwd and a
  missing `session_id` uses an unkeyed counter.
- Never exit non-zero from the hook for gate results; reserve non-zero for
  runtime errors, with a one-line stderr message.

Field names follow the current Claude Code hooks documentation; verify against the
docs during implementation and record the version checked in `docs/hooks.md`.

### `hook codex`

Same semantics, reading the Codex hooks JSON. Codex's event names and output
contract differ; implement the closest equivalents (post-edit feedback, stop
block) per the current Codex hooks documentation and record the mapping and
limitations in `docs/hooks.md`. Where Codex cannot block a stop, the hook must
still return the report as feedback.

### `hook cursor`

Reads Cursor's native hook JSON. `afterFileEdit` checks the top-level
`file_path`; findings are written to stderr because that event is passive.
`stop` checks changed functions when `status` is `completed` and returns a
`followup_message` on violations. Aborted and failed stops are ignored. Both
events write the stderr notes of `hook claude` for unverified files when there
are no violations. The
working directory comes from the first `workspace_roots` entry or
`CURSOR_PROJECT_DIR`.

### `hook grok`

Reads Grok's native camel-case hook JSON. `post_tool_use` checks edits and writes
findings to stderr for the hook annotation. `stop` checks changed functions and
blocks with exit 2 and the report on stderr. Both events write the stderr notes
of `hook claude` for unverified files when there are no violations. The
working directory comes from `workspaceRoot` or `GROK_WORKSPACE_ROOT`.

### Hook sessions

Every hook scopes its gate to the agent session that triggered it. A commit
then does not hide a change from `Stop`, and old debt does not block an edit
that leaves it as it was. `check` does not use sessions.

Session state. The first hook event of a session in a repository records the
`HEAD` commit as the session anchor. Every event, including an event that a
hook does not check, records the file it edits and every file that Git lists
as changed or untracked against `HEAD` at that moment. While a merge,
cherry-pick, revert, or rebase is in progress, an event records only the
file it edits and the unmerged files, because the other changed files come
from that operation. A `MERGE_HEAD`, `CHERRY_PICK_HEAD`, `REVERT_HEAD`,
`rebase-merge`, or `rebase-apply` entry in the Git directory of the work
tree marks such an operation. Paths are relative to
the physical repository root, and the edited path is resolved as the file
system resolves it before it is compared, so an event from a linked working
directory and one from the physical directory share one session. The state lives in the `sessions` directory of
the state directory (see State). Its file names are the sanitized session id
and a key hash: the 64-bit FNV-1a hash, in 16 lowercase hex digits, of the
raw session id, a zero byte, and the physical repository root path. One
session id in two repositories therefore has two anchors, and two ids that
sanitize alike, such as `a/b` and `a:b`, never share state:

- `<session>.<key hash>.anchor` holds the anchor commit and a newline. A hook
  writes it to a new temporary file `<session>.<key hash>.anchor.<pid>-<time>.tmp`
  in the same directory and publishes it with a hard link to the anchor name,
  which fails when the name exists. When several first events race, one link
  wins and the others read its value. The temporary file is removed in every
  case. A reader therefore sees a complete anchor or none, and never waits.
  An anchor is never rewritten.
- `<session>.<key hash>.files` is an append-only log. Each record is a
  newline, the path as a JSON string, and a newline, written by one `write`
  call on a file opened in append mode, so concurrent hooks lose no record.
  A hook appends only the paths that the log does not hold yet. A reader skips
  a record that does not parse, such as a truncated last record, and ignores
  duplicates.

When a hook publishes an anchor, it deletes the state files of every other
session whose newest file is older than 30 days. When an event opens a session
whose anchor file is older than one day, it sets the anchor's modification
time to the current time and keeps its content, so a session in use is not
pruned. A failure to set it is ignored. A state file is a regular
file whose name has one of the three forms above, with a session name that
sanitizing leaves unchanged and a key hash of 16 lowercase hex digits. Pruning
never deletes the files of the current session name, a directory, a link, the
loop counters, or any file with another name.

State failures. Session code is never a reason for a hook to fail. When the
state directory cannot be created or written, the anchor names no full commit
(40 or 64 lowercase hex digits), the log cannot be read, the file system has
no hard links, a Git command that only the session runs fails, or the scan of
the session gate fails, such as on a base config that does not load, also
when only its `hook.fail_on` or `hook.max_blocks` is looked up, the hook
writes one line to stderr that starts with `note: hook session state
unavailable, the hook runs without a session:` and continues as it does
without a session id (see Fallbacks). Its exit code and stdout are then those
of the hook without a session, so an event that the hook does not check still
exits 0 with no output. When the hook without a session id fails too, it
returns its own error without the note. A record in the log that does not
parse is skipped, not a failure. So is a record that is empty, has a NUL
byte, or has a component other than a normal one, such as an absolute path
or `..`. The loop guard keeps its own error behavior.

Notes. Every stderr note that session code writes, the state note above, the
anchor note (see Fallbacks), and the `note: UNVERIFIED` lines, is one write
whose failure is ignored, so a stderr that cannot be written never changes
the exit code or stdout. A
session run that does not block, including one whose violations are all
`WARN`, writes the `note: UNVERIFIED <file>  <reason>` lines of its
unverified files, under the 20-path cap, as a hook outside a session does.
The session comparison pairs units as `--base` does, with the units left out
at either revision taking part, so a unit paired with a left-out base unit is
`new`.

Scope. The base is the merge base of the anchor and `HEAD`. When the anchor
is `HEAD`, the base is `HEAD` and no merge base is computed. The changed set
is the diff from the base to the working tree plus untracked files, as under `--base`, restricted to the
files that the session recorded. Every file that the names diff from the
base lists with a post-image, as added, modified, renamed, copied, or
type-changed, is in the set, also when the hunks show no change in it. A
file that the diff renames stays in the
set when the session recorded its old path. A commit that a merge, a pull, or
a rebase brings in therefore counts only where it touches a recorded file.
`Stop` and an edit event that names no file check the whole set; `Stop`'s hunk
diff scopes itself to the recorded changed files (and their rename sources)
when their count and total pathspec length stay within the caps below, and
otherwise covers the whole tree.
`PostToolUse` checks the edited file in the set, and its diff from the base
covers only that file, its rename source, and the repository configs. Git
finds a rename only between two paths of one diff, so when the base differs
from `HEAD`, the post-edit names diff from the base lists the edited file,
every recorded file that no longer exists, and every `.pickcheck.json`. Past
100 such recorded files, or past 16 KiB of pathspec arguments, it stops looking
and covers the whole tree. An edit of a file outside the repository around `cwd` checks the
whole file, exactly as without a session, because that file has no base. A
file that the names diff lists with a post-image and that is a symbolic
link on disk, a pure rename included, is checked whole with no base, as an
untracked file is, because Git diffs the text of the link and not its
target. An
edited file that exists and is in no diff is checked as a whole file with no
base, as an untracked file is, so its violations are `new` and block with the
default `hook.fail_on`. The exception is a plainly tracked file: `git ls-files
--stage -v` lists exactly one stage-0 entry at that exact path, with the tag
`H` and a regular file mode. Git can hide a change from every diff, as a
clean filter does, so such a file in no diff is compared with the base with
no touched unit, and only its `new`, `worsened`, and `unmatched` violations
remain (see Status). A file that Git ignores, a file of a nested repository or a
submodule, a skip-worktree or assume-unchanged entry, and a symbolic link are
therefore checked whole. So is any file when that `ls-files` fails. A file
outside the diff that the event does not edit is never checked on
`PostToolUse`. On `Stop`, any regular file the session recorded that is missing
from the diff is checked with `git ls-files --stage -v` (in bounded chunks);
those that are plainly tracked (`H`, mode `100644` or `100755`, single stage-0
entry) are added to the compared set with empty hunks so a clean filter in
`.git/config` cannot hide them from `Stop`, while ignored, nested-repository,
submodule, symlink, `skip-worktree`, and `assume-unchanged` files outside the
diff remain excluded from `Stop`.

Git commands. One event runs no Git command twice with the same arguments,
unless a session failure makes it run the gate without a session too.
The repository root, the Git directory, and `HEAD` come from one
`rev-parse`. The commit is its last line. When the two paths hold more
newlines, the root is the longest candidate that contains `cwd` and leaves
an absolute Git directory. Recording runs one `diff --name-status` against `HEAD` and one
`ls-files --others`, and one `ls-files --unmerged` while an operation is in
progress. When the base
is `HEAD`, the names diff against `HEAD` serves as the names diff from the
base. Otherwise one `merge-base` and one names diff from the base follow. The
hunks come from one `diff --unified=0 --text` from the base. Violating files,
whether in a unit that a hunk touches or not, read their base content in a
batch with one `ls-tree` (chunked past 100 paths or 16 KiB) and one
`cat-file --batch`. An edited file that exists
and is in no diff adds one `ls-files --stage`, and on `Stop` recorded regular
files missing from the diff add one batched `ls-files --stage` (chunked past
100 paths or 16 KiB). When at least one file is checked, one `cat-file --batch
--follow-symlinks` (with `-Z` NUL-delimited framing when any path contains a
newline) reads the base config of every directory from each checked file and
from `cwd` up to the root, which serves both the comparison and the base
config. Working-tree configs reached by the event — together with the inherited
user config and any `.pickcheck.json` above the repository root — are
snapshotted once in memory alongside the comparison so a mid-event rewrite
never splits one event across two config states. The second scan of a config
change reads each base content that the first scan read from memory. A
post-edit or `Stop` event with violating files therefore runs at most 9
commands, 10 when an edited file or a recorded `Stop` file is in no diff (plus
extra `ls-tree` or `ls-files` chunks only past 100 paths or 16 KiB). A config
change adds at most 2 when files violate in the second scan alone, and an
operation in progress adds 1.

Status. Every violation in the set is compared with the base, as under
`--base`. Hunks can miss changed lines, for example under an encoding
attribute, so the hunks do not decide alone which units to check. In a file
with a base, every unit is measured. A violation of a unit that a hunk
touches keeps its status. A violation of a unit that no hunk touches is
dropped and not listed when its status is `unchanged` or `improved`, and
kept with any other status.

A unit that no hunk touches pairs first with a base unit of the same text,
one base unit for each such unit. CRLF and LF line ends count as the same
text. The hunks before the unit give the line of the base file where its
first line was. The unit takes the base unit that starts at that line and
has its text, before any other unit pairs by name or position. So an old
unit keeps its base when a change outside it renames it or its owner, also
when a new unit takes the old name. When the diff has hunks whose lines match the two revisions, a unit that no
hunk touches, that has no base unit starting at its base line, and that is not
the surviving tail of a base unit whose leading lines a hunk removed (for
example, because comment marks around it moved) is new code: it neither claims
a base unit by text nor pairs by position. When the diff has no matching hunks,
as when Git hides or transforms a file's lines, a unit that finds no base unit
at its line looks among the base units of its name, or for an `<anonymous>`
unit among the base `<anonymous>` units of its owner.

A unit that lies wholly in the added lines of one hunk is an added unit when
no base unit starts or ends in the lines that the hunk removes. A base unit
is a removed unit when one hunk removes all its lines and no current unit
starts or ends in the lines that the hunk adds. An added unit is no edit of a
base unit that stays, and a removed unit is no base of a unit that stays. So a
unit that no hunk touches never takes a removed unit by its text. An added
unit takes by its text only a removed unit: then the unit moved with its text.
After the units that no hunk touches, an added unit looks among the removed
units of its name or owner.

The units that are left pair as under `--base`, with two limits. For units
with a name, the units that stay pair first with the base units that stay,
and the added units with the removed units. Then the units that are left
pair by name and order alone. For `<anonymous>` units, an added unit and a
removed unit do not pair by position and do not count among the
`<anonymous>` units of their owner. So a unit that the session adds before
an old unit is the new one, also when it is a copy of the old unit, and
also when the session edits the old unit where it is. A unit that grows
where it is does not take the place of a removed unit. Last, a unit that
still has no base unit takes a base unit of the same text that pairs with no
measured unit, whatever its name or owner: a unit that no hunk touches takes
one that stays, and an added unit a removed one. An added `<anonymous>`
unit that takes none is `new`.
Old debt that the session leaves as it was therefore neither blocks nor is
listed, while a change that the hunks miss still counts.

A file with no base, untracked or with no readable base content, is checked
whole. The config key `hook.fail_on` lists the statuses
that block, by default `new`, `worsened`, and `unmatched`. A block reason
lists the other violations as `WARN`, but they never block alone. A run with
only warnings prints nothing and counts as a clean run for the loop guard.
The block reason is the `--base` summary, and its `DETAILS` line names the
base commit and the fail set.

Config. When a config that hooks would read differs from the base, the
session gate scans twice and blocks when either scan blocks. The working-tree lookup walks
from the directory of each checked file, and from `cwd`, up to the repository
root, and stops at the first `.pickcheck.json` that is a file. The session
gate checks only changed entries that are files, and only they start a
lookup. Git lists an untracked nested repository or work tree as its
directory, and a submodule, a dangling link, and a link to a directory are
no files either, so such an entry is neither checked nor starts a lookup. At every directory
that it reaches, the hook compares what the lookup would read there, through
a link too, with the file at the same path in the base commit, read through
links that stay inside the base tree. A config on one side only, or content
that differs, is a change. A config that Git ignores, a skip-worktree entry,
and a changed link target therefore count, as does a name that the file
system matches without regard to case. Content is compared as parsed JSON, so a
line-ending conversion such as `core.autocrlf` is no change; when either side
is not JSON, its bytes are compared. A diff from the base that adds,
edits, deletes, or renames any `.pickcheck.json` is also a change. Both
scans use the same changed set and base. The first scan reads the base
configs: for each checked file the config is the nearest `.pickcheck.json` in
the tree of the base commit, from the file's directory up to the repository
root, and then the working tree above the root. The second scan reads the
working-tree configs, exactly as the hook without a session id does. Each
config gives the limits, `ignore`, the test patterns, and `hook.fail_on` of
its own scan. The user config and the built-in defaults resolve as usual.
`hook.max_blocks` always comes from the base config, so the working tree
cannot lower it. When the first scan blocks, its report is the block reason
and starts with `note: .pickcheck.json changed in this diff; the config comes
from <base>`. Otherwise the report of the second scan is the block reason and
starts with `note: .pickcheck.json changed in this diff; the working-tree
config also applies`. Other scan notes follow the note. When the first scan
blocks, the second does not run, because its result cannot change the
outcome. A run that does not block writes the unverified files of both scans.
When no config differs, the gate scans once with the working-tree configs. A
base link that leaves the repository, dangles, or loops cannot be read: when
a lookup reaches it, the session gate fails (see State failures). So does a
working-tree config that does not load when the second scan runs.

Fallbacks. Outside a Git repository, without `HEAD`, without a session id, or
with unusable session state, hooks behave as they did before sessions. An
edit checks the whole edited file, and `Stop` checks the diff against `HEAD`, where every violation blocks
and the repository config comes from the working tree. Without a session id
nothing is recorded. When the anchor names no commit or has no merge base
with `HEAD`, hooks behave the same way, and a block reason starts with
`note: session anchor <anchor> does not resolve or has no merge base with
HEAD; the hook checks the diff against HEAD`. A run that does not block writes
the same note to stderr, before its `note: UNVERIFIED` lines.

Known limits. A file that a shell command changes and that is committed
before any later hook event is not attributed to the session. An installer
can close this by sending shell tool events to the hook, because every event
records the changed files. An agent that can write to the state directory can
replace its own anchor, and with it the base of its session. An agent that
changes Git's own configuration, for example with a clean filter in
`.git/config`, can hide a file from the diff; `Stop` still checks recorded
plainly tracked regular files (stage-0 `H`, mode `100644`/`100755`) missing
from the diff, so only unrecorded files changed outside edit hooks — or
`skip-worktree`, `assume-unchanged`, ignored, submodule, nested-repository,
and symlink files outside the diff — are not checked by `Stop` (while edit
events still check them whole). A base config that
is committed under another spelling than `.pickcheck.json` is not a config
for the base lookup. Pruning a session that has been idle for 30 days can
race with that session's next event, which then starts the session with a new
anchor. A unit whose text a checkout rewrites, as the `ident` attribute does,
finds no base unit by its text; it then pairs as under `--base`. A changed
file that cannot be measured writes a stderr note and does not block `Stop`. Git decides which lines a hunk adds and removes. When a
unit with the old text of an edited unit stays elsewhere in the file, Git
can show the edited unit as added lines, and an edited `<anonymous>` unit is
then `new`. A unit that moves with its text is `new` when the hunk that
removes its old lines also adds or edits another unit (a current unit starts
or ends in the added lines), as when the session edits the unit beside those
lines or puts another unit in their place; replacing the old lines with plain
statements still pairs by text. The `<anonymous>` units of that hunk can then
be `unmatched`. An `<anonymous>` unit that moves into lines of a hunk that
also removes another unit's first or last line does not take its base unit by
its text; replacing plain statements still pairs by text. It pairs by position
among the `<anonymous>` units of its owner that stay, also across other hunks,
and it is `unmatched` when the counts of its owner differ. Units of one name
pair by that name. So when the session removes or renames a unit, a unit that
takes its name, or a copy of it, can pair with its base unit and be
`unchanged`.

### `init`

Writes `.talanton.json` in the current directory containing the effective
defaults, for repo-level overrides. Refuses to overwrite an existing
`.talanton.json` (exit 2). When a legacy `.pickcheck.json` already exists in the
same directory, `init` leaves it untouched and writes a `note:` line to stderr.

### `doctor`

Prints: binary version, config resolution chain with the effective values, state
directory, the update state (see `update`), and each language → grammar version. `--coverage` additionally lists,
per grammar, node kinds whose name contains `if`, `for`, `while`, `loop`, `match`,
`switch`, `case`, `catch`, `except`, `conditional`, `ternary`, `binary`, or
`logical` that the language table neither counts nor explicitly ignores.

### `update`

Pickforge Talanton never replaces itself on its own. A new version of the gate can fail
code that passed before, so the version changes only when the user runs
`talanton update`.

A release is described by `update.json`, an asset of the GitHub release:

```json
{
  "version": "0.6.0",
  "expires": 1799999999,
  "assets": {
    "pickforge-talanton-x86_64-unknown-linux-gnu.tar.xz": { "size": 3141592, "sha256": "…" }
  }
}
```

The release workflow writes it with `scripts/update-manifest.sh` (setting
`expires` to 90 days ahead by default) and signs it with minisign (Ed25519,
prehashed) as `update.json.minisig`. The public key is a constant of the
binary. The secret key exists only as a secret of the release and manifest
refresh workflows (`.github/workflows/refresh-update-manifest.yml` re-signs
the latest release's `update.json` monthly before `expires` lapses).

`talanton update`:

1. Reads `update.json` of the latest published release. Drafts and prereleases
   are not the latest release.
2. Fetches `update.json.minisig` for the manifest's `v<version>` tag, checks the
   Ed25519 signature over the exact manifest bytes against the built-in public
   key, and requires a valid `expires` timestamp with `now <= expires`. Missing
   or expired manifests are rejected even when `version <= current`, closing
   freeze attacks where an attacker replays an old signed manifest to hide a
   newer release.
3. Stops with `talanton <version> is up to date` unless the manifest names a
   stable version that is strictly newer by SemVer precedence. An equal, older,
   or prerelease version is never installed.
4. Downloads the archive of its own target from that release and checks its
   size and SHA-256 against the manifest.
5. Unpacks the archive into a private folder next to the binary, without the
   file owner that the archive names, and runs the new binary with `--version`
   (bounded by a 5-second timeout covering both process exit and stdout
   collection). It must exit 0 and print `talanton <version>` (or
   `pickcheck <version>` during the compatibility transition).
6. Renames the new binary over the old one and keeps the old one next to it as
   `talanton.prev` (`talanton.exe.prev` on Windows). On Unix the rename is
   atomic, the new binary keeps the owner, the group, and the permission
   bits of the old one, and both the new binary and any copy-fallback `.prev`
   strip setuid and setgid bits. When the owner or the group cannot be kept,
   the mode is 0755. On Windows, an earlier `.prev` is stashed beside `.prev`
   (outside the temporary staging directory) before the swap so a rollback
   restores both binaries and never deletes the backup if rollback itself fails.

It prints `updated talanton <old> to <new>; the previous binary is <path>`.
For a binary inside an npm package it adds one `note:` line, see Limits.
`talanton update --check` does steps 1 to 4, checks that the release has a
build for this platform, and prints
`talanton <new> is available (this is <old>); run 'talanton update'` or the
up-to-date line. Both exit 0, or 2 with a one-line error; a failed update
leaves the old binary in place.

Only one `talanton update` installs at a time. It holds a lock on
`.talanton-update.lock` next to the binary, so the lock covers every user and
every state directory, and a second one exits 2 with
`another talanton update is running`. The empty lock file stays there. Under the lock it reads the version of
the binary on disk with `--version`. When another process already installed a
newer version, that version is the one that a release must beat, so an update
that started earlier never puts an older release back.

Limits:

  - Only a release build updates: the release workflow builds with
    `TALANTON_RELEASE=1` (and `PICKCHECK_RELEASE=1`). Any other binary was built from source, and `update`
    exits 2 for it. `update --check` still works.
  - During the `0.x` compatibility window, releases publish both `pickforge-talanton-<target>` and compatibility bridge `pickcheck-<target>` archives inside the same signed `update.json` (signed with the existing Ed25519 key) so pre-rename `pickcheck update` binaries upgrade seamlessly.
- Downloads run through the system `curl` over HTTPS, and archives unpack with
  the system `tar`; on Windows both are the tools of `%SystemRoot%\System32`.
  The transport is not trusted, the signature is.
- The folder of the binary must be writable. If it is not, the error names it.
- A binary inside an npm package is replaced like any other, and the command
  says so in a `note:` line. A reinstall of the package restores the version
  that the package pins, so a pinned npm version still pins the gate in CI.
- On Unix, POSIX extended ACLs on the old binary are not preserved across
  atomic replacement (accepted platform limitation to keep the binary static
  and free of native ACL library dependencies).
- Standalone native installers (`scripts/install.sh` for Linux/macOS in POSIX
  `sh` and `scripts/install.ps1` for Windows PowerShell) install both `talanton`
  and the `pickcheck` compatibility alias into a user-writable directory without
  Node.js or `sudo`. They require an unexpired `expires` timestamp on `latest`
  installs (and exact version match on pinned `--version` / `-Version`
  installs), verify archive byte size and SHA-256 unconditionally, and verify
  `update.json.minisig` against the embedded public key whenever `minisign` is
  on `PATH` (or fail closed under `--require-signature` / `-RequireSignature`;
  stock Linux/macOS/Windows images do not preinstall `minisign`, while
  subsequent `talanton update` runs verify Ed25519 natively inside the binary).

Notice. After `check`, `explain`, `tests`, and `init` exit without an error, a
release build looks for a newer release at most once in 24 hours, with a
3 second limit per request. When it knows of one, it writes one line to
stderr at most once in 24 hours:

```
note: talanton 0.6.0 is available (this is 0.5.0); run 'talanton update'
```

Stdout and the exit code never change, and a failed lookup is silent. With
`--format json` or `--format sarif` the lookup still runs, but the line waits
for a later run with text output. Commands that run at the same time share one lookup and one
line: the lookup holds a lock on `update-check.lock` in the state directory. A
quiet command (`--format json` or `--format sarif`) that does not get the lock
does nothing; a text command waits briefly (up to 500 ms) for the concurrent
lookup to finish so its notice is not delayed to the next run. `talanton update --check`
counts as a lookup and as the notice of that day. There is no lookup and no
line:

- in `hook` commands, which stay offline;
- when `CI`, `TALANTON_NO_UPDATE_CHECK`, or `PICKCHECK_NO_UPDATE_CHECK` is set to any value that is not
  empty, which includes `0` and `false`;
- in a binary built from source;
- when the state directory cannot be written.

The opt-out is an environment variable and not a config key, so that a
repository cannot turn a request of the user's machine on or off. The lookup
sends the `talanton/<version>` user agent and nothing about the checked code.

`doctor` prints the saved state as `update: <state>`. It makes no request and
prints no notice, so its output never contradicts itself. After a lookup that
got no answer, the state is `the last check got no answer`.

## Configuration

Resolution, later wins, shallow merge per top-level key:

1. built-in defaults (`config.default.json`, embedded)
2. user: `$XDG_CONFIG_HOME/talanton/config.json` (default `~/.config/talanton/config.json`), falling back read-only to `$XDG_CONFIG_HOME/pickcheck/config.json` when the new file does not exist
3. repo: nearest `.talanton.json` (or legacy `.pickcheck.json` read-only fallback) walking up from the checked file's
   directory — always per file, also under `--changed`, so nested packages can
   carry their own limits. When both `.talanton.json` and `.pickcheck.json` exist in the same directory, `.talanton.json` wins and the scan emits a `note:` line.
4. `--config <path>` replaces step 3

```json
{
  "limits": { "complexity": null, "cognitive": 15, "depth": 4, "lines": 100, "params": 6,
              "bool_ops": 3, "widget_depth": 7 },
  "tests": {
    "patterns": ["**/*.test.*", "**/*.spec.*", "**/*_test.go", "**/test_*.py",
                 "**/*_test.py", "**/*_test.dart", "**/test/**", "**/tests/**",
                 "**/__tests__/**"],
    "exempt": ["lines"],
    "budget": { "max_ratio": null }
  },
  "ignore": ["**/node_modules/**", "**/dist/**", "**/build/**", "**/target/**",
             "**/.svelte-kit/**", "**/*.g.dart", "**/*.freezed.dart",
             "**/*.min.js", "**/generated/**"],
  "languages": {},
  "hook": { "max_blocks": 3, "fail_on": ["new", "worsened", "unmatched"] }
}
```

`tests.patterns` and `ignore` globs match paths relative to the Git repository
root (or to the common scan root outside Git), never to the process cwd.
`tests.exempt` accepts only `lines`; `hook.max_blocks` is clamped to at least 1.
`tests.budget.max_ratio` is `null` (report only) or a number of at least 0
(see `tests`); any other value or an unknown key in `tests.budget` exits 2
naming the key and the config file. The merge is one level deep, so a layer
that sets only `tests.budget` keeps the `tests.patterns` and `tests.exempt` of
the layers below, and `tests.budget` itself is replaced as a whole.
`hook.fail_on` accepts a non-empty list of `new`, `worsened`, `unmatched`,
`improved`, and `unchanged` (see Hook sessions).
A repo config is trusted like any repo file. Under `--changed`, when the diff
adds, modifies, or deletes a `.talanton.json` or `.pickcheck.json`, or renames a file from or to
either name, the report starts with `note: <file> changed in this diff`
so a reviewer sees it. The note reads paths from `git diff --name-status -z`
over the same range, which lists deletions, pure renames, and empty files that
have no hunks, and never quotes a path.

`languages.<name>.limits` overrides limits for one language (`javascript`,
`typescript`, `svelte`, `dart`, `rust`, `python`, `go`, `shell`, `kotlin`, `swift`). Unknown keys → exit 2
with the key named. A value of the wrong type → exit 2 naming the key and the
config file. Any limit, global or per language, accepts `null` to turn
that check off; a later layer can turn it back on with a number, and a language
override of `null` turns it off for that language only.

## State

Loop-guard counters live in `~/.pickforge/talanton/` (override with
`TALANTON_HOME`, falling back to `PICKCHECK_HOME`), per the Pickforge
local-storage policy. Existing user data is never moved, migrated, or deleted
silently: when neither environment variable is set, if `~/.pickforge/talanton/`
does not yet exist and `~/.pickforge/pickcheck/` already exists, the binary
keeps using `~/.pickforge/pickcheck/`. Hook session state
lives in its `sessions` directory (see Hook sessions). The time and the result
of the last update lookup live in its `update-check.json`, next to the lock
file `update-check.lock`. Nothing is ever
written into the checked repository except by `init`.

## Golden fixtures

`tests/fixtures/<language>/` holds source files plus `expected.json`
(`[{function, line, complexity, cognitive, depth, lines, params, bool_ops,
widget_depth}]`). Each language has at least: one trivial function, one function
at exactly the limit, one over each limit, nested functions, every
decision-point kind listed above for that language, and (Svelte) a template
with several top-level blocks, nested blocks, a `{#key}` block, and a snippet
nested inside a block.

Reference numbers are derived once from the reference tool and recorded in the
fixture's `expected.json` under `reference` with the tool name and version:
ESLint or Oxlint `complexity` for JS/TS/TSX and Svelte scripts (the same rule
implementation; either is accepted, record which), `radon` for Python, `gocyclo`
for Go, `lizard` for Rust, hand-derived with a per-line comment for Dart, Shell, Kotlin, Swift, Java, C#, C, C++, Ruby, PHP, and
Svelte templates. Every function in `expected.json` has a reference entry; when
the reference tool does not report a function (nested or anonymous), the entry
is marked `hand_derived` with its derivation. A
test asserts `reference <= ours <= reference + delta` for complexity on every
fixture, where `delta` is recorded per function in the reference entry with the reason
(default 0), plus exact equality with our own committed expectations. Every
language fixture includes a multi-branch `else if` chain, a `try`/`catch`, an
operator inside a string literal, and an anonymous callback inside a named
function.

`cognitive` has no reference tool that implements this exact variant, so every
`cognitive` value is hand-derived, with the derivation recorded per function as
for other hand-derived entries. Each language fixture adds, where the language
has the construct: a flat dispatch with many arms scoring 1, a mixed boolean
sequence, a labeled jump, a construct nested three deep, and three negative
cases: an operator inside a string literal adds nothing, an unbraced
`else <loop>` scores as `else` plus a nested loop rather than an `else if`,
and a guard arm (`_ when`, `_ if`, `case _ if`) adds nothing beyond the
operators in its guard.

## Repository gates

Per the Pickforge gate baseline: `cargo test --workspace --locked --all-targets`;
`cargo clippy --workspace --all-targets -- -D warnings` with `clippy.toml`
`cognitive-complexity-threshold = 15` and `too_many_lines` denied at 100;
`cargo llvm-cov` line floor at the ratchet (actual, rounded down); gitleaks and
osv-scanner jobs; `Swatinem/rust-cache@v2` in every workflow including release;
`cargo-dist` release workflow producing linux-x86_64, linux-aarch64,
macos-aarch64, macos-x86_64, windows-x86_64 archives with checksums. The binary
gates itself: CI runs `cargo run -- check crates` and fails on violations.

The `gitleaks` CI job scopes its scan by trigger so a finding on an unrelated
branch never fails other pull requests: on `pull_request` it scans only
`<base>..<head>` via `--log-opts`; on `push` to `main` it scans only the commits
added by that push (`<before>..<after>`, or `<after>` when `<before>` is absent
or all-zero); on the weekly `schedule` and manual `workflow_dispatch` triggers
it scans the full repository history across all fetched refs. Every trigger
passes `--diff-merges=first-parent` so merge conflict resolutions are scanned
alongside normal commits. When `gitleaks` flags a verified false positive:

1. **Rename or rewrite** the offending test fixture or variable so the rule no
   longer matches (and rewrite the unmerged PR commits if the string already
   entered branch history). The PR author can do this directly without altering
   scanner configuration.
2. **Inline `gitleaks:allow`** on the exact line when the literal or identifier
   cannot be renamed cleanly (for example, a protocol field or fixed test
   vector). Because `gitleaks` scans commit diffs, adding `gitleaks:allow` in a
   later commit leaves the earlier commit's finding active; the PR author must
   amend or rebase the affected unmerged commits so the annotation is present on
   the commit that introduces the line. Adding an inline allow requires a
   repository maintainer's approval during PR review. Once a false positive is
   in immutable history, use the `.gitleaksignore` route below instead.
3. **`.gitleaksignore` fingerprint** (`<commit>:<file>:<rule-id>:<line>`) only
   when a verified false positive is already committed to immutable history
   (such as `main`) and would fail full-history scans. Adding a fingerprint
   requires a repository maintainer's approval during PR review, with a short
   justification comment in the PR. Never allowlist a real secret; revoke and
   rotate it first.

The `corpus` CI job measures a pinned corpus of public, permissively licensed
repositories. `tests/corpus/manifest.json` pins each repository by full commit
SHA and records its license. `scripts/fetch-corpus.sh <dir>` validates the
whole manifest, then fetches each repository at that commit. Git runs without
user or system config, hooks, filters, templates or submodules, and ignores
inherited Git variables that select a repository or config. The script reuses
a checkout only at the pinned commit with an unchanged tree and empty submodule
directories. It marks each checkout that it creates, and it changes or removes
a directory only when it has that mark. Any other directory stops the script.
The ignored test `crates/core/tests/corpus.rs` scans every repository in a
child process with the built-in defaults only: no user config, no Git system or
global config, no `.git/info/exclude` rules, and no `.ignore` rule above the
repository. It fails before it compares or writes when the manifest is empty,
a checkout is missing, off its commit, has a changed, deleted or untracked file
or a nonempty submodule directory, a repository yields no function, or a
language has no function in the whole corpus. It compares the result with
`tests/corpus/snapshot.json` as parsed JSON. Per repository and language, the
snapshot holds the count of measured source files, the function count, the
violations per metric, the value histogram of every metric, and a digest. The
digest is 64-bit FNV-1a over every function record (file, line, name, position
in source order within the file, and every metric value) in sorted order. Each repository also has its unverified count.
A mismatch fails the job and prints each changed value. Run these from the
workspace root; a relative path resolves against it:

```sh
scripts/fetch-corpus.sh target/corpus
TALANTON_CORPUS_DIR=target/corpus cargo test -p pickforge-talanton-core --test corpus --release --locked -- --ignored
```

Add `TALANTON_CORPUS_UPDATE=1` (or `PICKCHECK_CORPUS_UPDATE=1`) to the second command to regenerate the
snapshot. Add `TALANTON_CORPUS_LISTING=<file>` (or `PICKCHECK_CORPUS_LISTING=<file>`) to write one line per measured
function. When only a digest moves, write a listing from each build and compare
the two with `diff`. Plain `cargo test` never fetches the corpus.

The `fuzz` CI job runs a standalone `cargo-fuzz` target (`fuzz/`, excluded from
the workspace) that feeds arbitrary bytes to `parse_source` on a 64 MiB
measurement stack, with the first byte selecting the language. `scripts/fuzz.sh`
seeds a temporary corpus from `tests/fixtures/<language>/` (prefixing each
fixture with its language selector byte), compiles the tree-sitter C parsers
with `clang` and `-fsanitize=address,fuzzer-no-link` so C branches guide
mutations and run under AddressSanitizer, and runs `parse_source` on a pinned
nightly (`nightly-2026-05-25`) with a fixed seed (`1592590420`) and iteration
count (`1500`), verifying `fuzz/Cargo.lock` with `--locked` before building:

```sh
scripts/fuzz.sh
```

Override `FUZZ_RUNS`, `FUZZ_SEED`, `FUZZ_TOOLCHAIN`, or pass extra libFuzzer
flags after `scripts/fuzz.sh` for longer local campaigns.

## Layout

```
Cargo.toml                 # workspace (excludes fuzz/)
crates/core/               # pickforge-talanton-core: parsing, metrics, config, diff spans
crates/cli/                # pickforge-talanton: clap CLI (`talanton` + `pickcheck` alias), hooks, doctor, update
fuzz/                      # standalone cargo-fuzz target for parse_source
config.default.json
docs/spec.md  docs/hooks.md
docs/assets/branding/      # Pickforge Talanton Brand v3 plates, marks, Athena bust, studio colophon
tests/fixtures/<language>/
tests/corpus/              # pinned corpus manifest and snapshot
scripts/install.sh  scripts/install.ps1  scripts/update-manifest.sh
scripts/action-install.sh  scripts/action-check.sh  scripts/fetch-corpus.sh  scripts/fuzz.sh
.github/workflows/{ci,release,refresh-update-manifest}.yml
clippy.toml  osv-scanner.toml
```
