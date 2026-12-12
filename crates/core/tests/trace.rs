use std::{fs, path::Path};

use pickforge_talanton_core::{Language, UnitTrace, parse_source, trace_source};
use serde::Deserialize;

#[derive(Deserialize)]
struct Golden {
    functions: Vec<Expected>,
}

/// The part of an `expected.json` entry that names a unit and its score.
#[derive(Deserialize)]
struct Expected {
    function: String,
    line: usize,
    cognitive: usize,
}

/// Every unit of every golden fixture: the trace lists the units and metrics
/// that `parse_source` and `expected.json` give, its increments sum to the
/// unit's `cognitive`, and each increment points at a token inside the unit.
#[test]
fn golden_increments_sum_to_cognitive() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    let mut checked = 0;
    for directory in fs::read_dir(root).unwrap() {
        let directory = directory.unwrap().path();
        let expected = fs::read_to_string(directory.join("expected.json")).unwrap();
        let expected = serde_json::from_str::<Golden>(&expected).unwrap().functions;
        for entry in fs::read_dir(&directory).unwrap() {
            let path = entry.unwrap().path();
            let Some(language) = Language::from_path(&path) else {
                continue;
            };
            let source = fs::read_to_string(&path).unwrap();
            let parsed = parse_source(language, &source).unwrap();
            assert!(parsed.left_out.is_empty(), "{}", path.display());
            let traces = trace_source(language, &source).unwrap().units;
            assert_eq!(traces.len(), parsed.functions.len(), "{}", path.display());
            assert_eq!(traces.len(), expected.len(), "{}", path.display());
            let units = parsed.functions.iter().zip(&expected);
            for (trace, (unit, golden)) in traces.iter().zip(units) {
                let name = format!("{}:{} {}", path.display(), unit.line, unit.function);
                assert_eq!(&trace.metrics, unit, "{name}");
                let key = (golden.function.as_str(), golden.line, golden.cognitive);
                let metrics = &trace.metrics;
                let traced = (metrics.function.as_str(), metrics.line, metrics.cognitive);
                assert_eq!(traced, key, "{name}");
                let sum = trace.increments.iter().map(|item| item.add).sum::<usize>();
                assert_eq!(sum, unit.cognitive, "{name}");
                assert_points_into_unit(&source, trace, &name);
                checked += 1;
            }
        }
    }
    assert!(checked > 0);
}

/// Each increment's line and column name a byte inside the unit's span that
/// starts a token, so no increment points into a wrapper or between tokens.
fn assert_points_into_unit(source: &str, trace: &UnitTrace, name: &str) {
    let line_starts = std::iter::once(0)
        .chain(source.match_indices('\n').map(|(index, _)| index + 1))
        .collect::<Vec<_>>();
    for item in &trace.increments {
        let at = line_starts[item.line - 1] + item.column - 1;
        let (start, end) = trace.metrics.span;
        assert!((start..end).contains(&at), "{name}: {item:?}");
        let rest = &source[at..];
        assert!(
            rest.starts_with(|c: char| !c.is_whitespace()),
            "{name}: {item:?}"
        );
    }
}

/// The Svelte role cases at the end of the golden fixture: the trace finds
/// the same units, and each increment sits at the opening tag of its block.
#[test]
fn svelte_role_wrapper_units_trace_at_their_tags() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/svelte/fixture.svelte");
    let source = fs::read_to_string(path).unwrap();
    let traces = trace_source(Language::Svelte, &source).unwrap().units;
    let rows = traces
        .iter()
        .filter(|trace| (272..=277).contains(&trace.metrics.line))
        .map(|trace| {
            let increments = trace
                .increments
                .iter()
                .map(|item| (item.line, item.column, item.add, item.construct))
                .collect::<Vec<_>>();
            (trace.metrics.function.as_str(), increments)
        })
        .collect::<Vec<_>>();
    assert_eq!(
        rows,
        [
            ("{#snippet pick}", vec![]),
            ("{#if}", vec![(273, 1, 1, "{#if}")]),
            ("{#each}", vec![(274, 1, 1, "{#each}")]),
            ("{#await}", vec![(275, 1, 1, "{#await}")]),
            ("{#snippet hint}", vec![]),
        ]
    );
}

/// Line, column and construct of every increment of the only unit.
fn positions(language: Language, source: &str) -> Vec<(usize, usize, &'static str)> {
    let traced = trace_source(language, source).unwrap();
    let [unit] = traced.units.as_slice() else {
        panic!("{} units", traced.units.len());
    };
    let sum = unit.increments.iter().map(|item| item.add).sum::<usize>();
    assert_eq!(sum, unit.metrics.cognitive);
    unit.increments
        .iter()
        .map(|item| (item.line, item.column, item.construct))
        .collect()
}

#[test]
fn a_sequence_sits_at_its_operator() {
    let ts = "function f(u: any) {\n  return (\n    u.active &&\n    u.verified ||\n    u.admin\n  );\n}\n";
    assert_eq!(
        positions(Language::TypeScript, ts),
        [(3, 14, "sequence &&"), (4, 16, "sequence ||")]
    );
    let py =
        "def f(u):\n    return (u.active and\n            u.verified or\n            u.admin)\n";
    assert_eq!(
        positions(Language::Python, py),
        [(2, 22, "sequence and"), (3, 24, "sequence or")]
    );
    let rust = "fn f(a: bool, b: bool, c: bool) -> bool {\n    a &&\n        b ||\n        c\n}\n";
    assert_eq!(
        positions(Language::Rust, rust),
        [(2, 7, "sequence &&"), (3, 11, "sequence ||")]
    );
    let chain = "fn f(a: Option<u8>, b: bool) {\n    if let Some(x) = a\n        && b\n    {}\n}\n";
    assert_eq!(
        positions(Language::Rust, chain),
        [(2, 5, "if"), (3, 9, "sequence &&")]
    );
    let go = "package m\n\nfunc f(a, b, c bool) bool {\n\treturn a &&\n\t\tb ||\n\t\tc\n}\n";
    assert_eq!(
        positions(Language::Go, go),
        [(4, 11, "sequence &&"), (5, 5, "sequence ||")]
    );
    let dart = "bool f(bool a, bool b, bool? c) {\n  return a &&\n      b ||\n      (c ??\n      false);\n}\n";
    assert_eq!(
        positions(Language::Dart, dart),
        [
            (2, 12, "sequence &&"),
            (3, 9, "sequence ||"),
            (4, 10, "sequence ??")
        ]
    );
    let shell = "f() {\n  test -n \"$1\" &&\n    test -n \"$2\" ||\n    echo ok\n  [ -n \"$1\" -a -n \"$2\" -o -n \"$3\" ]\n}\n";
    assert_eq!(
        positions(Language::Shell, shell),
        [
            (2, 16, "sequence &&"),
            (3, 18, "sequence ||"),
            (5, 13, "sequence -a"),
            (5, 24, "sequence -o"),
        ]
    );
    let kotlin = "fun f(a: Boolean?, b: Boolean, c: Boolean): Boolean {\n    return (a ?:\n        b) &&\n        c || false\n}\n";
    assert_eq!(
        positions(Language::Kotlin, kotlin),
        [
            (2, 15, "sequence ?:"),
            (3, 12, "sequence &&"),
            (4, 11, "sequence ||"),
        ]
    );
    let swift = "func f(a: Bool?, b: Bool, c: Bool) -> Bool {\n    return (a ??\n        b) &&\n        c || false\n}\n";
    assert_eq!(
        positions(Language::Swift, swift),
        [
            (2, 15, "sequence ??"),
            (3, 12, "sequence &&"),
            (4, 11, "sequence ||"),
        ]
    );
    let java = "class T {\n    boolean f(boolean a, boolean b, boolean c) {\n        return (a &&\n            b) ||\n            c && false;\n    }\n}\n";
    assert_eq!(
        positions(Language::Java, java),
        [
            (3, 19, "sequence &&"),
            (4, 16, "sequence ||"),
            (5, 15, "sequence &&"),
        ]
    );
    let csharp = "class T {\n    bool F(bool? a, bool b, bool c) {\n        return (a ??\n            b) &&\n            c || false;\n    }\n}\n";
    assert_eq!(
        positions(Language::CSharp, csharp),
        [
            (3, 19, "sequence ??"),
            (4, 16, "sequence &&"),
            (5, 15, "sequence ||"),
        ]
    );
    let c = "int f(int a, int b, int c) {\n    return (a &&\n        b) ||\n        c && 0;\n}\n";
    assert_eq!(
        positions(Language::C, c),
        [
            (2, 15, "sequence &&"),
            (3, 12, "sequence ||"),
            (4, 11, "sequence &&"),
        ]
    );
    let cpp = "bool f(bool a, bool b, bool c) {\n    return (a and\n        b) or\n        c && false;\n}\n";
    assert_eq!(
        positions(Language::Cpp, cpp),
        [
            (2, 15, "sequence and"),
            (3, 12, "sequence or"),
            (4, 11, "sequence &&"),
        ]
    );
    let ruby = "def f(a, b, c)\n  (a &&\n    b) ||\n    c and false\nend\n";
    assert_eq!(
        positions(Language::Ruby, ruby),
        [
            (2, 6, "sequence &&"),
            (3, 8, "sequence ||"),
            (4, 7, "sequence and"),
        ]
    );
    let php = "<?php\nfunction f($a, $b, $c) {\n    return ($a ??\n        $b) &&\n        $c || false;\n}\n";
    assert_eq!(
        positions(Language::Php, php),
        [
            (3, 16, "sequence ??"),
            (4, 13, "sequence &&"),
            (5, 12, "sequence ||"),
        ]
    );
}

#[test]
fn a_logical_assignment_sits_at_its_operator() {
    let js = "function f(a, b, c) {\n  a\n    &&= b;\n  a ||=\n    c;\n  a ??= b;\n}\n";
    assert_eq!(
        positions(Language::JavaScript, js),
        [
            (3, 5, "sequence &&="),
            (4, 5, "sequence ||="),
            (6, 5, "sequence ??=")
        ]
    );
    let dart = "void f(int? a, int b) {\n  a\n      ??= b;\n  a = b;\n}\n";
    assert_eq!(positions(Language::Dart, dart), [(3, 7, "sequence ??=")]);
    let csharp = "class T {\n    void F(ref int? a, int b) {\n        a\n            ??= b;\n        a = b;\n    }\n}\n";
    assert_eq!(
        positions(Language::CSharp, csharp),
        [(4, 13, "sequence ??=")]
    );
    let ruby = "def f(a, b)\n  a ||=\n    b\n  a &&= b\nend\n";
    assert_eq!(
        positions(Language::Ruby, ruby),
        [(2, 5, "sequence ||="), (4, 5, "sequence &&=")]
    );
    let php = "<?php\nfunction f(&$a, $b) {\n    $a\n        ??= $b;\n}\n";
    assert_eq!(positions(Language::Php, php), [(4, 9, "sequence ??=")]);
}

#[test]
fn an_else_sits_at_its_keyword() {
    let dart = "int f(bool a, bool b, List l) {\n  if (a && b)\n    return 1;\n  else\n    l.add(1);\n  return 0;\n}\n";
    assert_eq!(
        positions(Language::Dart, dart),
        [(2, 3, "if"), (2, 9, "sequence &&"), (4, 3, "else")]
    );
    let go = "package m\n\nfunc f(a, b bool) int {\n\tif a {\n\t\treturn 1\n\t} else if b {\n\t\treturn 2\n\t} else {\n\t\treturn 3\n\t}\n}\n";
    assert_eq!(
        positions(Language::Go, go),
        [(4, 2, "if"), (6, 4, "else if"), (8, 4, "else")]
    );
    let shell = "f() {\n  if [ -n \"$1\" ]; then\n    echo 1\n  elif [ -n \"$2\" ]; then\n    echo 2\n  else\n    echo 3\n  fi\n}\n";
    assert_eq!(
        positions(Language::Shell, shell),
        [(2, 3, "if"), (4, 3, "else if"), (6, 3, "else")]
    );
    let kotlin = "fun f(a: Boolean, b: Boolean): Int {\n    return if (a) {\n        1\n    } else if (b) {\n        2\n    } else {\n        3\n    }\n}\n";
    assert_eq!(
        positions(Language::Kotlin, kotlin),
        [(2, 12, "if"), (4, 7, "else if"), (6, 7, "else")]
    );
    let swift = "func f(a: Bool, b: Bool) -> Int {\n    if a {\n        return 1\n    } else if b {\n        return 2\n    } else {\n        return 3\n    }\n}\n";
    assert_eq!(
        positions(Language::Swift, swift),
        [(2, 5, "if"), (4, 7, "else if"), (6, 7, "else")]
    );
    let java = "class T {\n    int f(boolean a, boolean b) {\n        if (a) {\n            return 1;\n        } else if (b) {\n            return 2;\n        } else {\n            return 3;\n        }\n    }\n}\n";
    assert_eq!(
        positions(Language::Java, java),
        [(3, 9, "if"), (5, 11, "else if"), (7, 11, "else")]
    );
    let csharp = "class T {\n    int F(bool a, bool b) {\n        if (a) {\n            return 1;\n        } else if (b) {\n            return 2;\n        } else {\n            return 3;\n        }\n    }\n}\n";
    assert_eq!(
        positions(Language::CSharp, csharp),
        [(3, 9, "if"), (5, 11, "else if"), (7, 11, "else")]
    );
    let c = "int f(int a, int b) {\n    if (a) {\n        return 1;\n    } else if (b) {\n        return 2;\n    } else {\n        return 3;\n    }\n}\n";
    assert_eq!(
        positions(Language::C, c),
        [(2, 5, "if"), (4, 7, "else if"), (6, 7, "else")]
    );
    let cpp = "int f(bool a, bool b) {\n    if (a) {\n        return 1;\n    } else if (b) {\n        return 2;\n    } else {\n        return 3;\n    }\n}\n";
    assert_eq!(
        positions(Language::Cpp, cpp),
        [(2, 5, "if"), (4, 7, "else if"), (6, 7, "else")]
    );
    let ruby = "def f(a, b)\n  if a\n    1\n  elsif b\n    2\n  else\n    3\n  end\nend\n";
    assert_eq!(
        positions(Language::Ruby, ruby),
        [(2, 3, "if"), (4, 3, "else if"), (6, 3, "else")]
    );
    let php = "<?php\nfunction f($a, $b) {\n    if ($a) {\n        return 1;\n    } elseif ($b) {\n        return 2;\n    } else {\n        return 3;\n    }\n}\n";
    assert_eq!(
        positions(Language::Php, php),
        [(3, 5, "if"), (5, 7, "else if"), (7, 7, "else")]
    );
}
