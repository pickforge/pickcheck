//! Registry of supported languages. Each language lives in its own module as a
//! `LanguageDef` data table read by the metric walkers in `language.rs` and
//! `cognitive.rs`.

mod c;
mod cpp;
mod csharp;
mod dart;
mod go;
mod java;
mod javascript;
mod kotlin;
mod php;
mod python;
mod ruby;
mod rust;
mod shell;
mod svelte;
mod swift;
mod tsx;
mod typescript;

use tree_sitter::Language as TsLanguage;

use crate::language::{GrammarInfo, Language};

/// How a labeled `break` or `continue` carries its label in a grammar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JumpLabel {
    Field(&'static str),
    NamedChild(&'static str),
    /// Kotlin `jump_expression` uses anonymous `"break@"` / `"continue@"` tokens.
    BreakContinueTokens,
    /// Swift `control_transfer_statement` uses `"break"` / `"continue"` with a
    /// `result` field for the target label.
    ResultBreakContinue,
}

/// How an unfielded child of a cognitive structural construct is classified as
/// part of the header (same nesting level) vs the body (one level deeper).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UnfieldedHeader {
    /// Only the named child at this 0-based index belongs to the header.
    Index(usize),
    /// Every named child whose kind differs from this body kind belongs to the
    /// header.
    NotKind(&'static str),
    /// No unfielded child belongs to the header.
    Never,
}

/// Declarative specification of one language: grammar, file extensions,
/// cyclomatic/depth/bool_ops/cognitive node tables, naming, and coverage lists.
#[derive(Clone, Copy)]
pub(crate) struct LanguageDef {
    pub(crate) language: Language,
    /// Config key under `languages.<name>` and public `Language::name()`.
    pub(crate) config_name: &'static str,
    /// Label printed by `doctor --coverage`.
    pub(crate) coverage_name: &'static str,
    /// Lowercase file extensions (without leading dot).
    pub(crate) extensions: &'static [&'static str],
    pub(crate) grammar: fn() -> TsLanguage,
    /// Entry in `doctor` grammar inventory (`None` when sharing a crate with
    /// another definition, as TSX shares `tree-sitter-typescript`).
    pub(crate) grammar_info: Option<GrammarInfo>,
    /// True only for Svelte components, whose `<script>` blocks and template
    /// expressions are parsed with embedded JS/TS grammars.
    pub(crate) svelte_component: bool,
    pub(crate) widget_depth: bool,
    pub(crate) function_kinds: &'static [&'static str],
    /// `(function_kind, body_child_kind)` pairs for grammars whose function
    /// bodies are unfielded named children (Kotlin `function_body`/`block`).
    /// Declarations matching a pair without that child (abstract/interface
    /// signatures, modifier-only accessors) are skipped as bodyless.
    pub(crate) body_child_kinds: &'static [(&'static str, &'static str)],
    /// Function kinds that require a `body` field to be measured (abstract,
    /// interface, extern, partial, or bodyless accessor declarations omit it).
    pub(crate) body_field_required_kinds: &'static [&'static str],
    pub(crate) method_kinds: &'static [&'static str],
    /// Function kinds that count as methods when enclosed by `type_owner_kinds`.
    pub(crate) method_in_type_kinds: &'static [&'static str],
    pub(crate) type_owner_kinds: &'static [&'static str],
    /// Field on a `type_owner_kinds` node that holds the owner name (`None`
    /// uses `direct_name`).
    pub(crate) type_owner_field: Option<&'static str>,
    /// Field on a method node that holds its receiver type (Go).
    pub(crate) receiver_method_field: Option<&'static str>,
    /// Parameter declaration kinds where one node can name multiple parameters
    /// sharing a type (Go `a, b int`).
    pub(crate) multi_name_param_kinds: &'static [&'static str],
    /// Unfielded parameter-list child kinds for grammars without a `parameters`
    /// field (Kotlin `function_value_parameters`, `lambda_parameters`).
    pub(crate) param_list_kinds: &'static [&'static str],
    /// When non-empty, only named children of a parameter list with these kinds
    /// count as parameters (skipping modifiers and default value expressions).
    pub(crate) param_item_kinds: &'static [&'static str],
    /// Direct child kind for grammars whose parameters sit directly on the
    /// function node with no list wrapper (Swift `parameter`).
    pub(crate) direct_param_kind: Option<&'static str>,
    pub(crate) decision_kinds: &'static [&'static str],
    /// Match/switch arm kinds that count as decisions unless they are a bare
    /// wildcard default arm.
    pub(crate) non_default_arm_kinds: &'static [&'static str],
    /// Wildcard pattern text that marks a default arm in `non_default_arm_kinds`
    /// (`"_"` for Rust/Dart/Python, `"*"` for Shell).
    pub(crate) default_arm_wildcard: Option<&'static str>,
    /// `(node_kind, field)` pairs that count as a cyclomatic decision when
    /// `field` is present (Rust `let_declaration`/`alternative`).
    pub(crate) field_decisions: &'static [(&'static str, &'static str)],
    /// `(node_kind, child_kind)` pairs that count as a cyclomatic decision when
    /// a named child of `child_kind` is present (Kotlin `when_entry`/`when_condition`).
    pub(crate) child_kind_decisions: &'static [(&'static str, &'static str)],
    /// Wrapper node kind whose `body` field holds a function with attached
    /// redirects (Shell `redirected_statement` around `function_definition`).
    pub(crate) redirected_function_wrapper: Option<&'static str>,
    /// Whether non-`body` `block` children of `try_statement` are catch
    /// handlers (Dart `on T {}`).
    pub(crate) try_handler_block: bool,
    /// `(node_kind, operators)` pairs that count as cyclomatic decisions when
    /// their operator matches.
    pub(crate) decision_operator_nodes: &'static [(&'static str, &'static [&'static str])],
    /// Node kinds that unconditionally count as a boolean operator.
    pub(crate) bool_op_kinds: &'static [&'static str],
    /// `(node_kind, operators)` pairs that count as boolean operators when
    /// their operator matches.
    pub(crate) bool_op_operator_nodes: &'static [(&'static str, &'static [&'static str])],
    /// Expression kinds that break a `bool_ops` chain in addition to
    /// `conditional_expression` / `ternary_expression` (Kotlin `if_expression`,
    /// `when_expression`, `try_expression`).
    pub(crate) bool_chain_boundary_kinds: &'static [&'static str],
    /// `(node_kind, token)` pairs whose anonymous `token` children each count
    /// for cyclomatic complexity and `bool_ops` (Rust `let_chain`).
    pub(crate) token_chain_kinds: &'static [(&'static str, &'static str)],
    pub(crate) depth_kinds: &'static [&'static str],
    /// `(node_kind, child_kind)` pairs that open depth only when a named child
    /// of `child_kind` is present (Swift `do_statement` with `catch_block`).
    pub(crate) child_kind_depth: &'static [(&'static str, &'static str)],
    pub(crate) cognitive_if_kinds: &'static [&'static str],
    pub(crate) cognitive_structural: &'static [(&'static str, &'static str)],
    pub(crate) cognitive_alternative_field: &'static [(&'static str, &'static str)],
    /// `(kind, label, excluded_parent_kind)` for flat structural constructs
    /// (`1 + nesting`, does not increase nesting for children).
    pub(crate) cognitive_flat_structural: &'static [(&'static str, &'static str, Option<&'static str>)],
    pub(crate) cognitive_flat: &'static [(&'static str, &'static str)],
    pub(crate) cognitive_labeled_jumps: &'static [(&'static str, JumpLabel)],
    pub(crate) cognitive_sequence_kinds: &'static [(&'static str, &'static str)],
    pub(crate) cognitive_sequence_operators: &'static [(&'static str, &'static [&'static str])],
    pub(crate) cognitive_assignment_operators: &'static [(&'static str, &'static [&'static str])],
    pub(crate) cognitive_unfielded_headers: &'static [(&'static str, UnfieldedHeader)],
    /// Python lists each `elif`/`else` as its own `alternative` field on `if`.
    pub(crate) cognitive_multi_alternative_if: bool,
    /// Shell `if_statement` and `elif_clause` separate condition and body with
    /// an anonymous `"then"` token and hold unfielded `elif_clause`/`else_clause`
    /// children.
    pub(crate) cognitive_then_if: bool,
    /// Swift `if_statement` holds a named `"else"` child followed by either an
    /// `if_statement` or `statements` (or nothing for an empty `else {}`).
    pub(crate) cognitive_else_node_if: bool,
    /// Grammar node kinds classified by this language for `doctor --coverage`.
    pub(crate) coverage_classified: &'static [&'static str],
    /// Grammar node kinds explicitly ignored by `doctor --coverage`.
    pub(crate) coverage_ignored: &'static [&'static str],
}

impl LanguageDef {
    pub(crate) const EMPTY: Self = Self {
        language: Language::Svelte,
        config_name: "",
        coverage_name: "",
        extensions: &[],
        grammar: svelte::grammar,
        grammar_info: None,
        svelte_component: false,
        widget_depth: false,
        function_kinds: &[],
        body_child_kinds: &[],
        body_field_required_kinds: &[],
        method_kinds: &[],
        method_in_type_kinds: &[],
        type_owner_kinds: &[],
        type_owner_field: None,
        receiver_method_field: None,
        multi_name_param_kinds: &[],
        param_list_kinds: &[],
        param_item_kinds: &[],
        direct_param_kind: None,
        decision_kinds: &[],
        non_default_arm_kinds: &[],
        default_arm_wildcard: None,
        field_decisions: &[],
        child_kind_decisions: &[],
        redirected_function_wrapper: None,
        try_handler_block: false,
        decision_operator_nodes: &[],
        bool_op_kinds: &[],
        bool_op_operator_nodes: &[],
        bool_chain_boundary_kinds: &[],
        token_chain_kinds: &[],
        depth_kinds: &[],
        child_kind_depth: &[],
        cognitive_if_kinds: &[],
        cognitive_structural: &[],
        cognitive_alternative_field: &[],
        cognitive_flat_structural: &[],
        cognitive_flat: &[],
        cognitive_labeled_jumps: &[],
        cognitive_sequence_kinds: &[],
        cognitive_sequence_operators: &[],
        cognitive_assignment_operators: &[],
        cognitive_unfielded_headers: &[],
        cognitive_multi_alternative_if: false,
        cognitive_then_if: false,
        cognitive_else_node_if: false,
        coverage_classified: &[],
        coverage_ignored: &[],
    };
}

/// Every supported language, indexed by `Language as usize`.
pub(crate) const COUNT: usize = 17;

pub(crate) static ALL: [&LanguageDef; COUNT] = [
    &javascript::DEF,
    &typescript::DEF,
    &tsx::DEF,
    &svelte::DEF,
    &dart::DEF,
    &rust::DEF,
    &python::DEF,
    &go::DEF,
    &shell::DEF,
    &kotlin::DEF,
    &swift::DEF,
    &java::DEF,
    &csharp::DEF,
    &c::DEF,
    &cpp::DEF,
    &ruby::DEF,
    &php::DEF,
];

pub(crate) fn by_language(language: Language) -> &'static LanguageDef {
    ALL[language as usize]
}

pub(crate) fn by_extension(ext: &str) -> Option<Language> {
    ALL.iter()
        .find(|def| def.extensions.contains(&ext))
        .map(|def| def.language)
}

pub(crate) fn is_known_config_name(name: &str) -> bool {
    ALL.iter().any(|def| def.config_name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_indices_match_language_discriminants_and_unique_extensions() {
        let mut extensions = std::collections::BTreeSet::new();
        for (index, def) in ALL.iter().enumerate() {
            assert_eq!(def.language as usize, index);
            assert!(!def.config_name.is_empty());
            assert!(!def.coverage_name.is_empty());
            assert!(!def.extensions.is_empty());
            assert!(is_known_config_name(def.config_name));
            // Exhaustive match so adding a `Language` variant requires updating `ALL`.
            let matched = match def.language {
                Language::JavaScript
                | Language::TypeScript
                | Language::Tsx
                | Language::Svelte
                | Language::Dart
                | Language::Rust
                | Language::Python
                | Language::Go
                | Language::Shell
                | Language::Kotlin
                | Language::Swift
                | Language::Java
                | Language::CSharp
                | Language::C
                | Language::Cpp
                | Language::Ruby
                | Language::Php => true,
            };
            assert!(matched);
            for ext in def.extensions {
                assert!(extensions.insert(*ext), "duplicate extension {ext}");
            }
        }
        assert!(!is_known_config_name("unknown"));
    }
}
