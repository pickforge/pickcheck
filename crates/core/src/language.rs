use std::{cell::RefCell, collections::HashMap, fmt, ops::Range, path::Path};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use tree_sitter::{Language as TsLanguage, Node, Parser, Tree};

use crate::{
    cognitive::{self, Increment, Origin},
    languages::{self, LanguageDef},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    JavaScript = 0,
    TypeScript = 1,
    Tsx = 2,
    Svelte = 3,
    Dart = 4,
    Rust = 5,
    Python = 6,
    Go = 7,
    Shell = 8,
    Kotlin = 9,
    Swift = 10,
    Java = 11,
    CSharp = 12,
    C = 13,
    Cpp = 14,
    Ruby = 15,
    Php = 16,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct FunctionMetrics {
    pub function: String,
    pub line: usize,
    pub end_line: usize,
    pub complexity: usize,
    pub cognitive: usize,
    pub depth: usize,
    pub lines: usize,
    pub params: usize,
    pub bool_ops: usize,
    pub widget_depth: usize,
    /// Byte range in the file, so containment gives a closure's enclosing
    /// function even when both start on the same line.
    #[serde(skip)]
    pub span: (usize, usize),
    /// A Svelte template unit, which `lines` and `params` do not apply to.
    #[serde(skip)]
    pub template: bool,
    /// A Dart `build` method, the only unit `widget_depth` applies to.
    #[serde(skip)]
    pub widget: bool,
}

/// Where a parsed fragment starts in its file.
#[derive(Clone, Copy, Default)]
struct Offset {
    line: usize,
    column: usize,
    byte: usize,
}

impl Offset {
    fn origin(self) -> Origin {
        Origin {
            row: self.line,
            column: self.column,
            skip: 0,
        }
    }
}

/// The cognitive increments of one unit, which `explain` pairs with the
/// unit's `span` and `function`.
pub(crate) struct TracedUnit {
    pub(crate) span: (usize, usize),
    pub(crate) function: String,
    pub(crate) increments: Vec<Increment>,
}

/// Sets `unit.cognitive` with `measure`. When the caller traces, `measure`
/// gets a sink for the increments, which are then kept with the unit's key.
fn measure_cognitive(
    unit: &mut FunctionMetrics,
    trace: Option<&mut Vec<TracedUnit>>,
    measure: impl FnOnce(Option<&mut Vec<Increment>>) -> usize,
) {
    let Some(trace) = trace else {
        unit.cognitive = measure(None);
        return;
    };
    let mut increments = Vec::new();
    unit.cognitive = measure(Some(&mut increments));
    trace.push(TracedUnit {
        span: unit.span,
        function: unit.function.clone(),
        increments,
    });
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct GrammarInfo {
    pub language: &'static str,
    pub grammar: &'static str,
    pub version: &'static str,
}

impl Language {
    pub(crate) fn def(self) -> &'static LanguageDef {
        languages::by_language(self)
    }

    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        languages::by_extension(&ext)
    }

    pub fn name(self) -> &'static str {
        self.def().config_name
    }

    pub(crate) fn grammar(self) -> TsLanguage {
        (self.def().grammar)()
    }
}

thread_local! {
    static PARSERS: RefCell<[Option<Parser>; languages::COUNT]> =
        const { RefCell::new([const { None }; languages::COUNT]) };
}

pub fn grammar_inventory() -> Vec<GrammarInfo> {
    languages::ALL
        .iter()
        .filter_map(|def| def.grammar_info)
        .collect()
}

pub fn coverage_unknowns() -> Vec<(&'static str, Vec<String>)> {
    languages::ALL
        .iter()
        .filter(|def| !def.svelte_component)
        .chain(languages::ALL.iter().filter(|def| def.svelte_component))
        .map(|def| (def.coverage_name, unknown_kinds(def)))
        .collect()
}

fn unknown_kinds(def: &LanguageDef) -> Vec<String> {
    const NEEDLES: &[&str] = &[
        "if",
        "for",
        "while",
        "loop",
        "match",
        "switch",
        "case",
        "catch",
        "except",
        "conditional",
        "ternary",
        "binary",
        "logical",
    ];
    let grammar = (def.grammar)();
    let mut kinds = Vec::new();
    for id in 0..grammar.node_kind_count() {
        let Some(kind) = grammar.node_kind_for_id(id as u16) else {
            continue;
        };
        if NEEDLES.iter().any(|needle| kind.contains(needle)) && !coverage_known(def, kind) {
            kinds.push(kind.to_owned());
        }
    }
    kinds.sort();
    kinds.dedup();
    kinds
}

fn coverage_known(def: &LanguageDef, kind: &str) -> bool {
    def.coverage_classified.contains(&kind)
        || def.coverage_ignored.contains(&kind)
        || ignored_kind_name(kind)
}

fn ignored_kind_name(kind: &str) -> bool {
    kind.starts_with('_')
        || [
            "_repeat",
            "identifier",
            "parameter",
            "modifier",
            "specifier",
        ]
        .iter()
        .any(|part| kind.contains(part))
}

/// The highest unit `parse_source` measures, in syntax-tree levels below the
/// unit's own node. Measuring a unit recurses once per level, so this bound,
/// together with `on_measurement_stack`, keeps any input from overflowing the
/// stack. Ordinary code stays far below it: a 1,000-term `a + b + …` chain is
/// about 1,000 levels high.
pub const MAX_SYNTAX_DEPTH: usize = 3_000;

/// Stack for `on_measurement_stack`. On an unoptimized build, the highest unit
/// allowed needed at most 6.4 MiB (nested Svelte elements) and about 3 MiB for
/// the other languages, and a Svelte template expression adds its own parse at
/// most once on top, so 64 MiB leaves a wide margin. Only the pages actually
/// used are committed.
pub(crate) const MEASUREMENT_STACK: usize = 64 << 20;

/// Why `parse_source` left some units of a file out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Unmeasured {
    /// A unit is higher than `MAX_SYNTAX_DEPTH`.
    TooDeep,
    /// A Svelte `<script>` start tag that the grammar could not close, so its
    /// content is not known.
    ScriptBlock,
}

impl fmt::Display for Unmeasured {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::TooDeep => "syntax nesting too deep to measure",
            Self::ScriptBlock => "script block could not be parsed",
        })
    }
}

/// A unit `parse_source` left out. Baseline matching still needs its name
/// and span: it keeps the unit's place among units of the same name, and it
/// still owns the closures inside it that were measured.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeftOut {
    pub function: String,
    /// Byte range in the file, as `FunctionMetrics::span`.
    pub span: (usize, usize),
    /// A Svelte template unit.
    pub template: bool,
}

/// The units `parse_source` measured in one file, and why it left others out.
#[derive(Debug, Default)]
pub struct ParsedSource {
    /// Measured units, in source order.
    pub functions: Vec<FunctionMetrics>,
    /// Units left out, in source order.
    pub left_out: Vec<LeftOut>,
    /// Sorted and without repeats; empty when every unit was measured.
    pub unmeasured: Vec<Unmeasured>,
}

impl ParsedSource {
    /// The `UNVERIFIED` reason for a file with units left out.
    pub fn reason(&self) -> Option<String> {
        (!self.unmeasured.is_empty()).then(|| {
            self.unmeasured
                .iter()
                .map(Unmeasured::to_string)
                .collect::<Vec<_>>()
                .join("; ")
        })
    }

    fn extend(&mut self, other: Self) {
        self.functions.extend(other.functions);
        self.left_out.extend(other.left_out);
        self.unmeasured.extend(other.unmeasured);
    }

    fn leave_out(&mut self, function: String, node: Node<'_>, offset: usize, template: bool) {
        self.left_out.push(LeftOut {
            function,
            span: (node.start_byte() + offset, node.end_byte() + offset),
            template,
        });
        self.unmeasured.push(Unmeasured::TooDeep);
    }

    fn finish(mut self) -> Self {
        self.functions
            .sort_by_key(|item| (item.line, item.end_line));
        self.left_out.sort_by_key(|item| item.span);
        self.unmeasured.sort();
        self.unmeasured.dedup();
        self
    }
}

/// Runs `task` on a thread with a stack sized for `MAX_SYNTAX_DEPTH`, so
/// measuring never depends on the caller's stack. Run a whole scan inside one
/// call, not one call per file.
///
/// # Errors
///
/// Fails when the thread cannot be started.
pub fn on_measurement_stack<T: Send>(task: impl FnOnce() -> T + Send) -> std::io::Result<T> {
    std::thread::scope(|scope| {
        let handle = std::thread::Builder::new()
            .name("talanton-measure".to_owned())
            .stack_size(MEASUREMENT_STACK)
            .spawn_scoped(scope, task)?;
        Ok(handle
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
    })
}

pub(crate) fn parse_tree(language: Language, source: &str) -> Result<Tree> {
    PARSERS.with(|parsers| {
        let mut parsers = parsers.borrow_mut();
        let slot = &mut parsers[language as usize];
        let parser = match slot {
            Some(parser) => parser,
            None => {
                let mut parser = Parser::new();
                parser
                    .set_language(&language.grammar())
                    .context("incompatible tree-sitter grammar")?;
                slot.insert(parser)
            }
        };
        parser
            .parse(source, None)
            .context("tree-sitter parser returned no tree")
    })
}

/// Whether the nodes inside `range` reach more than `MAX_SYNTAX_DEPTH` levels
/// below the highest of them, so the levels a wrapper adds around a template
/// text never count. Found with a cursor, so the check itself never recurses.
pub(crate) fn exceeds_depth_limit(tree: &Tree, range: Range<usize>) -> bool {
    let mut top: Option<(Node<'_>, usize)> = None;
    let mut too_deep = false;
    walk_tree(tree.root_node(), |step| {
        match step {
            Step::Enter(node, depth) => match top {
                Some((_, top_depth)) => too_deep |= depth - top_depth > MAX_SYNTAX_DEPTH,
                None if range.start <= node.start_byte() && node.end_byte() <= range.end => {
                    top = Some((node, depth));
                }
                None => {}
            },
            Step::Leave(node) => {
                if top.is_some_and(|(top, _)| top == node) {
                    top = None;
                }
            }
        }
        !too_deep
    });
    too_deep
}

/// One step of `walk_tree`.
enum Step<'tree> {
    /// A node and its depth below the walk's root. The visitor returns
    /// whether to walk its children.
    Enter(Node<'tree>, usize),
    /// A node entered earlier, after its children.
    Leave(Node<'tree>),
}

/// Visits `root` and every node below it in source order with one cursor, so
/// the walk never recurses however deep the tree is.
fn walk_tree<'tree>(root: Node<'tree>, mut visit: impl FnMut(Step<'tree>) -> bool) {
    let mut cursor = root.walk();
    let mut depth = 0;
    loop {
        if visit(Step::Enter(cursor.node(), depth)) && cursor.goto_first_child() {
            depth += 1;
            continue;
        }
        loop {
            visit(Step::Leave(cursor.node()));
            if depth == 0 {
                return;
            }
            if cursor.goto_next_sibling() {
                break;
            }
            cursor.goto_parent();
            depth -= 1;
        }
    }
}

/// A unit that `walk_tree` has entered and not yet left.
struct OpenUnit<'tree> {
    node: Node<'tree>,
    depth: usize,
    deepest: usize,
}

impl<'tree> OpenUnit<'tree> {
    fn new(node: Node<'tree>, depth: usize) -> Self {
        Self {
            node,
            depth,
            deepest: depth,
        }
    }

    fn height(&self) -> usize {
        self.deepest - self.depth
    }
}

/// One function unit discovered during the single top-down syntax walk.
struct FunctionUnit<'tree> {
    node: Node<'tree>,
    height: usize,
    name: String,
}

/// Every function in source order (with subtree height and name resolved from
/// the active ancestor stack, never calling `Node::parent()`), plus every
/// comment byte range for `LineIndex`.
fn collect_units_and_comments<'tree>(
    root: Node<'tree>,
    language: Language,
    source: &str,
) -> (Vec<FunctionUnit<'tree>>, Vec<(usize, usize)>) {
    let mut open: Vec<(usize, OpenUnit<'tree>)> = Vec::new();
    let mut ancestors: Vec<Node<'tree>> = Vec::new();
    let mut units = Vec::new();
    let mut comments = Vec::new();
    walk_tree(root, |step| {
        match step {
            Step::Enter(node, depth) => {
                if let Some((_, unit)) = open.last_mut() {
                    unit.deepest = unit.deepest.max(depth);
                }
                if node.kind().ends_with("comment") {
                    comments.push((node.start_byte(), node.end_byte()));
                    ancestors.push(node);
                    return false;
                }
                if let Some(name_node) =
                    unit_name_node(language, node, ancestors.last().copied())
                {
                    let name = function_name(name_node, &ancestors, language, source);
                    open.push((units.len(), OpenUnit::new(node, depth)));
                    units.push(FunctionUnit {
                        node,
                        height: 0,
                        name,
                    });
                }
                ancestors.push(node);
            }
            Step::Leave(node) => {
                ancestors.pop();
                if let Some((index, unit)) = open.pop_if(|(_, unit)| unit.node == node) {
                    if let Some((_, outer)) = open.last_mut() {
                        outer.deepest = outer.deepest.max(unit.deepest);
                    }
                    units[index].height = unit.height();
                }
            }
        }
        true
    });
    (units, comments)
}

/// Measures every unit of `source`. A unit higher than `MAX_SYNTAX_DEPTH` is
/// left out and listed in `unmeasured`; the other units are still measured.
///
/// The depth guarantee holds only inside `on_measurement_stack`: measuring a
/// unit recurses once per level, so a caller on a small stack must run this
/// there.
///
/// # Errors
///
/// Fails when a grammar cannot be loaded or the parser returns no tree.
pub fn parse_source(language: Language, source: &str) -> Result<ParsedSource> {
    parse_units(language, source, None)
}

/// `parse_source`, plus the cognitive increments of every measured unit,
/// pushed into `trace` when it is given.
pub(crate) fn parse_units(
    language: Language,
    source: &str,
    trace: Option<&mut Vec<TracedUnit>>,
) -> Result<ParsedSource> {
    if language.def().svelte_component {
        return parse_svelte(source, trace);
    }
    parse_with_offset(language, source, Offset::default(), trace)
}

fn parse_with_offset(
    language: Language,
    source: &str,
    offset: Offset,
    mut trace: Option<&mut Vec<TracedUnit>>,
) -> Result<ParsedSource> {
    let tree = parse_tree(language, source)?;
    let (units, comments) = collect_units_and_comments(tree.root_node(), language, source);
    let lines = LineIndex::new(source, comments);
    let mut parsed = ParsedSource::default();
    for unit in units {
        if unit.height > MAX_SYNTAX_DEPTH {
            parsed.leave_out(unit.name, unit.node, offset.byte, false);
        } else {
            let mut metrics =
                measure_function(unit.node, unit.name, language, source, offset, &lines);
            measure_cognitive(&mut metrics, trace.as_deref_mut(), |sink| {
                cognitive::measure_function(unit.node, language, source, offset.origin(), sink)
            });
            parsed.functions.push(metrics);
        }
    }
    Ok(parsed.finish())
}

/// Every metric of one function but `cognitive`, which `measure_cognitive`
/// sets.
fn measure_function(
    node: Node<'_>,
    name: String,
    language: Language,
    source: &str,
    offset: Offset,
    lines: &LineIndex,
) -> FunctionMetrics {
    let mut score = Score {
        complexity: 1,
        depth: 0,
        bool_ops: 0,
    };
    visit_unit_parts(node, language, |part| {
        measure_node(
            part,
            node.id(),
            language,
            source,
            WalkContext::default(),
            &mut score,
        );
    });
    let start = node.start_position().row + 1;
    let end = node.end_position().row + 1;
    let widget_depth = measure_widget_depth(node, language, source);
    FunctionMetrics {
        function: name,
        line: start + offset.line,
        end_line: end + offset.line,
        complexity: score.complexity,
        cognitive: 0,
        depth: score.depth,
        lines: lines.significant_lines(source, start, end, node),
        params: parameter_count(node, language, source),
        bool_ops: score.bool_ops,
        widget_depth: widget_depth.unwrap_or(0),
        span: (
            node.start_byte() + offset.byte,
            node.end_byte() + offset.byte,
        ),
        template: false,
        widget: widget_depth.is_some(),
    }
}

struct Score {
    complexity: usize,
    depth: usize,
    bool_ops: usize,
}

#[derive(Clone, Copy, Default)]
struct WalkContext {
    depth: usize,
    in_bool_chain: bool,
    is_else_if: bool,
    in_if_else_clause: bool,
    is_dart_handler: bool,
}

fn measure_node(
    node: Node<'_>,
    root_id: usize,
    language: Language,
    source: &str,
    ctx: WalkContext,
    score: &mut Score,
) {
    if node.id() != root_id && is_nested_function(language, node) {
        return;
    }
    let is_bool = is_boolean_operator(node, language, source);
    score.complexity += decision_count(node, language, source, ctx.is_dart_handler);
    if is_bool && !ctx.in_bool_chain {
        score.bool_ops = score
            .bool_ops
            .max(boolean_operators_in_chain(node, root_id, language, source));
    }
    let opens = opens_depth(node, language) && !ctx.is_else_if;
    let next_depth = ctx.depth + usize::from(opens);
    score.depth = score.depth.max(next_depth);
    let child_in_bool = if is_bool {
        true
    } else if is_grouping_parens(node) {
        ctx.in_bool_chain
    } else {
        false
    };
    let is_if = matches!(node.kind(), "if_statement" | "if_expression");
    let if_alt = is_if
        .then(|| {
            node.child_by_field_name("alternative")
                .or_else(|| child_after_named_kind(node, "else"))
                .map(|n| n.id())
        })
        .flatten();
    let is_dart_try = language.def().try_handler_block && node.kind() == "try_statement";
    let dart_try_body = is_dart_try
        .then(|| node.child_by_field_name("body").map(|n| n.id()))
        .flatten();
    let mut cursor = node.walk();
    for (index, child) in node.children(&mut cursor).enumerate() {
        if skip_preproc_condition(node, index, child) {
            continue;
        }
        let child_is_if = matches!(child.kind(), "if_statement" | "if_expression");
        let child_ctx = WalkContext {
            depth: next_depth,
            in_bool_chain: child_in_bool,
            is_else_if: child_is_if && (ctx.in_if_else_clause || if_alt == Some(child.id())),
            in_if_else_clause: is_if_else_wrapper(is_if, child, if_alt, language),
            is_dart_handler: is_dart_try
                && child.kind() == "block"
                && dart_try_body != Some(child.id()),
        };
        measure_node(child, root_id, language, source, child_ctx, score);
    }
}

/// Skips anonymous tokens and preprocessor `#if` / `#elif` condition
/// expressions (compile-time guards, not runtime control flow) while still
/// measuring branch bodies.
pub(crate) fn skip_preproc_condition(node: Node<'_>, index: usize, child: Node<'_>) -> bool {
    !child.is_named()
        || (matches!(node.kind(), "preproc_if" | "preproc_elif")
            && node.field_name_for_child(index as u32) == Some("condition"))
}

fn is_if_else_wrapper(
    is_if: bool,
    child: Node<'_>,
    if_alt: Option<usize>,
    language: Language,
) -> bool {
    if !is_if || language.def().cognitive_then_if {
        return false;
    }
    child.kind() == "else_clause"
        || (child.kind() == "control_structure_body" && if_alt == Some(child.id()))
}

fn boolean_operators_in_chain(
    node: Node<'_>,
    root_id: usize,
    language: Language,
    source: &str,
) -> usize {
    if node.id() != root_id
        && (is_nested_function(language, node) || is_bool_chain_boundary(language, node.kind()))
    {
        return 0;
    }
    let own = boolean_operator_count(node, language, source);
    let mut cursor = node.walk();
    own + node
        .named_children(&mut cursor)
        .map(|child| boolean_operators_in_chain(child, root_id, language, source))
        .sum::<usize>()
}

fn is_conditional_expression(kind: &str) -> bool {
    matches!(kind, "conditional_expression" | "ternary_expression")
}

fn is_bool_chain_boundary(language: Language, kind: &str) -> bool {
    is_conditional_expression(kind)
        || language.def().bool_chain_boundary_kinds.contains(&kind)
}

fn is_boolean_operator(node: Node<'_>, language: Language, source: &str) -> bool {
    let def = language.def();
    let kind = node.kind();
    def.bool_op_kinds.contains(&kind)
        || def
            .token_chain_kinds
            .iter()
            .any(|(chain_kind, _)| *chain_kind == kind)
        || matches_operator_table(node, source, def.bool_op_operator_nodes)
}

fn matches_operator_table(node: Node<'_>, source: &str, table: &[(&str, &[&str])]) -> bool {
    let kind = node.kind();
    table
        .iter()
        .any(|(entry_kind, operators)| *entry_kind == kind && has_operator(node, source, operators))
}

/// `None` when the unit is not a Dart `build` method.
fn measure_widget_depth(node: Node<'_>, language: Language, source: &str) -> Option<usize> {
    if !language.def().widget_depth
        || node.kind() != "method_declaration"
        || direct_name(node, source) != Some("build")
    {
        return None;
    }
    let body = node.child_by_field_name("body").unwrap_or(node);
    Some(widget_depth_in_node(
        body,
        node.id(),
        language,
        source,
        0,
        false,
    ))
}

fn widget_depth_in_node(
    node: Node<'_>,
    root_id: usize,
    language: Language,
    source: &str,
    depth: usize,
    closure_slot: bool,
) -> usize {
    if node.id() != root_id && is_function(language, node.kind()) {
        if node.kind() != "function_expression" || !closure_slot {
            return depth;
        }
        let body = node.child_by_field_name("body").unwrap_or(node);
        return widget_depth_in_node(body, root_id, language, source, depth, false);
    }
    if node.kind() == "named_argument" {
        return widget_slot_value(node, source).map_or(depth, |value| {
            widget_depth_in_node(value, root_id, language, source, depth, true)
        });
    }
    let constructor = is_constructor_like(node, source);
    let depth = depth + usize::from(constructor);
    let mut maximum = depth;
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        maximum = maximum.max(widget_depth_in_node(
            child,
            root_id,
            language,
            source,
            depth,
            closure_slot || constructor,
        ));
    }
    maximum
}

/// A named argument carries depth only when its label names a widget slot;
/// `padding:` and `decoration:` values are configuration, not visual nesting.
/// The check lives here rather than at the constructor so that it still applies
/// when the grammar leaves an argument list dangling, as it does for arrow-bodied
/// builders.
fn widget_slot_value<'tree>(node: Node<'tree>, source: &str) -> Option<Node<'tree>> {
    let mut cursor = node.walk();
    let mut children = node.named_children(&mut cursor);
    let label = children.next()?;
    let name = node_text(label, source).trim_end_matches(':');
    if !WIDGET_SLOTS.contains(&name) {
        return None;
    }
    children.next()
}

const WIDGET_SLOTS: &[&str] = &[
    "child",
    "children",
    "body",
    "appBar",
    "title",
    "subtitle",
    "leading",
    "trailing",
    "icon",
    "content",
    "actions",
    "bottomNavigationBar",
    "floatingActionButton",
    "drawer",
    "endDrawer",
    "flexibleSpace",
    "bottom",
    "header",
    "footer",
    "label",
    "prefix",
    "suffix",
    "prefixIcon",
    "suffixIcon",
    "separator",
    "placeholder",
    "builder",
    "itemBuilder",
    "separatorBuilder",
];

fn is_constructor_like(node: Node<'_>, source: &str) -> bool {
    match node.kind() {
        "const_object_expression" | "new_expression" => true,
        "constructor_invocation" => node
            .child_by_field_name("type")
            .is_some_and(|callee| starts_ascii_uppercase(node_text(callee, source))),
        // A call on the result of another call is a method chain
        // (`Text('x').animate().fadeIn()`), not a new layer of widget. Only the
        // innermost constructor of the chain counts.
        "call_expression" if chained_call(node) => false,
        "call_expression" => node
            .child_by_field_name("function")
            .and_then(leftmost_callee_identifier)
            .is_some_and(|callee| starts_ascii_uppercase(node_text(callee, source))),
        _ => false,
    }
}

fn chained_call(node: Node<'_>) -> bool {
    node.child_by_field_name("function")
        .is_some_and(|callee| contains_call(callee))
}

fn contains_call(node: Node<'_>) -> bool {
    if node.kind() == "call_expression" {
        return true;
    }
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .any(|child| contains_call(child))
}

fn leftmost_callee_identifier(node: Node<'_>) -> Option<Node<'_>> {
    match node.kind() {
        "identifier" | "type_identifier" => Some(node),
        "call_expression" => node
            .child_by_field_name("function")
            .and_then(leftmost_callee_identifier),
        "member_expression" | "null_aware_member_expression" => node
            .child_by_field_name("object")
            .and_then(leftmost_callee_identifier),
        _ => None,
    }
}

fn starts_ascii_uppercase(text: &str) -> bool {
    text.trim_start_matches('_')
        .as_bytes()
        .first()
        .is_some_and(u8::is_ascii_uppercase)
}

pub(crate) fn is_function(language: Language, kind: &str) -> bool {
    language.def().function_kinds.contains(&kind)
}

/// A `redirected_statement` wrapping a Shell `function_definition`, so the
/// wrapper owns the unit span (including attached heredocs and redirects).
pub(crate) fn redirected_function<'tree>(
    language: Language,
    node: Node<'tree>,
) -> Option<Node<'tree>> {
    let wrapper = language.def().redirected_function_wrapper?;
    if node.kind() != wrapper {
        return None;
    }
    let body = node.child_by_field_name("body")?;
    is_function(language, body.kind()).then_some(body)
}

pub(crate) fn is_nested_function(language: Language, node: Node<'_>) -> bool {
    is_function(language, node.kind()) || redirected_function(language, node).is_some()
}

fn unit_name_node<'tree>(
    language: Language,
    node: Node<'tree>,
    parent: Option<Node<'tree>>,
) -> Option<Node<'tree>> {
    if !node.is_named() {
        return None;
    }
    if let Some(inner) = redirected_function(language, node) {
        return Some(inner);
    }
    let wrapped = parent.and_then(|parent| redirected_function(language, parent)) == Some(node);
    if !is_function(language, node.kind()) || wrapped {
        return None;
    }
    if is_bodyless_declaration(node, parent, language) {
        return None;
    }
    Some(node)
}

fn is_bodyless_declaration(
    node: Node<'_>,
    parent: Option<Node<'_>>,
    language: Language,
) -> bool {
    if language
        .def()
        .body_field_required_kinds
        .contains(&node.kind())
    {
        return node.child_by_field_name("body").is_none()
            && !(node.kind() == "function_definition"
                && named_child_of_kinds(node, &["try_statement"]).is_some());
    }
    match node.kind() {
        "init_declaration" => return node.child_by_field_name("body").is_none(),
        "property_declaration" | "indexer_declaration" => {
            return node
                .child_by_field_name("value")
                .is_none_or(|value| value.kind() != "arrow_expression_clause");
        }
        "subscript_declaration" => {
            return named_child_of_kinds(node, &["computed_property"])
                .is_none_or(has_swift_accessors);
        }
        "computed_property" => {
            return parent.is_some_and(|p| p.kind() == "subscript_declaration")
                || has_swift_accessors(node);
        }
        _ => {}
    }
    let Some(body_kind) = required_body_kind(language, node.kind()) else {
        return false;
    };
    if body_kind == "statements" {
        let needs_braces = matches!(
            node.kind(),
            "secondary_constructor" | "computed_getter" | "computed_setter" | "computed_modify"
        );
        return needs_braces && !has_anonymous_token(node, "{");
    }
    named_child_of_kinds(node, &[body_kind]).is_none()
}

fn has_swift_accessors(node: Node<'_>) -> bool {
    named_child_of_kinds(
        node,
        &["computed_getter", "computed_setter", "computed_modify"],
    )
    .is_some()
}

fn has_anonymous_token(node: Node<'_>, token: &str) -> bool {
    let mut cursor = node.walk();
    node.children(&mut cursor)
        .any(|child| !child.is_named() && child.kind() == token)
}

fn required_body_kind(language: Language, kind: &str) -> Option<&'static str> {
    language
        .def()
        .body_child_kinds
        .iter()
        .find(|(fn_kind, _)| *fn_kind == kind)
        .map(|(_, body_kind)| *body_kind)
}

fn named_child_of_kinds<'tree>(node: Node<'tree>, kinds: &[&str]) -> Option<Node<'tree>> {
    if kinds.is_empty() {
        return None;
    }
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .find(|child| kinds.contains(&child.kind()))
}

fn child_after_token<'tree>(node: Node<'tree>, token: &str) -> Option<Node<'tree>> {
    let mut seen = false;
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if !child.is_named() {
            seen |= child.kind() == token;
            continue;
        }
        if seen && !child.is_extra() {
            return Some(child);
        }
    }
    None
}

fn child_after_named_kind<'tree>(node: Node<'tree>, kind: &str) -> Option<Node<'tree>> {
    let mut seen = false;
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        if child.is_extra() {
            continue;
        }
        if seen {
            return Some(child);
        }
        seen = child.kind() == kind;
    }
    None
}

/// Parenthesised grouping that preserves boolean chains (`parenthesized_expression`,
/// or a single-element unnamed Swift `tuple_expression`).
pub(crate) fn is_grouping_parens(node: Node<'_>) -> bool {
    if node.kind() == "parenthesized_expression" {
        return true;
    }
    let single_expr_group = node.kind() == "parenthesized_statements"
        || (node.kind() == "tuple_expression" && node.child_by_field_name("name").is_none());
    if !single_expr_group {
        return false;
    }
    let mut cursor = node.walk();
    let mut children = node
        .named_children(&mut cursor)
        .filter(|child| !child.is_extra());
    children.next().is_some() && children.next().is_none()
}

/// Visits every measurable part of a function unit: its `body` field (or
/// grammar-defined body child) plus any attached Shell `redirect` children on
/// the function or its enclosing wrapper.
pub(crate) fn visit_unit_parts<'tree>(
    node: Node<'tree>,
    language: Language,
    mut visit: impl FnMut(Node<'tree>),
) {
    if let Some(inner) = redirected_function(language, node) {
        visit(inner.child_by_field_name("body").unwrap_or(inner));
        visit_redirects(inner, &mut visit);
        visit_redirects(node, &mut visit);
        return;
    }
    if matches!(node.kind(), "property_declaration" | "indexer_declaration")
        && let Some(value) = node.child_by_field_name("value")
    {
        visit(value);
        return;
    }
    if let Some(body_kind) = required_body_kind(language, node.kind()) {
        if let Some(body) = required_body_node(node, body_kind) {
            visit(body);
        }
        return;
    }
    if language == Language::Ruby && matches!(node.kind(), "method" | "singleton_method") {
        if let Some(body) = node.child_by_field_name("body") {
            visit(body);
        }
        return;
    }
    visit(function_body_node(node));
    if language.def().redirected_function_wrapper.is_some() {
        visit_redirects(node, &mut visit);
    }
}

fn required_body_node<'tree>(node: Node<'tree>, body_kind: &str) -> Option<Node<'tree>> {
    let body = named_child_of_kinds(node, &[body_kind])?;
    if body_kind == "computed_property" {
        return named_child_of_kinds(body, &["statements"]);
    }
    Some(body)
}

fn function_body_node<'tree>(node: Node<'tree>) -> Node<'tree> {
    node.child_by_field_name("body")
        .or_else(|| {
            (node.kind() == "function_definition")
                .then(|| named_child_of_kinds(node, &["try_statement"]))
                .flatten()
        })
        .unwrap_or(node)
}
fn visit_redirects<'tree>(node: Node<'tree>, visit: &mut impl FnMut(Node<'tree>)) {
    let mut cursor = node.walk();
    for redirect in node.children_by_field_name("redirect", &mut cursor) {
        if redirect.kind() == "heredoc_redirect" {
            visit_heredoc_redirect(redirect, visit);
        } else {
            visit(redirect);
        }
    }
}

/// Only a heredoc's own body and attached `redirect` fields belong to the
/// function; trailing continuations (`right` after `&&`/`||`, or `pipeline`)
/// are separate statements outside the function.
fn visit_heredoc_redirect<'tree>(node: Node<'tree>, visit: &mut impl FnMut(Node<'tree>)) {
    let mut cursor = node.walk();
    for (index, child) in node.children(&mut cursor).enumerate() {
        if !child.is_named() {
            continue;
        }
        let is_redirect = node.field_name_for_child(index as u32) == Some("redirect");
        if child.kind() == "heredoc_body" || is_redirect {
            visit(child);
        }
    }
}

/// Counts anonymous `token` children inside a chain node (such as Rust's
/// `let_chain`, which holds its `&&` tokens directly rather than in binary
/// expression nodes).
fn chain_token_count(node: Node<'_>, token: &str) -> usize {
    let mut cursor = node.walk();
    node.children(&mut cursor)
        .filter(|child| child.kind() == token)
        .count()
}

fn token_chain_count(node: Node<'_>, def: &LanguageDef) -> Option<usize> {
    let kind = node.kind();
    def.token_chain_kinds
        .iter()
        .find(|(chain_kind, _)| *chain_kind == kind)
        .map(|(_, token)| chain_token_count(node, token))
}

fn boolean_operator_count(node: Node<'_>, language: Language, source: &str) -> usize {
    if let Some(count) = token_chain_count(node, language.def()) {
        return count;
    }
    usize::from(is_boolean_operator(node, language, source))
}

fn decision_count(
    node: Node<'_>,
    language: Language,
    source: &str,
    dart_handler: bool,
) -> usize {
    let def = language.def();
    if let Some(count) = token_chain_count(node, def) {
        return count;
    }
    usize::from(is_decision(node, def, source, dart_handler))
}

fn is_decision(node: Node<'_>, def: &LanguageDef, source: &str, dart_handler: bool) -> bool {
    let kind = node.kind();
    if def.decision_kinds.contains(&kind) {
        return true;
    }
    if def.try_handler_block && kind == "block" {
        return dart_handler;
    }
    if def.non_default_arm_kinds.contains(&kind) {
        return !def
            .default_arm_wildcard
            .is_some_and(|wildcard| is_default_arm(node, wildcard, source));
    }
    if let Some((_, field)) = def.field_decisions.iter().find(|(k, _)| *k == kind) {
        return node.child_by_field_name(field).is_some();
    }
    if let Some((_, child_kind)) = def.child_kind_decisions.iter().find(|(k, _)| *k == kind) {
        return named_child_of_kinds(node, &[child_kind]).is_some();
    }
    matches_operator_table(node, source, def.decision_operator_nodes)
}

/// Every `block` child of a Dart `try_statement` other than its `body` is a
/// handler: `on T {}` has no `catch_clause`, so counting that node misses it.
pub(crate) fn is_dart_handler(node: Node<'_>, parent: Option<Node<'_>>) -> bool {
    node.kind() == "block"
        && parent.is_some_and(|parent| {
            parent.kind() == "try_statement"
                && parent
                    .child_by_field_name("body")
                    .is_none_or(|body| body.id() != node.id())
        })
}

pub(crate) fn has_operator(node: Node<'_>, source: &str, wanted: &[&str]) -> bool {
    if let Some(operator) = node.child_by_field_name("operator") {
        return wanted.contains(&operator.kind()) || wanted.contains(&node_text(operator, source));
    }
    let mut cursor = node.walk();
    node.children(&mut cursor)
        .filter(|child| !child.is_named())
        .any(|child| wanted.contains(&node_text(child, source)))
}

fn is_default_arm(node: Node<'_>, wildcard_text: &str, source: &str) -> bool {
    if node.kind() == "case_item" {
        let mut cursor = node.walk();
        let mut values = node.children_by_field_name("value", &mut cursor);
        let Some(first) = values.next() else {
            return false;
        };
        return values.next().is_none() && node_text(first, source).trim() == wildcard_text;
    }
    let pattern = node.child_by_field_name("pattern").or_else(|| {
        let mut cursor = node.walk();
        node.named_children(&mut cursor).next()
    });
    pattern.is_some_and(|pattern| {
        let wildcard = node_text(pattern, source).trim() == wildcard_text
            || pattern
                .child_by_field_name("pattern")
                .is_some_and(|inner| node_text(inner, source).trim() == wildcard_text);
        let mut cursor = node.walk();
        wildcard
            && !node.children(&mut cursor).any(|child| {
                matches!(child.kind(), "when_clause" | "if_guard" | "unless_guard")
                    || node_text(child, source) == "when"
            })
    })
}

fn opens_depth(node: Node<'_>, language: Language) -> bool {
    let def = language.def();
    let kind = node.kind();
    def.depth_kinds.contains(&kind)
        || def
            .child_kind_depth
            .iter()
            .any(|(entry_kind, child_kind)| {
                *entry_kind == kind && named_child_of_kinds(node, &[child_kind]).is_some()
            })
}

fn function_name(
    node: Node<'_>,
    ancestors: &[Node<'_>],
    language: Language,
    source: &str,
) -> String {
    if node.kind() == "computed_property" {
        let name = swift_computed_name(ancestors, source);
        return qualify_method(node, ancestors, language, name, source);
    }
    if let Some(name) = direct_name(node, source) {
        return qualify_method(node, ancestors, language, name, source);
    }
    let mut child = node;
    for &item in ancestors.iter().rev() {
        if let Some(name) = binding_name(item, child, language, source) {
            return name;
        }
        if is_function(language, item.kind()) {
            break;
        }
        if !binding_wrapper(item) {
            break;
        }
        child = item;
    }
    "<anonymous>".to_owned()
}

fn fixed_unit_name(kind: &str) -> Option<&'static str> {
    match kind {
        "secondary_constructor" => Some("constructor"),
        "anonymous_initializer" => Some("init"),
        "static_initializer" => Some("static"),
        "deinit_declaration" => Some("deinit"),
        "destructor_declaration" => Some("destructor"),
        "subscript_declaration" => Some("subscript"),
        "indexer_declaration" => Some("this"),
        "operator_declaration" | "conversion_operator_declaration" => Some("operator"),
        "getter" | "computed_getter" => Some("get"),
        "setter" | "computed_setter" => Some("set"),
        "computed_modify" => Some("modify"),
        "willset_clause" => Some("willSet"),
        "didset_clause" => Some("didSet"),
        _ => None,
    }
}

fn direct_name<'source>(node: Node<'_>, source: &'source str) -> Option<&'source str> {
    if let Some(fixed) = fixed_unit_name(node.kind()) {
        return Some(fixed);
    }
    if let Some(named) = node.child_by_field_name("name") {
        return named.utf8_text(source.as_bytes()).ok();
    }
    match node.kind() {
        "class_declaration" | "object_declaration" | "companion_object" => {
            if let Some(named) = named_child_of_kinds(node, &["type_identifier"]) {
                return named.utf8_text(source.as_bytes()).ok();
            }
        }
        "function_declaration" => {
            if let Some(named) = named_child_of_kinds(node, &["simple_identifier"]) {
                return named.utf8_text(source.as_bytes()).ok();
            }
        }
        "function_definition" => {
            if let Some(named) = c_declarator_name(node, source) {
                return Some(named);
            }
        }
        "property_hook" => {
            if let Some(named) = named_child_of_kinds(node, &["name"]) {
                return named.utf8_text(source.as_bytes()).ok();
            }
        }
        _ => {}
    }
    matches!(
        node.kind(),
        "function_declaration"
            | "local_function_declaration"
            | "method_declaration"
            | "getter_declaration"
            | "setter_declaration"
    )
    .then(|| descendant_field(node, "name"))
    .flatten()
    .and_then(|named| named.utf8_text(source.as_bytes()).ok())
}

/// Dart methods carry their annotations (`@override`) before the signature, and
/// an annotation has its own `name` field. Skip them so the method's own name
/// wins.
fn annotation_kind(kind: &str) -> bool {
    kind == "metadata" || kind.contains("annotation")
}

/// The first `field` child in source order outside bodies and annotations,
/// found without recursion because a unit left out as too deep is named too.
fn descendant_field<'a>(node: Node<'a>, field: &str) -> Option<Node<'a>> {
    let mut found = None;
    walk_tree(node, |step| {
        let Step::Enter(item, depth) = step else {
            return false;
        };
        let skipped = depth > 0
            && (!item.is_named() || item.kind().contains("body") || annotation_kind(item.kind()));
        if found.is_some() || skipped {
            return false;
        }
        found = item.child_by_field_name(field);
        found.is_none()
    });
    found
}

fn qualify_method(
    node: Node<'_>,
    ancestors: &[Node<'_>],
    language: Language,
    name: &str,
    source: &str,
) -> String {
    let def = language.def();
    if !is_method(node, ancestors, def) {
        return name.to_owned();
    }
    if let Some(receiver_field) = def.receiver_method_field {
        return node
            .child_by_field_name(receiver_field)
            .and_then(|receiver| receiver_type(receiver, source))
            .map_or_else(|| name.to_owned(), |owner| format!("{owner}.{name}"));
    }
    for &item in ancestors.iter().rev() {
        if item.kind() == "anonymous_class" {
            return name.to_owned();
        }
        if def.type_owner_kinds.contains(&item.kind())
            && let Some(owner) = type_owner(item, def, source)
        {
            return format!("{owner}.{name}");
        }
    }
    name.to_owned()
}

fn is_method(node: Node<'_>, ancestors: &[Node<'_>], def: &LanguageDef) -> bool {
    let kind = node.kind();
    if def.method_kinds.contains(&kind) {
        return true;
    }
    def.method_in_type_kinds.contains(&kind)
        && ancestors
            .iter()
            .rev()
            .any(|item| def.type_owner_kinds.contains(&item.kind()))
}

fn type_owner<'a>(node: Node<'_>, def: &LanguageDef, source: &'a str) -> Option<&'a str> {
    if let Some(field) = def.type_owner_field {
        return node
            .child_by_field_name(field)?
            .utf8_text(source.as_bytes())
            .ok();
    }
    direct_name(node, source)
}

fn receiver_type(node: Node<'_>, source: &str) -> Option<String> {
    node_text(node, source)
        .split(|character: char| !character.is_alphanumeric() && character != '_')
        .rfind(|word| !word.is_empty())
        .map(str::to_owned)
}

fn binding_name(
    node: Node<'_>,
    value: Node<'_>,
    language: Language,
    source: &str,
) -> Option<String> {
    if node.kind() == "property_declaration" {
        if let Some(name) = swift_property_binding_name(node, value, source) {
            return Some(name);
        }
        let assigned = child_after_token(node, "=")?;
        return (assigned.id() == value.id())
            .then(|| kotlin_property_name(node, source).map(str::to_owned))
            .flatten();
    }
    let (name_field, value_field) = match node.kind() {
        "variable_declarator" | "initialized_variable_definition" => ("name", "value"),
        "init_declarator" => ("declarator", "value"),
        "let_declaration" => ("pattern", "value"),
        "pair" => ("key", "value"),
        "assignment" | "operator_assignment" | "assignment_expression" | "assignment_statement" => {
            ("left", "right")
        }
        "augmented_assignment_expression" if language == Language::Php => ("left", "right"),
        "short_var_declaration" => ("left", "right"),
        _ => return None,
    };
    let assigned = node.child_by_field_name(value_field).or_else(|| {
        (node.kind() == "variable_declarator")
            .then(|| child_after_token(node, "="))
            .flatten()
    })?;
    if assigned.id() != value.id() {
        return None;
    }
    clean_binding_text(node.child_by_field_name(name_field)?, source)
}

fn clean_binding_text(name: Node<'_>, source: &str) -> Option<String> {
    let text = node_text(name, source).trim();
    (!text.is_empty() && !text.contains([' ', '\n'])).then(|| text.to_owned())
}

fn swift_property_binding_name(
    node: Node<'_>,
    value: Node<'_>,
    source: &str,
) -> Option<String> {
    let mut last_name = None;
    let mut cursor = node.walk();
    for (index, child) in node.children(&mut cursor).enumerate() {
        match node.field_name_for_child(index as u32) {
            Some("name") => last_name = Some(child),
            Some("value") if child.id() == value.id() => {
                return last_name.and_then(|name| clean_binding_text(name, source));
            }
            _ => {}
        }
    }
    None
}

fn swift_computed_name<'source>(ancestors: &[Node<'_>], source: &'source str) -> &'source str {
    let Some(&parent) = ancestors.last() else {
        return "get";
    };
    if parent.kind() == "property_declaration"
        && let Some(name) = parent.child_by_field_name("name")
        && let Ok(text) = name.utf8_text(source.as_bytes())
    {
        return text.trim();
    }
    "get"
}

fn kotlin_property_name<'source>(node: Node<'_>, source: &'source str) -> Option<&'source str> {
    let decl = named_child_of_kinds(node, &["variable_declaration"])?;
    let ident = named_child_of_kinds(decl, &["simple_identifier"])?;
    ident.utf8_text(source.as_bytes()).ok()
}

fn binding_wrapper(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "parenthesized_expression" | "expression_list" | "annotated_lambda"
    ) || (node.kind() == "parenthesized_statements" && is_grouping_parens(node))
}

fn parameter_count(node: Node<'_>, language: Language, source: &str) -> usize {
    let def = language.def();
    if let Some(direct_kind) = def.direct_param_kind {
        return swift_parameter_count(node, direct_kind);
    }
    if matches!(language, Language::C | Language::Cpp) {
        return c_parameter_count(node, def, source);
    }
    if matches!(language, Language::Ruby | Language::Php) {
        return node
            .child_by_field_name("parameters")
            .map_or(0, |params| count_param_items(params, def, language, source));
    }
    if matches!(
        node.kind(),
        "static_initializer"
            | "compact_constructor_declaration"
            | "accessor_declaration"
            | "property_declaration"
    ) {
        return 0;
    }
    if node.kind() == "anonymous_method_expression"
        && node.child_by_field_name("parameters").is_none()
    {
        return 0;
    }
    if language == Language::CSharp && node.kind() == "lambda_expression" {
        return csharp_lambda_parameter_count(node, def, source);
    }
    let params = node
        .child_by_field_name("parameters")
        .or_else(|| named_child_of_kinds(node, def.param_list_kinds))
        .or_else(|| descendant_field(node, "parameters"));
    let Some(params) = params else {
        let single = node.child_by_field_name("parameter").is_some()
            || (node.kind() == "setter"
                && named_child_of_kinds(node, &["parameter_with_optional_type"]).is_some());
        return usize::from(single);
    };
    if matches!(params.kind(), "identifier" | "implicit_parameter") {
        return 1;
    }
    count_param_items(params, def, language, source)
}

fn csharp_lambda_parameter_count(node: Node<'_>, def: &LanguageDef, source: &str) -> usize {
    let mut cursor = node.walk();
    let mut implicit = 0;
    for child in node.children_by_field_name("parameters", &mut cursor) {
        if child.kind() == "parameter_list" {
            return count_param_items(child, def, Language::CSharp, source);
        }
        if child.kind() == "implicit_parameter" {
            implicit += 1;
        }
    }
    implicit
}

fn count_param_items(
    params: Node<'_>,
    def: &LanguageDef,
    language: Language,
    source: &str,
) -> usize {
    let mut cursor = params.walk();
    let children: Vec<_> = params.named_children(&mut cursor).collect();
    if !def.param_item_kinds.is_empty() {
        let mut count = children
            .iter()
            .filter(|child| {
                def.param_item_kinds.contains(&child.kind())
                    && !receiver_parameter(**child, language, source)
            })
            .count();
        if matches!(params.kind(), "parameter_list" | "bracketed_parameter_list") {
            let mut name_cursor = params.walk();
            count += params
                .children_by_field_name("name", &mut name_cursor)
                .count();
        }
        return count;
    }
    let multi = def.multi_name_param_kinds;
    if !multi.is_empty() {
        return children
            .iter()
            .map(|child| multi_name_parameter_count(*child, multi))
            .sum();
    }
    children
        .iter()
        .filter(|child| !receiver_parameter(**child, language, source))
        .count()
}

fn c_function_declarator<'tree>(node: Node<'tree>) -> Option<Node<'tree>> {
    let mut current = node.child_by_field_name("declarator")?;
    let mut found = None;
    loop {
        if current.kind() == "function_declarator" {
            found = Some(current);
        }
        let next = current.child_by_field_name("declarator").or_else(|| {
            matches!(
                current.kind(),
                "parenthesized_declarator" | "reference_declarator" | "attributed_declarator"
            )
            .then(|| {
                let mut cursor = current.walk();
                current
                    .named_children(&mut cursor)
                    .find(|child| child.kind().contains("declarator"))
            })
            .flatten()
        });
        match next {
            Some(child) => current = child,
            None => return found,
        }
    }
}

fn c_declarator_name<'source>(node: Node<'_>, source: &'source str) -> Option<&'source str> {
    let mut target = c_function_declarator(node)
        .and_then(|declarator| declarator.child_by_field_name("declarator"))
        .or_else(|| node.child_by_field_name("declarator"))?;
    while let Some(inner) = unwrap_c_name_declarator(target) {
        target = inner;
    }
    if let Some(end) = c_operator_cast_end(target) {
        let text = source.get(target.start_byte()..end)?.trim();
        return (!text.is_empty()).then_some(text);
    }
    let text = target.utf8_text(source.as_bytes()).ok()?.trim();
    (!text.is_empty()).then_some(text)
}

fn unwrap_c_name_declarator<'tree>(node: Node<'tree>) -> Option<Node<'tree>> {
    if matches!(
        node.kind(),
        "pointer_declarator" | "array_declarator"
    ) {
        return node.child_by_field_name("declarator");
    }
    if matches!(
        node.kind(),
        "parenthesized_declarator" | "reference_declarator" | "attributed_declarator"
    ) {
        let mut cursor = node.walk();
        return node.named_children(&mut cursor).find(|child| {
            !child.is_extra()
                && !child.kind().contains("modifier")
                && !child.kind().contains("attribute")
        });
    }
    None
}

fn c_operator_cast_end(node: Node<'_>) -> Option<usize> {
    let mut current = node;
    while current.kind() == "qualified_identifier" {
        current = current.child_by_field_name("name")?;
    }
    if current.kind() != "operator_cast" {
        return None;
    }
    let mut decl = current.child_by_field_name("declarator")?;
    loop {
        if decl.kind() == "abstract_function_declarator" {
            return Some(decl.start_byte());
        }
        let next = decl.child_by_field_name("declarator").or_else(|| {
            let mut cursor = decl.walk();
            decl.named_children(&mut cursor)
                .find(|child| !child.is_extra() && child.kind().contains("declarator"))
        });
        match next {
            Some(child) => decl = child,
            None => return Some(current.child_by_field_name("type")?.end_byte()),
        }
    }
}

fn c_parameter_count(node: Node<'_>, def: &LanguageDef, source: &str) -> usize {
    let params = if node.kind() == "lambda_expression" {
        node.child_by_field_name("declarator")
            .and_then(|declarator| declarator.child_by_field_name("parameters"))
    } else {
        c_function_declarator(node)
            .and_then(|declarator| declarator.child_by_field_name("parameters"))
    };
    let Some(params) = params else {
        return 0;
    };
    let mut cursor = params.walk();
    let items: Vec<_> = params
        .named_children(&mut cursor)
        .filter(|child| def.param_item_kinds.contains(&child.kind()))
        .collect();
    if items.len() == 1
        && items[0].kind() == "parameter_declaration"
        && items[0].child_by_field_name("declarator").is_none()
        && node_text(items[0], source).trim() == "void"
    {
        return 0;
    }
    items.len()
}

fn swift_parameter_count(node: Node<'_>, direct_kind: &str) -> usize {
    if node.kind() == "lambda_literal" {
        let Some(ty) = node.child_by_field_name("type") else {
            return 0;
        };
        let Some(list) = named_child_of_kinds(ty, &["lambda_function_type_parameters"]) else {
            return 0;
        };
        let mut cursor = list.walk();
        return list
            .named_children(&mut cursor)
            .filter(|child| child.kind() == "lambda_parameter")
            .count();
    }
    if matches!(
        node.kind(),
        "computed_setter" | "willset_clause" | "didset_clause"
    ) {
        return usize::from(named_child_of_kinds(node, &["simple_identifier"]).is_some());
    }
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|child| child.kind() == direct_kind)
        .count()
}

fn multi_name_parameter_count(node: Node<'_>, kinds: &[&str]) -> usize {
    if !kinds.contains(&node.kind()) {
        return 1;
    }
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .count()
        .saturating_sub(1)
        .max(1)
}

fn receiver_parameter(node: Node<'_>, language: Language, source: &str) -> bool {
    if matches!(
        language,
        Language::Java | Language::CSharp | Language::Ruby | Language::Php
    ) {
        return node.kind() == "receiver_parameter";
    }
    let text = node_text(node, source).trim();
    matches!(node.kind(), "self_parameter")
        || matches!(text, "self" | "&self" | "&mut self" | "this")
        || text.starts_with("self:")
        || text.starts_with("this:")
}

/// Line starts, comment ranges, and a prefix sum of significant lines of one
/// parsed source, built once so that `lines` costs each function O(1) for its
/// interior lines and checks at most its first and last lines against its own
/// comments.
struct LineIndex {
    /// Byte offset of each line's first byte.
    starts: Vec<usize>,
    /// Every comment node, in source order and never overlapping.
    comments: Vec<(usize, usize)>,
    /// `prefix[i]` is the number of significant lines in `1..=i` (1-based)
    /// against all comments in the file.
    prefix: Vec<usize>,
}

impl LineIndex {
    fn new(source: &str, comments: Vec<(usize, usize)>) -> Self {
        let starts: Vec<usize> = std::iter::once(0)
            .chain(source.match_indices('\n').map(|(index, _)| index + 1))
            .filter(|start| *start < source.len())
            .collect();
        let mut prefix = Vec::with_capacity(starts.len() + 1);
        prefix.push(0);
        let mut comment_index = 0;
        let mut count = 0;
        for (index, &line_start) in starts.iter().enumerate() {
            let line_end = starts.get(index + 1).copied().unwrap_or(source.len());
            while comment_index < comments.len() && comments[comment_index].1 <= line_start {
                comment_index += 1;
            }
            let mut nearby_end = comment_index;
            while nearby_end < comments.len() && comments[nearby_end].0 < line_end {
                nearby_end += 1;
            }
            if line_has_code(
                line_start,
                &source[line_start..line_end],
                &comments[comment_index..nearby_end],
            ) {
                count += 1;
            }
            prefix.push(count);
        }
        Self {
            starts,
            comments,
            prefix,
        }
    }

    /// Lines `start..=end` (1-based) of `node` that hold a non-whitespace byte
    /// outside the comments inside `node`.
    fn significant_lines(&self, source: &str, start: usize, end: usize, node: Node<'_>) -> usize {
        let end = end.min(self.starts.len());
        if start > end {
            return 0;
        }
        let first = self
            .comments
            .partition_point(|(comment, _)| *comment < node.start_byte());
        let last = self
            .comments
            .partition_point(|(_, comment)| *comment <= node.end_byte());
        let comments = &self.comments[first..last.max(first)];
        let check = |line: usize| {
            let line_start = self.starts[line - 1];
            let line_end = self.starts.get(line).copied().unwrap_or(source.len());
            usize::from(line_has_code(
                line_start,
                &source[line_start..line_end],
                comments,
            ))
        };
        if start == end {
            return check(start);
        }
        let interior = self.prefix[end - 1] - self.prefix[start];
        check(start) + interior + check(end)
    }
}

/// `comments` is sorted, so only the ones that reach this line are checked.
fn line_has_code(line_start: usize, line: &str, comments: &[(usize, usize)]) -> bool {
    let first = comments.partition_point(|(_, end)| *end <= line_start);
    let line_end = line_start + line.len();
    let nearby = &comments[first..];
    let nearby = &nearby[..nearby.partition_point(|(start, _)| *start < line_end)];
    line.bytes().enumerate().any(|(index, byte)| {
        !byte.is_ascii_whitespace()
            && !nearby
                .iter()
                .any(|(start, end)| *start <= line_start + index && line_start + index < *end)
    })
}

pub(crate) fn node_text<'a>(node: Node<'_>, source: &'a str) -> &'a str {
    node.utf8_text(source.as_bytes()).unwrap_or("")
}

fn parse_svelte(source: &str, mut trace: Option<&mut Vec<TracedUnit>>) -> Result<ParsedSource> {
    let tree = parse_tree(Language::Svelte, source)?;
    let root = tree.root_node();
    let units = svelte_units(root, source);
    let mut parsed = ParsedSource::default();
    if units.damaged_script {
        parsed.unmeasured.push(Unmeasured::ScriptBlock);
    }
    let mut script = Language::JavaScript;
    for element in &units.scripts {
        let Some((language, start, end)) = script_content(*element, source) else {
            continue;
        };
        if language == Language::TypeScript {
            script = language;
        }
        parsed.extend(parse_with_offset(
            language,
            &source[start.byte..end],
            start,
            trace.as_deref_mut(),
        )?);
    }
    for (unit, height) in units.template {
        let measured = (height <= MAX_SYNTAX_DEPTH)
            .then(|| {
                let root = unit.id() == root.id();
                measure_template_unit(unit, source, script, root, trace.as_deref_mut())
            })
            .flatten();
        match measured {
            Some(unit) => parsed.functions.push(unit),
            None => parsed.leave_out(template_unit_name(unit, source), unit, 0, true),
        }
    }
    Ok(parsed.finish())
}

/// The parts of a Svelte tree that are measured, found with one cursor walk.
#[derive(Default)]
struct SvelteUnits<'tree> {
    scripts: Vec<Node<'tree>>,
    /// A `<script>` start tag outside any `script_element`, as the grammar
    /// leaves one whose content holds a string such as `"</scripts>"`.
    damaged_script: bool,
    /// Template units, each with the height of the part of the tree its walks
    /// visit: its own subtree without scripts, styles, and the units inside it.
    template: Vec<(Node<'tree>, usize)>,
}

/// A `<script>` inside an HTML comment is part of a `comment` node, not an
/// element, so it is never collected.
fn svelte_units<'tree>(root: Node<'tree>, source: &str) -> SvelteUnits<'tree> {
    let mut units = SvelteUnits::default();
    let mut open: Vec<OpenUnit<'_>> = Vec::new();
    walk_tree(root, |step| match step {
        Step::Enter(node, depth) => {
            if let Some(unit) = open.last_mut() {
                unit.deepest = unit.deepest.max(depth);
            }
            match node.kind() {
                "script_element" => {
                    units.scripts.push(node);
                    return false;
                }
                "style_element" => return false,
                "start_tag" => units.damaged_script |= is_script_tag(node, source),
                kind if open.is_empty()
                    || kind == "snippet_statement"
                    || open.len() == 1 && TEMPLATE_BLOCKS.contains(&kind) =>
                {
                    open.push(OpenUnit::new(node, depth));
                }
                _ => {}
            }
            true
        }
        Step::Leave(node) => {
            if let Some(unit) = open.pop_if(|unit| unit.node == node) {
                units.template.push((unit.node, unit.height()));
            }
            true
        }
    });
    units
}

/// The Svelte grammar recognises only a lowercase `script` tag as a script.
fn is_script_tag(tag: Node<'_>, source: &str) -> bool {
    child_of_kind(tag, "tag_name").is_some_and(|name| node_text(name, source) == "script")
}

/// The grammar of a `script_element` and its content: every byte between its
/// start tag and its end tag. A string such as `"</scripts>"` can split the
/// content into `raw_text` and an `ERROR` node; this range still covers both.
fn script_content(element: Node<'_>, source: &str) -> Option<(Language, Offset, usize)> {
    let tag = child_of_kind(element, "start_tag")?;
    let end = child_of_kind(element, "end_tag").map_or(element.end_byte(), |end| end.start_byte());
    let start = Offset {
        line: tag.end_position().row,
        column: tag.end_position().column,
        byte: tag.end_byte(),
    };
    Some((script_language(tag, source), start, end.max(start.byte)))
}

fn child_of_kind<'tree>(node: Node<'tree>, kind: &str) -> Option<Node<'tree>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .find(|child| child.kind() == kind)
}

/// TypeScript when the start tag has `lang="ts"` or `lang="typescript"`,
/// quoted or not.
fn script_language(tag: Node<'_>, source: &str) -> Language {
    let mut cursor = tag.walk();
    let typescript = tag
        .named_children(&mut cursor)
        .filter(|child| child.kind() == "attribute")
        .any(|attribute| {
            let name = child_of_kind(attribute, "attribute_name")
                .is_some_and(|name| node_text(name, source).eq_ignore_ascii_case("lang"));
            let value = child_of_kind(attribute, "attribute_value").or_else(|| {
                child_of_kind(attribute, "quoted_attribute_value")
                    .and_then(|quoted| child_of_kind(quoted, "attribute_value"))
            });
            name && value
                .is_some_and(|value| matches!(node_text(value, source), "ts" | "typescript"))
        });
    if typescript {
        Language::TypeScript
    } else {
        Language::JavaScript
    }
}

const TEMPLATE_BLOCKS: [&str; 3] = ["if_statement", "each_statement", "await_statement"];

/// A Svelte template expression already parsed behind `Wrapper::Expression`,
/// shared between the complexity and cognitive walks so the same expression is
/// not parsed twice.
pub(crate) struct ParsedExpression {
    pub(crate) tree: Tree,
    pub(crate) wrapped: String,
    pub(crate) range: Range<usize>,
}

/// The template walks of one unit. `script` is the grammar of the component's
/// `<script>`, which also parses template expressions. `root` marks the
/// document, whose walk leaves out the blocks that form their own units.
struct TemplateWalk<'s> {
    source: &'s str,
    script: Language,
    unit_id: usize,
    root: bool,
    expressions: HashMap<usize, ParsedExpression>,
}

/// `None` when an expression in the unit is too deep to measure.
fn measure_template_unit(
    node: Node<'_>,
    source: &str,
    script: Language,
    root: bool,
    trace: Option<&mut Vec<TracedUnit>>,
) -> Option<FunctionMetrics> {
    let mut walk = TemplateWalk {
        source,
        script,
        unit_id: node.id(),
        root,
        expressions: HashMap::new(),
    };
    let mut score = Score {
        complexity: 1,
        depth: 0,
        bool_ops: 0,
    };
    walk.score(node, None, 0, &mut score)?;
    let mut unit = template_metrics(template_unit_name(node, source), node, &score);
    if root {
        unit.line = 1;
        unit.end_line = source.lines().count().max(1);
    }
    measure_cognitive(&mut unit, trace, |sink| {
        cognitive::measure_template_unit(node, source, script, root, &walk.expressions, sink)
    });
    Some(unit)
}

fn template_unit_name(node: Node<'_>, source: &str) -> String {
    match node.kind() {
        "if_statement" => "{#if}".to_owned(),
        "each_statement" => "{#each}".to_owned(),
        "await_statement" => "{#await}".to_owned(),
        "snippet_statement" => {
            let name = node
                .named_child(0)
                .and_then(|start| child_of_kind(start, "snippet_name"))
                .map_or("", |name| node_text(name, source));
            format!("{{#snippet {name}}}")
        }
        _ => "<template>".to_owned(),
    }
}

fn template_metrics(function: String, node: Node<'_>, score: &Score) -> FunctionMetrics {
    FunctionMetrics {
        function,
        line: node.start_position().row + 1,
        end_line: node.end_position().row + 1,
        complexity: score.complexity,
        cognitive: 0,
        depth: score.depth,
        lines: 0,
        params: 0,
        bool_ops: score.bool_ops,
        widget_depth: 0,
        span: (node.start_byte(), node.end_byte()),
        template: true,
        widget: false,
    }
}

impl TemplateWalk<'_> {
    /// Leaves out scripts, styles, and the units inside this one, the same
    /// parts `svelte_units` leaves out of the unit's height.
    fn score(
        &mut self,
        node: Node<'_>,
        parent: Option<Node<'_>>,
        depth: usize,
        score: &mut Score,
    ) -> Option<()> {
        match node.kind() {
            "script_element" | "style_element" => return Some(()),
            "snippet_statement" if node.id() != self.unit_id => return Some(()),
            kind if self.root && TEMPLATE_BLOCKS.contains(&kind) => return Some(()),
            "if_start" | "else_if_start" | "each_start" | "await_start" | "catch_start" => {
                score.complexity += 1;
            }
            "svelte_raw_text" => {
                let (expression, cached) =
                    score_expression(node, parent, self.source, self.script)?;
                if let Some(parsed) = cached {
                    self.expressions.insert(node.id(), parsed);
                }
                score.complexity += expression.complexity;
                score.bool_ops = score.bool_ops.max(expression.bool_ops);
            }
            _ => {}
        }
        let next_depth = depth + usize::from(TEMPLATE_BLOCKS.contains(&node.kind()));
        score.depth = score.depth.max(next_depth);
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            self.score(child, Some(node), next_depth, score)?;
        }
        Some(())
    }
}

/// How a template text is parsed: inside a function, so the script grammar
/// accepts it, in the position its role in the Svelte tree gives it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wrapper {
    /// `return (…)`: an expression.
    Expression,
    /// `return […]`: the text of a spread attribute (`{...props}`), which
    /// parses only as an array element.
    Spread,
    /// Formal parameters: snippet parameters, and the patterns of `{#each}`,
    /// `{:then}`, and `{:catch}` bindings.
    Parameters,
    /// `const …;`: the declaration of a `{@const}` tag.
    Declaration,
}

impl Wrapper {
    /// The wrapped source and the byte range of `text` in it.
    pub(crate) fn wrap(self, text: &str) -> (String, Range<usize>) {
        let (head, tail) = match self {
            Self::Expression => ("function expression() { return (", "); }"),
            Self::Spread => ("function expression() { return [", "]; }"),
            Self::Parameters => ("function expression(", ") {}"),
            Self::Declaration => ("function expression() { const ", "; }"),
        };
        (
            format!("{head}{text}{tail}"),
            head.len()..head.len() + text.len(),
        )
    }
}

/// The wrappers to try for a template text, in order, and the one whose
/// error-recovered tree is scored when none parses cleanly. An `{#each}`
/// binding can end with a key, `item (item.id)`, which parses only as a call.
fn template_wrappers(node: Node<'_>, parent: Option<Node<'_>>) -> (&'static [Wrapper], Wrapper) {
    use Wrapper::{Declaration, Expression, Parameters, Spread};
    let Some(parent) = parent else {
        return (&[Expression, Parameters, Declaration], Expression);
    };
    let roles: &'static [Wrapper] = match parent.kind() {
        "attribute_name" => return (&[Spread], Spread),
        "snippet_start" | "then_start" | "catch_start" => &[Parameters],
        "each_start"
            if parent
                .child_by_field_name("parameter")
                .is_some_and(|parameter| parameter.id() == node.id()) =>
        {
            &[Parameters, Expression]
        }
        "const_tag" => &[Declaration],
        "if_start" | "else_if_start" | "each_start" | "await_start" | "key_start"
        | "expression" | "html_tag" | "render_tag" | "debug_tag" => &[Expression],
        _ => &[Expression, Parameters, Declaration],
    };
    (roles, Expression)
}

fn parse_template_expression(
    text: &str,
    language: Language,
    wrappers: &[Wrapper],
    fallback: Wrapper,
) -> Option<(Wrapper, ParsedExpression)> {
    let mut fallback_parsed = None;
    for &wrapper in wrappers {
        let (wrapped, range) = wrapper.wrap(text);
        let Ok(tree) = parse_tree(language, &wrapped) else {
            continue;
        };
        let parsed = ParsedExpression {
            tree,
            wrapped,
            range,
        };
        if !parsed.tree.root_node().has_error() {
            return Some((wrapper, parsed));
        }
        if wrapper == fallback && fallback_parsed.is_none() {
            fallback_parsed = Some(parsed);
        }
    }
    if let Some(parsed) = fallback_parsed {
        return Some((fallback, parsed));
    }
    let (wrapped, range) = fallback.wrap(text);
    let tree = parse_tree(language, &wrapped).ok()?;
    Some((
        fallback,
        ParsedExpression {
            tree,
            wrapped,
            range,
        },
    ))
}

/// Decisions (`complexity` without its base 1) and the widest boolean chain in
/// one template text, parsed with the component's script grammar in the first
/// of its wrappers that parses without `ERROR` or `MISSING` nodes, or else in
/// its fallback wrapper. Functions in the text count inline, and so do the
/// operator nodes that error recovery keeps inside an `ERROR` subtree. `None`
/// when the text's own subtree is higher than `MAX_SYNTAX_DEPTH`; the wrapper's
/// levels do not count. Returns the parsed expression when it used
/// `Wrapper::Expression` so the cognitive walk can reuse it.
fn score_expression(
    node: Node<'_>,
    parent: Option<Node<'_>>,
    source: &str,
    script: Language,
) -> Option<(Score, Option<ParsedExpression>)> {
    let text = node_text(node, source);
    let (wrappers, fallback) = template_wrappers(node, parent);
    let (wrapper, parsed) = parse_template_expression(text, script, wrappers, fallback)?;
    if exceeds_depth_limit(&parsed.tree, parsed.range.clone()) {
        return None;
    }
    let mut score = Score {
        complexity: 0,
        depth: 0,
        bool_ops: 0,
    };
    score_expression_node(
        parsed.tree.root_node(),
        &parsed.wrapped,
        script,
        false,
        &mut score,
    );
    let cached = (wrapper == Wrapper::Expression).then_some(parsed);
    Some((score, cached))
}

fn score_expression_node(
    node: Node<'_>,
    source: &str,
    script: Language,
    in_bool_chain: bool,
    score: &mut Score,
) {
    let operator = is_boolean_operator(node, script, source);
    score.complexity += usize::from(operator || is_conditional_expression(node.kind()));
    if operator && !in_bool_chain {
        score.bool_ops =
            score
                .bool_ops
                .max(boolean_operators_in_chain(node, node.id(), script, source));
    }
    let child_in_bool = if operator {
        true
    } else if node.kind() == "parenthesized_expression" {
        in_bool_chain
    } else {
        false
    };
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        score_expression_node(child, source, script, child_in_bool, score);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree_depth(language: Language, source: &str) -> usize {
        let grammar = language.grammar();
        let mut parser = Parser::new();
        parser.set_language(&grammar).unwrap();
        let tree = parser.parse(source, None).unwrap();
        let mut cursor = tree.walk();
        let (mut depth, mut deepest) = (0, 0);
        loop {
            if cursor.goto_first_child() {
                depth += 1;
                deepest = deepest.max(depth);
                continue;
            }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    return deepest;
                }
                depth -= 1;
            }
        }
    }

    /// Sources whose unit sits exactly at the height limit and one level over
    /// it, for a shape that adds one level per repetition. The unit's node is
    /// `unit_depth` levels below the root, and the deepest node is in the unit.
    fn at_and_over_limit(
        language: Language,
        unit_depth: usize,
        shape: impl Fn(usize) -> String,
    ) -> [String; 2] {
        let height = |source: &str| tree_depth(language, source) - unit_depth;
        let offset = height(&shape(10)) - 10;
        let at = shape(MAX_SYNTAX_DEPTH - offset);
        let over = shape(MAX_SYNTAX_DEPTH - offset + 1);
        assert_eq!(height(&at), MAX_SYNTAX_DEPTH);
        assert_eq!(height(&over), MAX_SYNTAX_DEPTH + 1);
        [at, over]
    }

    #[test]
    fn depth_limit_holds_per_unit_on_a_one_mebibyte_caller_stack() {
        let chain = |terms: usize| format!("function f(a) {{ return {}a; }}", "a + ".repeat(terms));
        let ifs =
            |levels: usize| format!("function f(a) {{ {}{} }}", "if (a) ".repeat(levels), "a;");
        // Nested elements need the most stack per level of any shape measured.
        let elements =
            |levels: usize| format!("{}x{}", "<b>".repeat(levels), "</b>".repeat(levels));
        let [chain_at, chain_over] = at_and_over_limit(Language::JavaScript, 1, chain);
        let [ifs_at, ifs_over] = at_and_over_limit(Language::JavaScript, 1, ifs);
        let [elements_at, elements_over] = at_and_over_limit(Language::Svelte, 0, elements);
        // Next to a unit over the limit: a closure inside it, a function after
        // it, a script function, and a block after a deep template expression,
        // which leaves out the root template unit.
        let script = format!(
            "{}\nfunction g(a) {{ return a; }}",
            chain_over.replace("{ return", "{ const ok = (b) => b; return")
        );
        // A template expression's own subtree counts, not its wrapper: a
        // chain of `n + 1` terms is `n` levels high.
        let expression =
            |levels: usize| format!("<p>{{{}a}}</p>{{#if a}}{{/if}}", "a + ".repeat(levels));
        let expression_at = expression(MAX_SYNTAX_DEPTH);
        let expression_over = expression(MAX_SYNTAX_DEPTH + 1);
        let component = format!("<script>{script}</script>{expression_over}");
        let cases = [
            (Language::JavaScript, chain_at, vec!["f"], false),
            (Language::JavaScript, chain_over, vec![], true),
            (Language::JavaScript, ifs_at, vec!["f"], false),
            (Language::JavaScript, ifs_over, vec![], true),
            (Language::Svelte, elements_at, vec!["<template>"], false),
            (Language::Svelte, elements_over, vec![], true),
            (
                Language::Svelte,
                expression_at,
                vec!["{#if}", "<template>"],
                false,
            ),
            (Language::Svelte, expression_over, vec!["{#if}"], true),
            (Language::JavaScript, script, vec!["ok", "g"], true),
            (Language::Svelte, component, vec!["ok", "g", "{#if}"], true),
        ];
        let outcome = std::thread::Builder::new()
            .stack_size(1 << 20)
            .spawn(move || {
                on_measurement_stack(move || {
                    cases
                        .into_iter()
                        .map(|(language, source, names, deep)| {
                            let parsed = parse_source(language, &source).unwrap();
                            let found = parsed
                                .functions
                                .iter()
                                .map(|unit| unit.function.clone())
                                .collect::<Vec<_>>();
                            (found, parsed.reason(), names, deep)
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap()
            })
            .unwrap()
            .join()
            .unwrap();
        for (index, (found, reason, names, deep)) in outcome.into_iter().enumerate() {
            assert_eq!(found, names, "case {index}");
            let expected = deep.then_some("syntax nesting too deep to measure");
            assert_eq!(reason.as_deref(), expected, "case {index}");
        }
    }

    #[test]
    fn current_grammars_have_no_unclassified_control_flow_candidates() {
        let unknowns = coverage_unknowns();
        let names: Vec<_> = unknowns.iter().map(|(language, _)| *language).collect();
        assert_eq!(
            names,
            [
                "javascript",
                "typescript",
                "tsx",
                "dart",
                "rust",
                "python",
                "go",
                "shell",
                "kotlin",
                "swift",
                "java",
                "csharp",
                "c",
                "cpp",
                "ruby",
                "php",
                "svelte",
            ]
        );
        for (language, kinds) in unknowns {
            assert!(kinds.is_empty(), "{language}: {}", kinds.join(", "));
        }
    }

    #[test]
    fn operators_use_grammar_tokens_only() {
        let functions = parse_source(
            Language::JavaScript,
            "function nested(a,b,c){ return (a && b) + c; }\nfunction text(a){ return a + '||'; }",
        )
        .unwrap()
        .functions;
        assert_eq!(functions[0].complexity, 2);
        assert_eq!(functions[1].complexity, 1);
        assert_eq!(functions[0].bool_ops, 1);
        assert_eq!(functions[1].bool_ops, 0);
    }

    #[test]
    fn boolean_chains_cross_parentheses_but_not_ternaries_or_closures() {
        let cases = [
            (
                Language::JavaScript,
                "function f(a,b,c,d,e){ return a && (b || c) && (() => d || e)(); }",
            ),
            (
                Language::Dart,
                "bool f(a,b,c,d,e) => a && (b || c) && (() => d || e)();",
            ),
            (
                Language::Rust,
                "fn f(a:bool,b:bool,c:bool,d:bool,e:bool)->bool { a && (b || c) && (|| d || e)() }",
            ),
            (
                Language::Python,
                "def f(a,b,c,d,e):\n    return a and (b or c) and (lambda: d or e)()\n",
            ),
            (
                Language::Go,
                "func f(a,b,c,d,e bool) bool { return a && (b || c) && func() bool { return d || e }() }",
            ),
        ];
        for (language, source) in cases {
            let functions = parse_source(language, source).unwrap().functions;
            assert_eq!(functions[0].bool_ops, 3, "{}", language.name());
            assert_eq!(functions[1].bool_ops, 1, "{} closure", language.name());
        }

        let ternary = parse_source(
            Language::TypeScript,
            "function f(a:boolean,b:boolean,c:boolean,d:boolean,e:boolean){ return (a && b) ? (c || d) : e; }",
        )
        .unwrap()
        .functions;
        assert_eq!(ternary[0].bool_ops, 1);
    }

    #[test]
    fn dart_widget_depth_follows_only_widget_slots_in_build_methods() {
        let functions = parse_source(
            Language::Dart,
            r#"
class Screen {
  Widget build(BuildContext context) => Column(children: [
    Padding(padding: EdgeInsets.all(8), child: Builder(
      builder: (context) => Theme.of(context).enabled
          ? Center(child: Text('ok'))
          : const SizedBox(),
    )),
    DecoratedBox(decoration: BoxDecoration(borderRadius: BorderRadius.circular(4))),
  ]);
  Widget helper() => Column(child: Text('no'));
}
"#,
        )
        .unwrap()
        .functions;
        assert_eq!(functions[0].widget_depth, 5);
        assert_eq!(functions[1].widget_depth, 0);
        assert_eq!(functions[2].widget_depth, 0);
    }

    #[test]
    fn else_if_chains_and_try_handlers_share_depth() {
        let javascript = parse_source(
            Language::JavaScript,
            "function chain(x){ if(x===1){} else if(x===2){} else if(x===3){} else{} try{}catch(e){} }",
        )
        .unwrap()
        .functions;
        let rust = parse_source(
            Language::Rust,
            "fn chain(x:u8){ if x==1 {} else if x==2 {} else if x==3 {} else {} }",
        )
        .unwrap()
        .functions;
        let python = parse_source(
            Language::Python,
            "def guarded():\n    try:\n        pass\n    except Exception:\n        pass\n    finally:\n        pass\n",
        )
        .unwrap()
        .functions;
        assert_eq!((javascript[0].complexity, javascript[0].depth), (5, 1));
        assert_eq!((rust[0].complexity, rust[0].depth), (4, 1));
        assert_eq!(python[0].depth, 1);
    }

    #[test]
    fn unbraced_else_control_flow_opens_its_own_level() {
        let javascript = parse_source(
            Language::JavaScript,
            "function branches(x) { if (x) {} else for (;;) { while (x) { if (x) {} } } if (x) {} else try { while (x) { if (x) {} } } catch {} if (x) {} else switch (x) { case 1: while (x) { if (x) {} } } }",
        )
        .unwrap()
        .functions;
        let dart = parse_source(
            Language::Dart,
            "void branches(int x) { if (x > 0) {} else for (;;) { while (x > 0) { if (x > 0) {} } } if (x > 0) {} else try { while (x > 0) { if (x > 0) {} } } catch (_) {} if (x > 0) {} else switch (x) { case 1: while (x > 0) { if (x > 0) {} } } }",
        )
        .unwrap()
        .functions;
        assert_eq!(javascript[0].depth, 4);
        assert_eq!(dart[0].depth, 4);
    }

    #[test]
    fn callbacks_are_anonymous_and_single_arrow_parameter_counts() {
        let functions = parse_source(
            Language::JavaScript,
            "function outer(list){ const mapped = list.map(x => x + 1); return mapped; }",
        )
        .unwrap()
        .functions;
        assert_eq!(functions[0].function, "outer");
        assert_eq!(functions[1].function, "<anonymous>");
        assert_eq!(functions[1].params, 1);
    }

    #[test]
    fn svelte_expressions_are_scored_from_the_syntax_tree() {
        let template = |source: &str| {
            let functions = parse_source(Language::Svelte, source).unwrap().functions;
            let unit = functions.last().unwrap();
            assert_eq!(unit.function, "<template>");
            (unit.complexity, unit.bool_ops)
        };
        assert_eq!(template("<p>{a && b /* || */}</p>"), (2, 1));
        assert_eq!(template("<p>{a || b // && ??\n}</p>"), (2, 1));
        assert_eq!(template("<p>{/a?b?c||d/.test(x)}</p>"), (1, 0));
        assert_eq!(template("<p>{x?.y ?? (a ? b : c)}</p>"), (3, 1));
        assert_eq!(template("<p>{a && b && c} {d || e}</p>"), (4, 2));
        assert_eq!(
            template("<button on:click={() => ok && go()}>x</button>"),
            (2, 1)
        );
        let block = |source: &str| {
            let functions = parse_source(Language::Svelte, source).unwrap().functions;
            assert_eq!(functions[0].function, "{#each}");
            (functions[0].complexity, functions[0].bool_ops)
        };
        assert_eq!(
            block("{#each foo as item (a && b && c && d && e)}{item}{/each}"),
            (6, 4)
        );
        // The grammar splits `has` at `as`; the leading `&&` is an `ERROR`.
        assert_eq!(
            block("{#each has && a && b && c && d && list as item}{item}{/each}"),
            (6, 4)
        );
        assert_eq!(
            block("{#each items as { x = \"a && b && c && d\" }}{x}{/each}"),
            (2, 0)
        );
        // TypeScript reads this `?` as a conditional type, JavaScript as a
        // ternary.
        let conditional_type = "<p>{a as (T extends U ? X : Y)}</p>";
        assert_eq!(template(conditional_type), (2, 0));
        assert_eq!(
            template(&format!("<script lang=\"ts\"></script>{conditional_type}")),
            (1, 0)
        );
    }

    #[test]
    fn svelte_template_texts_are_parsed_in_their_role() {
        let unit = |script: &str, template: &str| {
            let source = format!("<script{script}></script>\n{template}");
            let functions = parse_source(Language::Svelte, &source).unwrap().functions;
            let unit = functions.iter().find(|unit| unit.line == 2).unwrap();
            (unit.function.clone(), unit.complexity, unit.bool_ops)
        };
        let chain = "a && b && c && d && e";
        for (script, typed) in [(" lang=\"ts\"", ": boolean"), ("", "")] {
            let cases = [
                (
                    format!("{{#snippet f(x{typed} = {chain})}}{{x}}{{/snippet}}"),
                    "{#snippet f}",
                    5,
                ),
                (
                    format!("{{#if ok}}{{@const x{typed} = {chain}}}{{x}}{{/if}}"),
                    "{#if}",
                    6,
                ),
                (
                    format!("{{#each a as {{ x = {chain} }}}}{{x}}{{/each}}"),
                    "{#each}",
                    6,
                ),
                (
                    format!("{{#each a as {{ x = {chain} }}, i}}{{x}}{{/each}}"),
                    "{#each}",
                    6,
                ),
                (
                    format!("{{#await p}}{{:then {{ x = {chain} }}}}{{x}}{{/await}}"),
                    "{#await}",
                    6,
                ),
                (
                    format!("{{#await p}}{{:catch {{ x = {chain} }}}}{{x}}{{/await}}"),
                    "{#await}",
                    7,
                ),
            ];
            for (template, name, decisions) in cases {
                let (found, complexity, bool_ops) = unit(script, &template);
                assert_eq!(found, name, "{template}");
                assert_eq!(bool_ops, 4, "{script} {template}");
                assert_eq!(complexity, decisions, "{script} {template}");
            }
        }
        // A key after a pattern parses only as a call, so a binding with a key
        // falls back to the expression wrapper. So does an inline `then` or
        // `catch` binding, which shares one text with the promise. The
        // operator nodes of the recovered tree count, inside `ERROR` nodes too.
        assert_eq!(
            unit("", &format!("{{#each a as x, i ({chain})}}{{x}}{{/each}}")),
            ("{#each}".to_owned(), 6, 4)
        );
        for (script, typed) in [(" lang=\"ts\"", ": boolean"), ("", "")] {
            for (template, name) in [
                (
                    format!("{{#each a as {{ x = {chain} }}, i (k)}}{{x}}{{/each}}"),
                    "{#each}",
                ),
                (
                    format!("{{#each a as {{ x = {chain}, ...r }}, i (k)}}{{x}}{{/each}}"),
                    "{#each}",
                ),
                (
                    format!("{{#await p then {{ x = {chain}, ...r }}}}{{x}}{{/await}}"),
                    "{#await}",
                ),
                (
                    format!("{{#await p catch {{ x = {chain}, ...r }}}}{{x}}{{/await}}"),
                    "{#await}",
                ),
                (
                    format!("{{#await p then [x{typed} = {chain}]}}{{x}}{{/await}}"),
                    "{#await}",
                ),
            ] {
                let (found, complexity, bool_ops) = unit(script, &template);
                assert_eq!(found, name, "{template}");
                assert_eq!((complexity, bool_ops), (6, 4), "{script} {template}");
            }
        }
        // Operator characters in a string add nothing in a recovered tree.
        assert_eq!(
            unit(
                "",
                "{#await p then { x = \"a && b || c\", ...r }}{x}{/await}"
            ),
            ("{#await}".to_owned(), 2, 0)
        );
    }

    #[test]
    fn svelte_scripts_come_from_script_elements() {
        let source = "<!-- <script>function hidden(a) { return a; }</script> -->\n\
            <script context=\"module\" lang='typescript'>\nfunction first(a: number) { return a; }\n</script>\n\
            <script module>\nfunction second(a) { return a; }\n</script>\n\
            <script lang=ts>\nfunction third(a: number) { return a; }\n</script>\n\
            <script>\nfunction fourth(a, b) { return a; }\n</script>\n";
        let functions = parse_source(Language::Svelte, source).unwrap().functions;
        let names = functions
            .iter()
            .map(|item| (item.function.as_str(), item.line, item.params))
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            [
                ("<template>", 1, 0),
                ("first", 3, 1),
                ("second", 6, 1),
                ("third", 9, 1),
                ("fourth", 12, 2),
            ]
        );
        let first = &functions[1];
        assert_eq!(
            &source[first.span.0..first.span.1],
            "function first(a: number) { return a; }"
        );

        // A string such as "</scripts>" splits the content into `raw_text` and
        // an `ERROR` node. Inside a `script_element`, the content up to the
        // end tag is still measured; outside one, the file is incomplete.
        let recovered =
            "<script>const t = \"</scripts>\"; function after(a) {}</script>\n<style>.a{}</style>";
        let recovered = parse_source(Language::Svelte, recovered).unwrap();
        assert_eq!(recovered.functions[0].function, "after");
        assert!(recovered.unmeasured.is_empty());
        let damaged = "<script>const t = \"</scripture>\"; function lost(a) { return a; }</script>\n\
            <script module>function kept(a) { return a; }</script>";
        let damaged = parse_source(Language::Svelte, damaged).unwrap();
        let names = damaged
            .functions
            .iter()
            .map(|item| item.function.as_str())
            .collect::<Vec<_>>();
        assert_eq!(names, ["<template>", "kept"]);
        assert_eq!(damaged.unmeasured, [Unmeasured::ScriptBlock]);
    }

    #[test]
    fn line_index_prefix_matches_boundary_and_interior_comments() {
        let source = "\
/* before */ function outer() { // trailing
  // comment-only line
  const inner = () => {
    /* block
       comment */
    return 1;
  };
  return inner();
} /* after */
";
        let parsed = parse_source(Language::JavaScript, source).unwrap();
        let names = parsed
            .functions
            .iter()
            .map(|item| (item.function.as_str(), item.lines))
            .collect::<Vec<_>>();
        assert_eq!(names, [("outer", 6), ("inner", 3)]);
    }

    #[test]
    fn left_out_nested_callbacks_keep_names_and_measure_without_parent_walks() {
        let n = 200;
        let source = format!(
            "const top = {};\n",
            "f(()=>".repeat(n) + &"!".repeat(MAX_SYNTAX_DEPTH + 100) + "x" + &")".repeat(n)
        );
        let parsed = parse_source(Language::JavaScript, &source).unwrap();
        assert_eq!(parsed.functions.len(), 0);
        assert_eq!(parsed.left_out.len(), n);
        assert!(parsed.left_out.iter().all(|item| item.function == "<anonymous>"));
        assert_eq!(parsed.unmeasured, [Unmeasured::TooDeep]);
    }

    #[test]
    fn wildcard_arms_and_svelte_strings_are_exact() {
        let dart = parse_source(
            Language::Dart,
            "int choose(int x) => switch (x) { 1 => 1, _ => 0 };",
        )
        .unwrap()
        .functions;
        let rust = parse_source(
            Language::Rust,
            "fn choose(default_value:u8)->u8 { match default_value { 0 => 1, default_value => 2 } }",
        )
        .unwrap()
        .functions;
        let guarded_dart = parse_source(
            Language::Dart,
            "int guarded(int v) => switch (v) { _ when v > 0 => 1, _ => 2 };",
        )
        .unwrap()
        .functions;
        let named_dart = parse_source(
            Language::Dart,
            "int named(int defaultValue) => switch (defaultValue) { defaultValue => 1 };",
        )
        .unwrap()
        .functions;
        let svelte = parse_source(
            Language::Svelte,
            "<p>{\"question? && ||\"} {`s: ${ready && v}`}</p>",
        )
        .unwrap()
        .functions;
        let shell = parse_source(
            Language::Shell,
            "choose() {\n  case \"$1\" in\n    *|foo) echo 1 ;;\n    \"*\") echo 2 ;;\n    '*') echo 3 ;;\n    \\*) echo 4 ;;\n    (*) echo 5 ;;\n  esac\n}\n",
        )
        .unwrap()
        .functions;
        assert_eq!(dart[0].complexity, 2);
        assert_eq!(guarded_dart[0].complexity, 2);
        assert_eq!(named_dart[0].complexity, 2);
        assert_eq!(rust[0].complexity, 3);
        assert_eq!(svelte[0].complexity, 2);
        // 4 non-default arms (*|foo, "*", '*', \*) + base 1 = 5; (*) is default.
        assert_eq!(shell[0].complexity, 5);
    }

    #[test]
    fn shell_function_redirects_and_heredocs_belong_to_their_unit() {
        let cases = [
            (
                "f() { :; } > \"$(if true; then echo out; fi)\"\n",
                vec![("f", 2, 1, 1, 1)],
            ),
            (
                "f() { :; } > \"$(if a; then :; fi)\" 2> \"$(if b; then :; fi)\"\n",
                vec![("f", 3, 2, 1, 1)],
            ),
            (
                "f() { cat; } <<EOF\n$(if true; then echo out; fi)\nEOF\n",
                vec![("f", 2, 1, 1, 3)],
            ),
            (
                "f() { cat; } <<'EOF'\n$(if true; then echo out; fi)\nEOF\n",
                vec![("f", 1, 0, 0, 3)],
            ),
            (
                "outer() {\n  inner() { cat; } <<EOF\n$(if true; then echo hi; fi)\nEOF\n}\n",
                vec![("outer", 1, 0, 0, 5), ("inner", 2, 1, 1, 4)],
            ),
            (
                "f() { cat; } <<EOF && if true; then :; fi\nhello\nEOF\n",
                vec![("f", 1, 0, 0, 3)],
            ),
            (
                "f() { cat; } <<EOF | while read -r line; do :; done\nhello\nEOF\n",
                vec![("f", 1, 0, 0, 3)],
            ),
            (
                "f() { cat; } <<EOF > \"$(if a; then :; fi)\" && if b; then :; fi\n$(if c; then :; fi)\nEOF\n",
                vec![("f", 3, 2, 1, 3)],
            ),
        ];
        for (source, expected) in cases {
            let units = parse_source(Language::Shell, source).unwrap().functions;
            let actual: Vec<_> = units
                .iter()
                .map(|u| (u.function.as_str(), u.complexity, u.cognitive, u.depth, u.end_line))
                .collect();
            assert_eq!(actual, expected, "{source}");
        }
        let heredoc = "f() { cat; } <<EOF\n$(if true; then echo out; fi)\nEOF\n";
        let unit = &parse_source(Language::Shell, heredoc).unwrap().functions[0];
        assert!(heredoc[unit.span.0..unit.span.1].contains("EOF"));
    }

    #[test]
    fn kotlin_guards_bodyless_decls_destructuring_and_labeled_returns() {
        let source = r#"
interface Api {
    fun ping(x: Int = if (true) 1 else 2): Int
}
class Box(val n: Int) {
    constructor(s: String) : this(s.length)
    constructor(x: Int, y: Int = if (true) 1 else 2) : this(x + y) {}
}
fun classify(x: Any, ok: Boolean): Int = when (x) {
    is Int if x > 0 && ok -> 1
    else -> 0
}
fun lambdas(items: List<Pair<Int, Int>>) {
    val empty = {}
    val pair = { (a, b): Pair<Int, Int>, c: Int -> a + b + c }
    items.forEach { if (it.first == 0) return@forEach }
}
"#;
        let units = parse_source(Language::Kotlin, source).unwrap().functions;
        let summary: Vec<_> = units
            .iter()
            .map(|u| {
                (
                    u.function.as_str(),
                    u.complexity,
                    u.cognitive,
                    u.depth,
                    u.params,
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                ("Box.constructor", 1, 0, 0, 2),
                ("classify", 3, 2, 1, 2),
                ("lambdas", 1, 0, 0, 1),
                ("empty", 1, 0, 0, 0),
                ("pair", 1, 0, 0, 2),
                ("<anonymous>", 2, 1, 1, 0),
            ]
        );
    }

    #[test]
    fn swift_empty_else_subscripts_and_branch_chain_boundaries() {
        let source = r#"
struct Grid {
    subscript(a: Int = true ? 1 : 0, b: Int, c: Int, d: Int, e: Int, f: Int, g: Int) -> Int {
        return a > 0 ? a : 0
    }
    subscript(index: Int) -> Int {
        get { return index }
        set(next) { _ = next }
    }
}
func emptyElse(_ a: Bool) {
    if a {
        print(a)
    } else {}
}
func branchBreak(_ a: Bool, _ b: Bool, _ flag: Bool, _ c: Bool, _ d: Bool, _ e: Bool) -> Bool {
    return (a && b) && (if flag { c && d } else { d && e })
}
func closures() {
    let first = 0, handler = { (x: Int) in x }
    let empty = {}
    let labeled = (x: true && false)
    _ = (first, handler, empty, labeled)
}
"#;
        let units = parse_source(Language::Swift, source).unwrap().functions;
        let summary: Vec<_> = units
            .iter()
            .map(|u| {
                (
                    u.function.as_str(),
                    u.complexity,
                    u.cognitive,
                    u.depth,
                    u.params,
                    u.bool_ops,
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                ("Grid.subscript", 2, 1, 0, 7, 0),
                ("Grid.get", 1, 0, 0, 0, 0),
                ("Grid.set", 1, 0, 0, 1, 0),
                ("emptyElse", 2, 2, 1, 1, 0),
                ("branchBreak", 6, 5, 1, 6, 2),
                ("closures", 2, 1, 0, 0, 1),
                ("handler", 1, 0, 0, 1, 0),
                ("empty", 1, 0, 0, 0, 0),
            ]
        );
    }

    #[test]
    fn java_lambdas_records_switches_and_receivers() {
        let source = r#"
interface Greeter {
    void abstractMethod(int a);
    default int greet(int x) {
        return x > 0 ? x : 0;
    }
}
record Point(int x, int y) {
    Point {
        record Local(int a, int b, int c, int d, int e, int f, int g) {}
        if (x < 0) {
            throw new IllegalArgumentException();
        }
    }
}
class Box {
    static {
        record Local(int a, int b, int c, int d, int e, int f, int g) {}
        if (true) {
            System.out.println("init");
        }
    }
    int withReceiver(Box this, int a, /* comment */ int... rest) {
        return a + rest.length;
    }
    boolean branchBreak(boolean a, boolean b, int mode, boolean c, boolean d) {
        return (a && b) && switch (mode) {
            case 1 -> c && d;
            default -> false;
        };
    }
    void lambdas() {
        java.util.function.IntUnaryOperator single = x -> x > 0 ? x : 0;
        java.util.function.IntBinaryOperator pair = (x, /* note */ y) -> x + y;
        SevenFn selfNamed = (self, b, c, d, e, f, g) -> self;
        Runnable empty = () -> {};
    }
}
"#;
        let units = parse_source(Language::Java, source).unwrap().functions;
        let summary: Vec<_> = units
            .iter()
            .map(|u| {
                (
                    u.function.as_str(),
                    u.complexity,
                    u.cognitive,
                    u.depth,
                    u.params,
                    u.bool_ops,
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                ("Greeter.greet", 2, 1, 0, 1, 0),
                ("Point.Point", 2, 1, 1, 0, 0),
                ("Box.static", 2, 1, 1, 0, 0),
                ("Box.withReceiver", 1, 0, 0, 2, 0),
                ("Box.branchBreak", 5, 3, 1, 5, 2),
                ("Box.lambdas", 1, 0, 0, 0, 0),
                ("single", 2, 1, 0, 1, 0),
                ("pair", 1, 0, 0, 2, 0),
                ("selfNamed", 1, 0, 0, 7, 0),
                ("empty", 1, 0, 0, 0, 0),
            ]
        );
    }

    #[test]
    fn csharp_accessors_indexers_switch_expressions_and_params_arrays() {
        let source = r#"
public interface IBase {
    void SkipMe(int a);
}
public class Grid : IBase {
    public int AutoProp { get; set; } = 0;
    public System.Func<int, int> Handler { get; } = x => x > 0 ? x : 0;
    public int ExprProp => true ? 1 : 0;
    public int GetterWithLocal {
        get {
            int Local(int a, int b, int c, int d, int e, int f, int g) => a;
            return Local(1, 2, 3, 4, 5, 6, 7);
        }
    }
    public int this[int row, /* note */ params int[] rest] => row > 0 ? row : rest.Length;
    public int WithDefault(int a = true ? 1 : 0, /* note */ params int[] rest) => a + rest.Length;
    public void SkipMe(int a) {}
    public int SwitchGuard(int x, bool flag) => x switch {
        1 => 10,
        _ when flag => 20,
        _ => 0,
    };
    public void Lambdas() {
        System.Func<int, int> single = x => x + 1;
        RefSeven implicitSeven = (ref a, ref b, ref c, ref d, ref e, ref f, ref g) => a;
        MixedOut mixedMod = (x, out y) => { y = x; };
        var selfNamed = (int self, int b, int c, int d, int e, int f, int g) => self;
        System.Action bareDel = delegate {
            System.Func<int, int, int> inner = (a, b) => a + b;
        };
        System.Func<int, int> del = delegate(int y) { return y; };
    }
}
"#;
        let units = parse_source(Language::CSharp, source).unwrap().functions;
        let summary: Vec<_> = units
            .iter()
            .map(|u| {
                (
                    u.function.as_str(),
                    u.complexity,
                    u.cognitive,
                    u.depth,
                    u.params,
                    u.bool_ops,
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                ("Handler", 2, 1, 0, 1, 0),
                ("Grid.ExprProp", 2, 1, 0, 0, 0),
                ("Grid.get", 1, 0, 0, 0, 0),
                ("Local", 1, 0, 0, 7, 0),
                ("Grid.this", 2, 1, 0, 2, 0),
                ("Grid.WithDefault", 1, 0, 0, 2, 0),
                ("Grid.SkipMe", 1, 0, 0, 1, 0),
                ("Grid.SwitchGuard", 3, 1, 1, 2, 0),
                ("Grid.Lambdas", 1, 0, 0, 0, 0),
                ("single", 1, 0, 0, 1, 0),
                ("implicitSeven", 1, 0, 0, 7, 0),
                ("mixedMod", 1, 0, 0, 2, 0),
                ("selfNamed", 1, 0, 0, 7, 0),
                ("bareDel", 1, 0, 0, 0, 0),
                ("inner", 1, 0, 0, 2, 0),
                ("del", 1, 0, 0, 1, 0),
            ]
        );
    }

    #[test]
    fn c_and_cpp_declarators_void_params_lambdas_and_alt_tokens() {
        let c_source = r#"
int proto(int a, int b);
int no_params(void) { return 1; }
int ptr_param(void *p) { return p != 0 ? 1 : 0; }
int *returning_ptr(int self, /* note */ int b, ...) { return 0; }
int (*returning_fn_ptr(int a))(int x, int y, int z) { return 0; }
int (/* note */ paren_named)(int a) {
#if A && B && C && D && E
    return a;
#elif F || G
    return a > 0 ? a : 0;
#else
    return 0;
#endif
}
"#;
        let c_units: Vec<_> = parse_source(Language::C, c_source)
            .unwrap()
            .functions
            .into_iter()
            .map(|u| (u.function, u.complexity, u.cognitive, u.params, u.bool_ops))
            .collect();
        assert_eq!(
            c_units,
            [
                ("no_params".into(), 1, 0, 0, 0),
                ("ptr_param".into(), 2, 1, 1, 0),
                ("returning_ptr".into(), 1, 0, 3, 0),
                ("returning_fn_ptr".into(), 1, 0, 1, 0),
                ("paren_named".into(), 2, 1, 1, 0),
            ]
        );

        let cpp_source = r#"
struct Box {
    Box() = default;
    Box(const Box&) = delete;
    Box(int x) try {
        if (x) {
            throw x;
        }
    } catch (...) {}
    explicit operator bool() const { return true; }
    operator int*() const { return nullptr; }
    int inline_method(int x = true ? 1 : 0) {
#if A && B && C && D && E
        return x;
#endif
    }
    ~Box() {}
};
Box::operator int() const { return 1; }
ns::Box::operator bool() const { return true; }
int Box::out_of_line(int a, /* note */ int b) {
    auto bare = [&] { int local_proto(int a, int b, int c, int d, int e, int f, int g); return a; };
    auto alt = [](bool x, bool y, bool z) { return x and y or z; };
    return bare() + (alt(true, false, true) ? 1 : 0);
}
"#;
        let cpp_units: Vec<_> = parse_source(Language::Cpp, cpp_source)
            .unwrap()
            .functions
            .into_iter()
            .map(|u| (u.function, u.complexity, u.cognitive, u.params, u.bool_ops))
            .collect();
        assert_eq!(
            cpp_units,
            [
                ("Box.Box".into(), 3, 2, 1, 0),
                ("Box.operator bool".into(), 1, 0, 0, 0),
                ("Box.operator int*".into(), 1, 0, 0, 0),
                ("Box.inline_method".into(), 1, 0, 1, 0),
                ("Box.~Box".into(), 1, 0, 0, 0),
                ("Box::operator int".into(), 1, 0, 0, 0),
                ("ns::Box::operator bool".into(), 1, 0, 0, 0),
                ("Box::out_of_line".into(), 2, 1, 2, 0),
                ("bare".into(), 1, 0, 0, 0),
                ("alt".into(), 3, 2, 3, 2),
            ]
        );
    }

    #[test]
    fn ruby_modifiers_empty_bodies_pattern_matching_and_lambdas() {
        let source = r#"
class Box
  def empty_with_default(x = (true ? 1 : 0))
  end

  def self.singleton(a, /* not ruby */ b = 1, *args, key: 2, **kwargs, &blk)
    return a if b > 0
  end

  def bare_begin_vs_rescue(a, b)
    x = begin
      a + b
    end
    y = begin
      x
    rescue StandardError
      0
    end
    y
  end

  def branch_break(a, b, flag, c, d, e)
    (a && b) && (if flag then c && d else d && e end)
  end

  def lambdas
    handler = ->(x, y = 1) { x > 0 ? x : y }
    bare = -> { ->(a, b, c, d, e, f, g) { a } }
    [handler, bare]
  end
end
"#;
        let source = source.replace("/* not ruby */", "# comment\n    ");
        let units: Vec<_> = parse_source(Language::Ruby, &source)
            .unwrap()
            .functions
            .into_iter()
            .map(|u| (u.function, u.complexity, u.cognitive, u.depth, u.params, u.bool_ops))
            .collect();
        assert_eq!(
            units,
            [
                ("Box.empty_with_default".into(), 1, 0, 0, 1, 0),
                ("Box.singleton".into(), 2, 1, 1, 6, 0),
                ("Box.bare_begin_vs_rescue".into(), 2, 1, 1, 2, 0),
                ("Box.branch_break".into(), 6, 5, 1, 6, 2),
                ("Box.lambdas".into(), 1, 0, 0, 0, 0),
                ("handler".into(), 2, 1, 0, 2, 0),
                ("bare".into(), 1, 0, 0, 0, 0),
                ("<anonymous>".into(), 1, 0, 0, 7, 0),
            ]
        );
    }

    #[test]
    fn ruby_case_rescue_wildcard_and_lambda_bindings() {
        let source = r#"
def case_else_nested(x, flag)
  case x
  when 1 then 1
  else
    if flag then 2 else 3 end
  end
end

def case_match_nested(x, flag)
  case x
  in 1
    if flag then 1 end
  in _
    0
  end
end

def rescue_and_multi_parens(flag)
  a = (flag ? 1 : 0) rescue 0
  b = 0 rescue (flag ? 1 : 0)
  lazy ||= ->(x) { x }
  grouped = (->(x) { x })
  multi = (a; ->(x) { x })
  [a, b, lazy, grouped, multi]
end
"#;
        let units: Vec<_> = parse_source(Language::Ruby, source)
            .unwrap()
            .functions
            .into_iter()
            .map(|u| (u.function, u.complexity, u.cognitive, u.depth, u.bool_ops))
            .collect();
        assert_eq!(
            units,
            [
                ("case_else_nested".into(), 3, 4, 2, 0),
                ("case_match_nested".into(), 3, 3, 2, 0),
                ("rescue_and_multi_parens".into(), 6, 6, 0, 1),
                ("lazy".into(), 1, 0, 0, 0),
                ("grouped".into(), 1, 0, 0, 0),
                ("<anonymous>".into(), 1, 0, 0, 0),
            ]
        );
        let rust_tuple = parse_source(Language::Rust, "fn f() { let handlers = (|x: i32| x,); }")
            .unwrap();
        let names: Vec<_> = rust_tuple.functions.iter().map(|u| u.function.as_str()).collect();
        assert_eq!(names, ["f", "<anonymous>"]);
    }

    #[test]
    fn php_match_promoted_params_elseif_and_closures() {
        let source = r#"<?php
interface Contract {
    public function skipMe(int $a): int;
}
class Box implements Contract {
    public function __construct(
        private int $a = 1,
        /* note */ public int $b = 2,
        int ...$rest,
    ) {}
    public function skipMe(int $a): int {
        return $a;
    }
    public function branchBreak(bool $a, bool $b, int $mode, bool $c, bool $d): bool {
        return ($a && $b) && match ($mode) {
            1 => $c && $d,
            default => false,
        };
    }
    public function elseIfForms(int $x): int {
        if ($x === 1) {
            return 1;
        } elseif ($x === 2) {
            return 2;
        } else if ($x === 3) {
            return 3;
        } else {
            return 0;
        }
    }
    public function closures(): array {
        $arrow = fn(int $x) => $x > 0 ? $x : 0;
        $lazy ??= fn(int $x) => $x + 1;
        $anon = function (int $self, int $b, int $c, int $d, int $e, int $f, int $g) {
            return $self;
        };
        return [$arrow, $lazy, $anon];
    }
    public string $label {
        get {
            $inner = fn($a, $b, $c, $d, $e, $f, $g) => $a;
            return $inner('ok', 1, 2, 3, 4, 5, 6);
        }
        set(string $v) {
            if ($v !== '' AND $v !== 'none') {
                $this->label = $v;
            }
        }
    }
    public function make(): object {
        return new class {
            public function run(): int {
                return 1;
            }
        };
    }
}
"#;
        let units: Vec<_> = parse_source(Language::Php, source)
            .unwrap()
            .functions
            .into_iter()
            .map(|u| (u.function, u.complexity, u.cognitive, u.depth, u.params, u.bool_ops))
            .collect();
        assert_eq!(
            units,
            [
                ("Box.__construct".into(), 1, 0, 0, 3, 0),
                ("Box.skipMe".into(), 1, 0, 0, 1, 0),
                ("Box.branchBreak".into(), 5, 3, 1, 5, 2),
                ("Box.elseIfForms".into(), 4, 4, 1, 1, 0),
                ("Box.closures".into(), 2, 1, 0, 0, 1),
                ("$arrow".into(), 2, 1, 0, 1, 0),
                ("$lazy".into(), 1, 0, 0, 1, 0),
                ("$anon".into(), 1, 0, 0, 7, 0),
                ("Box.get".into(), 1, 0, 0, 0, 0),
                ("$inner".into(), 1, 0, 0, 7, 0),
                ("Box.set".into(), 3, 2, 1, 1, 1),
                ("Box.make".into(), 1, 0, 0, 0, 0),
                ("run".into(), 1, 0, 0, 0, 0),
            ]
        );
    }
}
