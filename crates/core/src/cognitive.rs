//! Cognitive complexity, as pinned in the "Cognitive complexity" section of
//! `docs/spec.md`. This traversal is deliberately separate from the cyclomatic
//! one in `language.rs`: the two count different things and must not share
//! classification.

use std::collections::HashMap;

use serde::Serialize;
use tree_sitter::Node;

use crate::{
    language::{
        Language, ParsedExpression, Wrapper, exceeds_depth_limit, is_dart_handler, is_function,
        is_grouping_parens, is_nested_function, node_text, parse_tree, skip_preproc_condition,
        visit_unit_parts,
    },
    languages::{JumpLabel, LanguageDef, UnfieldedHeader},
};

/// One cognitive increment: where it sits in the file (1-based line, and
/// 1-based column in bytes), how much it adds, the construct that adds it, and
/// the nesting level it paid for (`None` for flat increments).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Increment {
    pub line: usize,
    pub column: usize,
    pub add: usize,
    pub construct: &'static str,
    pub nesting: Option<usize>,
}

/// Where the text a walk parses starts in the file, so that every increment
/// gets its file position. `skip` is the length of the wrapper prefix that a
/// template text is parsed behind. The prefix holds no line break, so it
/// shifts only the columns of the text's first row.
#[derive(Clone, Copy, Default)]
pub(crate) struct Origin {
    pub(crate) row: usize,
    pub(crate) column: usize,
    pub(crate) skip: usize,
}

impl Origin {
    fn increment(
        self,
        node: Node<'_>,
        add: usize,
        construct: &'static str,
        nesting: Option<usize>,
    ) -> Increment {
        let point = node.start_position();
        let column = if point.row == 0 {
            self.column + point.column.saturating_sub(self.skip)
        } else {
            point.column
        };
        Increment {
            line: self.row + point.row + 1,
            column: column + 1,
            add,
            construct,
            nesting,
        }
    }
}

/// Header fields stay at the construct's own nesting level; every other part
/// of a structural construct sits one level deeper.
const HEADER_FIELDS: &[&str] = &[
    "condition",
    "initializer",
    "init",
    "increment",
    "update",
    "left",
    "right",
    "value",
    "subject",
    "pattern",
    "alias",
    "parameter",
    "variable",
    "item",
    "collection",
    "expr",
];

/// Each variant carries the construct label `explain` prints; a sequence
/// carries its operator.
enum Kind {
    Structural(&'static str),
    If,
    /// Python comprehension clauses: `1 + nesting`, but they raise nesting for
    /// nothing.
    FlatStructural(&'static str),
    Flat(&'static str),
    Sequence(&'static str),
    /// A logical assignment (`&&=`, `||=`, `??=`): a flat increment at its
    /// operator.
    Assignment(&'static str),
}

/// Scores one function. `origin` is where `source` starts in the file (a
/// Svelte `<script>` block is parsed on its own). With `trace`, every
/// increment is also pushed there, with its file position.
pub(crate) fn measure_function(
    node: Node<'_>,
    language: Language,
    source: &str,
    origin: Origin,
    trace: Option<&mut Vec<Increment>>,
) -> usize {
    let mut walk = Walk {
        language,
        source,
        root_id: node.id(),
        template: false,
        score: 0,
        trace,
        origin,
    };
    visit_unit_parts(node, language, |part| {
        walk.visit(part, None, 0, None);
    });
    walk.score
}

struct Walk<'s, 't> {
    language: Language,
    source: &'s str,
    root_id: usize,
    /// Svelte template expressions: functions count inline and `ERROR`
    /// subtrees add nothing.
    template: bool,
    score: usize,
    /// Present only when the caller asks for the increments.
    trace: Option<&'t mut Vec<Increment>>,
    /// Where `source` starts in the file.
    origin: Origin,
}

impl Walk<'_, '_> {
    /// The only place the score grows, so the score is the sum of the
    /// recorded increments.
    fn add(&mut self, node: Node<'_>, add: usize, construct: &'static str, nesting: Option<usize>) {
        self.score += add;
        if let Some(trace) = self.trace.as_deref_mut() {
            trace.push(self.origin.increment(node, add, construct, nesting));
        }
    }

    fn visit(
        &mut self,
        node: Node<'_>,
        parent: Option<Node<'_>>,
        level: usize,
        sequence: Option<&'static str>,
    ) {
        if node.id() != self.root_id && is_nested_function(self.language, node) && !self.template {
            return;
        }
        if self.template && node.is_error() {
            return;
        }
        match self.kind(node, parent) {
            Some(Kind::If) => {
                self.add(node, 1 + level, "if", Some(level));
                self.visit_if(node, level);
            }
            Some(Kind::Structural(construct)) => {
                self.add(node, 1 + level, construct, Some(level));
                self.visit_parts(node, level);
            }
            Some(Kind::FlatStructural(construct)) => {
                self.add(node, 1 + level, construct, Some(level));
                self.visit_children(node, level, None);
            }
            Some(Kind::Flat(construct)) => {
                self.add(node, 1, construct, None);
                self.visit_children(node, level, None);
            }
            Some(Kind::Sequence(operator)) => {
                if sequence != Some(operator) {
                    self.add(self.operator(node), 1, sequence_label(operator), None);
                }
                self.visit_children(node, level, Some(operator));
            }
            Some(Kind::Assignment(construct)) => {
                self.add(self.operator(node), 1, construct, None);
                self.visit_children(node, level, None);
            }
            None => {
                let next_sequence = if is_grouping_parens(node) {
                    sequence
                } else {
                    None
                };
                self.visit_children(node, level, next_sequence);
            }
        }
    }

    /// Where the increment of a sequence or logical assignment sits. Only a
    /// trace needs the position, so the score alone looks up no token.
    fn operator<'tree>(&self, node: Node<'tree>) -> Node<'tree> {
        if self.trace.is_some() {
            operator_token(node)
        } else {
            node
        }
    }

    fn visit_children(&mut self, node: Node<'_>, level: usize, sequence: Option<&'static str>) {
        let mut cursor = node.walk();
        for (index, child) in node.children(&mut cursor).enumerate() {
            if skip_preproc_condition(node, index, child) {
                continue;
            }
            self.visit(child, Some(node), level, sequence);
        }
    }

    /// Header parts at `level`, body parts at `level + 1`.
    fn visit_parts(&mut self, node: Node<'_>, level: usize) {
        let mut seen_body = false;
        let mut named_index = 0;
        let mut cursor = node.walk();
        for (index, child) in node.children(&mut cursor).enumerate() {
            if !child.is_named() || child.is_extra() {
                continue;
            }
            let field = node.field_name_for_child(index as u32);
            let header = match field {
                Some(field) => {
                    HEADER_FIELDS.contains(&field)
                        || (node.kind() == "rescue_modifier" && field == "body")
                }
                None => self.unfielded_header(node, child, named_index, seen_body),
            };
            seen_body |= field.is_some() && !header;
            named_index += 1;
            self.visit(child, Some(node), level + usize::from(!header), None);
        }
    }

    fn unfielded_header(
        &self,
        parent: Node<'_>,
        child: Node<'_>,
        named_index: usize,
        seen_body: bool,
    ) -> bool {
        let parent_kind = parent.kind();
        let rule = self
            .language
            .def()
            .cognitive_unfielded_headers
            .iter()
            .find(|(kind, _)| *kind == parent_kind)
            .map(|(_, rule)| *rule);
        match rule {
            Some(UnfieldedHeader::Index(index)) => named_index == index,
            Some(UnfieldedHeader::NotKind(body_kind)) => child.kind() != body_kind,
            Some(UnfieldedHeader::Never) => false,
            None => !seen_body,
        }
    }

    /// Condition at the chain's level, consequence one deeper, and the
    /// alternative continues the chain. Python lists each `elif` and `else` as
    /// its own `alternative`; elsewhere an alternative can span several
    /// children (a Dart cascade), which still form one `else`.
    fn visit_if(&mut self, node: Node<'_>, level: usize) {
        if self.language.def().cognitive_then_if {
            return self.visit_then_if(node, level);
        }
        if self.language.def().cognitive_else_node_if {
            return self.visit_else_node_if(node, level);
        }
        let mut else_charged = false;
        let mut cursor = node.walk();
        for (index, child) in node.children(&mut cursor).enumerate() {
            if !child.is_named() {
                continue;
            }
            match node.field_name_for_child(index as u32) {
                Some("consequence") => self.visit(child, Some(node), level + 1, None),
                Some("alternative") if else_charged => {
                    self.visit(child, Some(node), level + 1, None);
                }
                Some("alternative") => {
                    else_charged = !self.language.def().cognitive_multi_alternative_if;
                    self.visit_alternative(node, child, level);
                }
                _ => self.visit(child, Some(node), level, None),
            }
        }
    }

    fn visit_then_if(&mut self, node: Node<'_>, level: usize) {
        let mut seen_then = false;
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            if !child.is_named() {
                seen_then |= child.kind() == "then";
                continue;
            }
            match child.kind() {
                "elif_clause" => {
                    self.add(child, 1, "else if", None);
                    self.visit_then_if(child, level);
                }
                "else_clause" => {
                    self.add(child, 1, "else", None);
                    self.visit_children(child, level + 1, None);
                }
                _ => self.visit(child, Some(node), level + usize::from(seen_then), None),
            }
        }
    }

    fn visit_else_node_if(&mut self, node: Node<'_>, level: usize) {
        let mut else_node = None;
        let mut cursor = node.walk();
        for (index, child) in node.children(&mut cursor).enumerate() {
            if !child.is_named() || child.is_extra() {
                continue;
            }
            if child.kind() == "else" {
                else_node = Some(child);
            } else if node.field_name_for_child(index as u32) == Some("condition") {
                self.visit(child, Some(node), level, None);
            } else if let Some(else_kw) = else_node.take() {
                if child.kind() == node.kind() {
                    self.add(else_kw, 1, "else if", None);
                    self.visit_else_node_if(child, level);
                } else {
                    self.add(else_kw, 1, "else", None);
                    self.visit(child, Some(node), level + 1, None);
                }
            } else {
                self.visit(child, Some(node), level + 1, None);
            }
        }
        if let Some(else_kw) = else_node {
            self.add(else_kw, 1, "else", None);
        }
    }

    fn visit_alternative(&mut self, owner: Node<'_>, alternative: Node<'_>, level: usize) {
        // Where the `else` is: the clause, or else the owner's `else` token.
        // Only a trace needs the token.
        let position = if alternative.kind() == "else_clause" || self.trace.is_none() {
            alternative
        } else {
            anonymous_child(owner, &["else"]).unwrap_or(alternative)
        };
        match alternative.kind() {
            "elif_clause" | "elsif" => {
                self.add(alternative, 1, "else if", None);
                return self.visit_if(alternative, level);
            }
            "else_clause" if self.language.def().cognitive_multi_alternative_if => {
                self.add(alternative, 1, "else", None);
                return self.visit_children(alternative, level + 1, None);
            }
            _ => {}
        }
        let inner = if matches!(alternative.kind(), "else_clause" | "control_structure_body") {
            first_code_child(alternative)
        } else {
            Some(alternative)
        };
        match inner {
            Some(inner) if inner.kind() == owner.kind() => {
                self.add(position, 1, "else if", None);
                self.visit_if(inner, level);
            }
            _ => {
                self.add(position, 1, "else", None);
                self.visit(alternative, Some(owner), level + 1, None);
            }
        }
    }

    fn kind(&self, node: Node<'_>, parent: Option<Node<'_>>) -> Option<Kind> {
        classify_kind(self.language.def(), node, parent, self.source)
    }
}

fn classify_kind(
    def: &LanguageDef,
    node: Node<'_>,
    parent: Option<Node<'_>>,
    source: &str,
) -> Option<Kind> {
    let kind = node.kind();
    if def.cognitive_if_kinds.contains(&kind) {
        return Some(Kind::If);
    }
    if let Some((_, label)) = def.cognitive_structural.iter().find(|(k, _)| *k == kind) {
        return Some(Kind::Structural(label));
    }
    if def.try_handler_block && is_dart_handler(node, parent) {
        return Some(Kind::Structural("catch"));
    }
    classify_special_kind(def, node, parent, source)
}

fn classify_special_kind(
    def: &LanguageDef,
    node: Node<'_>,
    parent: Option<Node<'_>>,
    source: &str,
) -> Option<Kind> {
    let kind = node.kind();
    if let Some((_, label)) = def
        .cognitive_alternative_field
        .iter()
        .find(|(k, _)| *k == kind)
    {
        return node
            .child_by_field_name("alternative")
            .map(|_| Kind::Structural(label));
    }
    if let Some((_, label, excluded_parent)) = def
        .cognitive_flat_structural
        .iter()
        .find(|(k, _, _)| *k == kind)
    {
        let allowed = excluded_parent.is_none_or(|excluded| {
            parent.is_none_or(|parent_node| parent_node.kind() != excluded)
        });
        return allowed.then_some(Kind::FlatStructural(label));
    }
    if let Some((_, label)) = def.cognitive_flat.iter().find(|(k, _)| *k == kind) {
        return Some(Kind::Flat(label));
    }
    if let Some((_, jump_label)) = def.cognitive_labeled_jumps.iter().find(|(k, _)| *k == kind) {
        return match jump_label {
            JumpLabel::Field(field) => labeled_jump(node, node.child_by_field_name(field).is_some()),
            JumpLabel::NamedChild(child_kind) => {
                labeled_jump(node, has_named_child(node, child_kind))
            }
            JumpLabel::BreakContinueTokens => anonymous_child(node, &["break@", "continue@"])
                .map(|tok| {
                    let construct = if tok.kind() == "break@" {
                        "labeled break"
                    } else {
                        "labeled continue"
                    };
                    Kind::Flat(construct)
                }),
            JumpLabel::ResultBreakContinue => node.child_by_field_name("result").and_then(|_| {
                anonymous_child(node, &["break", "continue"]).map(|tok| {
                    let construct = if tok.kind() == "break" {
                        "labeled break"
                    } else {
                        "labeled continue"
                    };
                    Kind::Flat(construct)
                })
            }),
        };
    }
    classify_sequence_kind(def, node, source)
}

fn classify_sequence_kind(def: &LanguageDef, node: Node<'_>, source: &str) -> Option<Kind> {
    let kind = node.kind();
    if let Some((_, operator)) = def
        .cognitive_sequence_kinds
        .iter()
        .find(|(k, _)| *k == kind)
    {
        return Some(Kind::Sequence(operator));
    }
    if let Some((_, operators)) = def
        .cognitive_sequence_operators
        .iter()
        .find(|(k, _)| *k == kind)
    {
        return sequence_operator(node, source, operators);
    }
    def.cognitive_assignment_operators
        .iter()
        .find(|(k, _)| *k == kind)
        .and_then(|(_, operators)| assignment_sequence(node, source, operators))
}

/// The operator of a sequence or logical assignment: its `operator` field,
/// or else its first anonymous operator token (Dart, the Rust `let_chain`).
fn operator_token(node: Node<'_>) -> Node<'_> {
    node.child_by_field_name("operator")
        .or_else(|| anonymous_child(node, &["&&", "||", "??", "?:", "&&=", "||=", "??="]))
        .unwrap_or(node)
}

fn anonymous_child<'tree>(node: Node<'tree>, kinds: &[&str]) -> Option<Node<'tree>> {
    let mut cursor = node.walk();
    node.children(&mut cursor)
        .find(|child| !child.is_named() && kinds.contains(&child.kind()))
}

fn first_code_child(node: Node<'_>) -> Option<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .find(|child| !child.kind().contains("comment"))
}

fn sequence_operator(node: Node<'_>, source: &str, wanted: &[&'static str]) -> Option<Kind> {
    let operator = node
        .child_by_field_name("operator")
        .or_else(|| anonymous_child(node, wanted))?;
    let text = node_text(operator, source);
    wanted
        .iter()
        .find(|item| **item == text)
        .map(|item| Kind::Sequence(item))
}

/// A logical assignment (`&&=`, `||=`, `??=`): a sequence increment that
/// never continues a run. The operator is the `operator` field, or else an
/// anonymous token child.
fn assignment_sequence(node: Node<'_>, source: &str, wanted: &[&'static str]) -> Option<Kind> {
    let matches = |child: Node<'_>| {
        wanted
            .iter()
            .find(|item| **item == node_text(child, source))
            .map(|item| Kind::Assignment(sequence_label(item)))
    };
    if let Some(operator) = node.child_by_field_name("operator") {
        return matches(operator);
    }
    let mut cursor = node.walk();
    node.children(&mut cursor)
        .filter(|child| !child.is_named())
        .find_map(matches)
}

fn sequence_label(operator: &str) -> &'static str {
    match operator {
        "&&" => "sequence &&",
        "||" => "sequence ||",
        "??" => "sequence ??",
        "?:" => "sequence ?:",
        "and" => "sequence and",
        "or" => "sequence or",
        "-a" => "sequence -a",
        "-o" => "sequence -o",
        "&&=" => "sequence &&=",
        "||=" => "sequence ||=",
        "??=" => "sequence ??=",
        _ => "sequence",
    }
}

/// A labeled `break` or `continue`, by node kind.
fn labeled_jump(node: Node<'_>, labeled: bool) -> Option<Kind> {
    let construct = match node.kind() {
        "break_statement" | "break_expression" => "labeled break",
        _ => "labeled continue",
    };
    labeled.then_some(Kind::Flat(construct))
}

fn has_named_child(node: Node<'_>, kind: &str) -> bool {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .any(|child| child.kind() == kind)
}

/// Scores one Svelte template unit (see `docs/spec.md`, Svelte). `unit` is a
/// top-level block, a snippet, or, with `root`, the document, whose score
/// leaves out every block and snippet that forms its own unit. `script` is the
/// grammar the component's `<script>` uses, which also parses template
/// expressions. With `trace`, every increment is also pushed there, with its
/// file position.
pub(crate) fn measure_template_unit(
    unit: Node<'_>,
    source: &str,
    script: Language,
    root: bool,
    expressions: &HashMap<usize, ParsedExpression>,
    trace: Option<&mut Vec<Increment>>,
) -> usize {
    let mut template = Template {
        source,
        script,
        unit_id: unit.id(),
        root,
        expressions,
        score: 0,
        trace,
    };
    template.visit(unit, None, 0);
    template.score
}

struct Template<'s, 'e, 't> {
    source: &'s str,
    script: Language,
    unit_id: usize,
    root: bool,
    expressions: &'e HashMap<usize, ParsedExpression>,
    score: usize,
    trace: Option<&'t mut Vec<Increment>>,
}

impl Template<'_, '_, '_> {
    /// The only place the score grows outside template expressions, which
    /// record through their own walk.
    fn add(&mut self, node: Node<'_>, add: usize, construct: &'static str, nesting: Option<usize>) {
        self.score += add;
        if let Some(trace) = self.trace.as_deref_mut() {
            trace.push(Origin::default().increment(node, add, construct, nesting));
        }
    }

    fn visit(&mut self, node: Node<'_>, parent: Option<Node<'_>>, level: usize) {
        match node.kind() {
            "script_element" | "style_element" => {}
            "snippet_statement" if node.id() != self.unit_id => {}
            "if_statement" | "each_statement" | "await_statement" if self.root => {}
            "if_statement" | "each_statement" | "await_statement" => {
                self.add(node, 1 + level, block_label(node.kind()), Some(level));
                let mut cursor = node.walk();
                for child in node.named_children(&mut cursor) {
                    self.visit_block_part(child, node, level);
                }
            }
            "svelte_raw_text" if scored_raw_text(node, parent) => {
                self.score += self.expression(node, level);
            }
            _ => self.visit_children(node, level),
        }
    }

    fn visit_block_part(&mut self, part: Node<'_>, parent: Node<'_>, level: usize) {
        match part.kind() {
            "if_start" | "each_start" | "await_start" => self.visit(part, Some(parent), level),
            "else_if_block" | "else_block" => {
                let construct = if part.kind() == "else_if_block" {
                    "{:else if}"
                } else {
                    "{:else}"
                };
                self.add(part, 1, construct, None);
                let mut cursor = part.walk();
                for child in part.named_children(&mut cursor) {
                    let tag = matches!(child.kind(), "else_if_start" | "else_start");
                    self.visit(child, Some(part), level + usize::from(!tag));
                }
            }
            _ => self.visit(part, Some(parent), level + 1),
        }
    }

    fn visit_children(&mut self, node: Node<'_>, level: usize) {
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            self.visit(child, Some(node), level);
        }
    }

    /// Scores the text of one `svelte_raw_text` node, parsed behind the
    /// expression wrapper. Reuses the tree parsed by `language::score_expression`
    /// whenever it already used `Wrapper::Expression`.
    fn expression(&mut self, node: Node<'_>, level: usize) -> usize {
        if let Some(parsed) = self.expressions.get(&node.id()) {
            return self.score_parsed_expression(node, parsed, level);
        }
        let (wrapped, range) = Wrapper::Expression.wrap(node_text(node, self.source));
        let Ok(tree) = parse_tree(self.script, &wrapped) else {
            return 0;
        };
        if exceeds_depth_limit(&tree, range.clone()) {
            return 0;
        }
        let parsed = ParsedExpression {
            tree,
            wrapped,
            range,
        };
        self.score_parsed_expression(node, &parsed, level)
    }

    fn score_parsed_expression(
        &mut self,
        node: Node<'_>,
        parsed: &ParsedExpression,
        level: usize,
    ) -> usize {
        let start = node.start_position();
        let origin = Origin {
            row: start.row,
            column: start.column,
            skip: parsed.range.start,
        };
        let Some(function) = first_function(parsed.tree.root_node(), self.script) else {
            return 0;
        };
        let mut walk = Walk {
            language: self.script,
            source: &parsed.wrapped,
            root_id: function.id(),
            template: true,
            score: 0,
            trace: self.trace.as_deref_mut(),
            origin,
        };
        walk.visit(
            function.child_by_field_name("body").unwrap_or(function),
            None,
            level,
            None,
        );
        walk.score
    }
}

fn block_label(kind: &str) -> &'static str {
    match kind {
        "if_statement" => "{#if}",
        "each_statement" => "{#each}",
        _ => "{#await}",
    }
}

/// Bindings (`each` parameters, `then` / `catch` values, snippet parameters)
/// are declarations, not expressions, and are not scored.
fn scored_raw_text(node: Node<'_>, parent: Option<Node<'_>>) -> bool {
    let Some(parent) = parent else {
        return false;
    };
    match parent.kind() {
        "if_start" | "else_if_start" => field_of(parent, node) == Some("condition"),
        "each_start" => field_of(parent, node) == Some("identifier"),
        "await_start" | "key_start" | "expression" | "const_tag" | "html_tag" | "render_tag" => {
            true
        }
        _ => false,
    }
}

fn field_of(parent: Node<'_>, child: Node<'_>) -> Option<&'static str> {
    let mut cursor = parent.walk();
    parent
        .children(&mut cursor)
        .position(|item| item.id() == child.id())
        .and_then(|index| parent.field_name_for_child(index as u32))
}

pub(crate) fn first_function(node: Node<'_>, language: Language) -> Option<Node<'_>> {
    if is_function(language, node.kind()) {
        return Some(node);
    }
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .find_map(|child| first_function(child, language))
}
