#!/usr/bin/env bash
# Hand-derived golden fixture for Shell (Bash / POSIX sh).

# complexity: 1 (base 1); cognitive: 0
trivial() {
  echo "ok"
}

# complexity: 15 (base 1 + 14 ifs); cognitive: 14
at_limit() {
  if [ "$1" = "1" ]; then echo 1; fi
  if [ "$1" = "2" ]; then echo 2; fi
  if [ "$1" = "3" ]; then echo 3; fi
  if [ "$1" = "4" ]; then echo 4; fi
  if [ "$1" = "5" ]; then echo 5; fi
  if [ "$1" = "6" ]; then echo 6; fi
  if [ "$1" = "7" ]; then echo 7; fi
  if [ "$1" = "8" ]; then echo 8; fi
  if [ "$1" = "9" ]; then echo 9; fi
  if [ "$1" = "10" ]; then echo 10; fi
  if [ "$1" = "11" ]; then echo 11; fi
  if [ "$1" = "12" ]; then echo 12; fi
  if [ "$1" = "13" ]; then echo 13; fi
  if [ "$1" = "14" ]; then echo 14; fi
}

# complexity: 16 (base 1 + 15 ifs); cognitive: 15
over_complexity() {
  if [ "$1" = "1" ]; then echo 1; fi
  if [ "$1" = "2" ]; then echo 2; fi
  if [ "$1" = "3" ]; then echo 3; fi
  if [ "$1" = "4" ]; then echo 4; fi
  if [ "$1" = "5" ]; then echo 5; fi
  if [ "$1" = "6" ]; then echo 6; fi
  if [ "$1" = "7" ]; then echo 7; fi
  if [ "$1" = "8" ]; then echo 8; fi
  if [ "$1" = "9" ]; then echo 9; fi
  if [ "$1" = "10" ]; then echo 10; fi
  if [ "$1" = "11" ]; then echo 11; fi
  if [ "$1" = "12" ]; then echo 12; fi
  if [ "$1" = "13" ]; then echo 13; fi
  if [ "$1" = "14" ]; then echo 14; fi
  if [ "$1" = "15" ]; then echo 15; fi
}

# complexity: 6 (base 1 + if + for + while + 1 non-default case_item + if); cognitive: 15 (1+2+3+4+5); depth: 5
over_depth() {
  if [ -n "$1" ]; then
    for item in a b; do
      while [ "$item" != "z" ]; do
        case "$item" in
          a)
            if [ -n "$2" ]; then
              echo "$item"
            fi
            ;;
          *)
            break
            ;;
        esac
      done
    done
  fi
}

# complexity: 1; cognitive: 0; lines: 102
over_lines() {
  local n=0
  n=$((n + 1)); n=$((n + 1))
  echo 001
  echo 002
  echo 003
  echo 004
  echo 005
  echo 006
  echo 007
  echo 008
  echo 009
  echo 010
  echo 011
  echo 012
  echo 013
  echo 014
  echo 015
  echo 016
  echo 017
  echo 018
  echo 019
  echo 020
  echo 021
  echo 022
  echo 023
  echo 024
  echo 025
  echo 026
  echo 027
  echo 028
  echo 029
  echo 030
  echo 031
  echo 032
  echo 033
  echo 034
  echo 035
  echo 036
  echo 037
  echo 038
  echo 039
  echo 040
  echo 041
  echo 042
  echo 043
  echo 044
  echo 045
  echo 046
  echo 047
  echo 048
  echo 049
  echo 050
  echo 051
  echo 052
  echo 053
  echo 054
  echo 055
  echo 056
  echo 057
  echo 058
  echo 059
  echo 060
  echo 061
  echo 062
  echo 063
  echo 064
  echo 065
  echo 066
  echo 067
  echo 068
  echo 069
  echo 070
  echo 071
  echo 072
  echo 073
  echo 074
  echo 075
  echo 076
  echo 077
  echo 078
  echo 079
  echo 080
  echo 081
  echo 082
  echo 083
  echo 084
  echo 085
  echo 086
  echo 087
  echo 088
  echo 089
  echo 090
  echo 091
  echo 092
  echo 093
  echo 094
  echo 095
  echo 096
  echo 097
  echo 098
}

# nested function is measured separately; outer complexity: 1, cognitive: 0
function nested {
  inner() {
    if [ -n "$1" ]; then
      echo "$1"
    fi
  }
  inner "$1"
}

# Every Shell decision construct:
# base 1 + if + elif + for + c-style for + while + until + 2 non-default case_items (not *)
# + list && + binary_expression && + ternary = 12
decisions() {
  if [[ "$1" = "a" && "$2" = "b" ]]; then
    echo "ab"
  elif [ "$1" = "c" ]; then
    echo "c"
  fi
  for x in 1 2; do
    echo "$x"
  done
  for ((i = 0; i < 3; i++)); do
    echo "$i"
  done
  while false; do
    break
  done
  until true; do
    break
  done
  case "$1" in
    x) echo "x" ;;
    y|z) echo "yz" ;;
    *) echo "default" ;;
  esac
  true && echo "ok"
  (( v = 1 ? 2 : 3 ))
}

# Multi-branch if / elif / elif / else: complexity 4 (base 1 + if + 2 elif); cognitive 4 (if +1, 2 elif +1 each, else +1); depth 1
else_if_chain() {
  if [ "$1" = "a" ]; then
    echo "a"
  elif [ "$1" = "b" ]; then
    echo "b"
  elif [ "$1" = "c" ]; then
    echo "c"
  else
    echo "other"
  fi
}

# Flat dispatch with 5 arms + wildcard default: complexity 6 (base 1 + 5 arms); cognitive 1 (switch at nesting 0)
flat_dispatch() {
  case "$1" in
    one) echo 1 ;;
    two) echo 2 ;;
    three) echo 3 ;;
    four) echo 4 ;;
    five) echo 5 ;;
    *) echo 0 ;;
  esac
}

# Mixed boolean sequence: complexity 4 (base 1 + 3 operators); cognitive 3 (&& +1, || +1, && +1); bool_ops 3
mixed_sequence() {
  test -n "$1" && test -n "$2" || test -n "$3" && echo "done"
}

# Nested three deep: if +1, for +2, while +3, if +4 -> cognitive 10; depth 4; complexity 5
nested_three_deep() {
  if [ -n "$1" ]; then
    for x in a b; do
      while false; do
        if [ "$x" = "a" ]; then
          echo "$x"
        fi
      done
    done
  fi
}

# Negative case: operators and keywords inside strings and comments add nothing.
# complexity 1; cognitive 0; lines 5
negative_string_and_comments() {
  # if a && b || c; then for x in 1; do echo "$x"; done; fi

  local msg="if a && b || c"
  local raw='while true; do case x in y) ;; esac; done'
  echo "$msg $raw"
}

# Negative case: else containing a loop scores as else (+1) + nested for (+2), not else if.
# complexity 3 (base 1 + if + for); cognitive 4 (if +1, else +1, for +2 at nesting 1); depth 2
else_with_loop() {
  if [ -n "$1" ]; then
    echo "yes"
  else
    for x in 1 2; do
      echo "$x"
    done
  fi
}

# Negative case: else containing a nested if in Shell is NOT an elif; depth 2, cognitive 4.
else_with_nested_if() {
  if [ -n "$1" ]; then
    echo "a"
  else
    if [ -n "$2" ]; then
      echo "b"
    fi
  fi
}

# Parenthesised boolean chain inside [[ ... ]]: complexity 4 (base 1 + && + || + &&);
# cognitive 2 (outer && run +1, inner || +1); bool_ops 3
bool_chain() {
  [[ "$1" && ( "$2" || "$3" ) && "$4" ]]
}

# Arithmetic ternary breaks boolean chains: complexity 4 (base 1 + ?: + && + ||);
# cognitive 3 (ternary +1, && +1, || +1); bool_ops 1
ternary_break() {
  (( (a && b) ? (c || d) : e ))
}

# POSIX test -a and -o operators: complexity 3 (base 1 + -a + -o);
# cognitive 2 (-o +1, -a +1); bool_ops 2
posix_test_operators() {
  [ -n "$1" -a -n "$2" -o -n "$3" ]
}

# Case wildcard edge cases: *|foo and quoted "*" are non-default arms; only bare * is default.
# complexity 3 (base 1 + 2 non-default arms); cognitive 1 (switch at nesting 0)
case_wildcard_edge_cases() {
  case "$1" in
    *|foo) echo "multi" ;;
    "*") echo "literal" ;;
    *) echo "default" ;;
  esac
}

# cognitive at default limit (15):
# for +1, for +2, for +3, if +4, elif +1, else +1, list && +1, list || +1, case +1 -> 15
cognitive_at_limit() {
  for a in 1 2; do
    for b in 1 2; do
      for c in 1 2; do
        if [ "$c" -gt 0 ]; then
          echo "$c"
        elif [ "$c" -lt 0 ]; then
          echo "neg"
        else
          test -n "$a" && test -n "$b" || echo "zero"
        fi
      done
    done
  done
  case "$1" in
    1) echo "one" ;;
    *) echo "other" ;;
  esac
}

# over cognitive default limit (16): same as cognitive_at_limit + 1 top-level while
over_cognitive() {
  while false; do
    break
  done
  for a in 1 2; do
    for b in 1 2; do
      for c in 1 2; do
        if [ "$c" -gt 0 ]; then
          echo "$c"
        elif [ "$c" -lt 0 ]; then
          echo "neg"
        else
          test -n "$a" && test -n "$b" || echo "zero"
        fi
      done
    done
  done
  case "$1" in
    1) echo "one" ;;
    *) echo "other" ;;
  esac
}

# Attached file redirect executes on each call: complexity 2 (base 1 + if); cognitive 1; depth 1
redirected_body() {
  :
} > "$(if [ -n "$1" ]; then echo out; fi)"

# Attached unquoted heredoc executes on each call and sits inside the unit span:
# complexity 2 (base 1 + if); cognitive 1; depth 1; lines 5
heredoc_body() {
  cat
} <<EOF
$(if [ -n "$1" ]; then echo out; fi)
EOF
