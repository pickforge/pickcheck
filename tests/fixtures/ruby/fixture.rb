# Hand-derived golden fixture for Ruby.

class RubyFixture
  # complexity: 1 (base 1); cognitive: 0
  def trivial(x)
    x + 1
  end

  # complexity: 15 (base 1 + 14 ifs); cognitive: 14
  def at_limit(x)
    n = 0
    n += 1 if x == 1
    n += 1 if x == 2
    n += 1 if x == 3
    n += 1 if x == 4
    n += 1 if x == 5
    n += 1 if x == 6
    n += 1 if x == 7
    n += 1 if x == 8
    n += 1 if x == 9
    n += 1 if x == 10
    n += 1 if x == 11
    n += 1 if x == 12
    n += 1 if x == 13
    n += 1 if x == 14
    n
  end

  # complexity: 16 (base 1 + 15 ifs); cognitive: 15
  def over_complexity(x)
    n = 0
    n += 1 if x == 1
    n += 1 if x == 2
    n += 1 if x == 3
    n += 1 if x == 4
    n += 1 if x == 5
    n += 1 if x == 6
    n += 1 if x == 7
    n += 1 if x == 8
    n += 1 if x == 9
    n += 1 if x == 10
    n += 1 if x == 11
    n += 1 if x == 12
    n += 1 if x == 13
    n += 1 if x == 14
    n += 1 if x == 15
    n
  end

  # complexity: 6 (base 1 + if + for + while + inner if + rescue);
  # cognitive: 14 (if +1, for +2, while +3, inner if +4, rescue +4); depth: 5
  def over_depth(xs, flag)
    n = 0
    if flag
      for x in xs
        while n < x
          begin
            if x > 0
              n += 1
            end
          rescue StandardError
            break
          end
        end
      end
    end
    n
  end

  # complexity: 1; cognitive: 0; lines: 102
  def over_lines
    n = 0
    n += 1
    n += 2
    n += 3
    n += 4
    n += 5
    n += 6
    n += 7
    n += 8
    n += 9
    n += 10
    n += 11
    n += 12
    n += 13
    n += 14
    n += 15
    n += 16
    n += 17
    n += 18
    n += 19
    n += 20
    n += 21
    n += 22
    n += 23
    n += 24
    n += 25
    n += 26
    n += 27
    n += 28
    n += 29
    n += 30
    n += 31
    n += 32
    n += 33
    n += 34
    n += 35
    n += 36
    n += 37
    n += 38
    n += 39
    n += 40
    n += 41
    n += 42
    n += 43
    n += 44
    n += 45
    n += 46
    n += 47
    n += 48
    n += 49
    n += 50
    n += 51
    n += 52
    n += 53
    n += 54
    n += 55
    n += 56
    n += 57
    n += 58
    n += 59
    n += 60
    n += 61
    n += 62
    n += 63
    n += 64
    n += 65
    n += 66
    n += 67
    n += 68
    n += 69
    n += 70
    n += 71
    n += 72
    n += 73
    n += 74
    n += 75
    n += 76
    n += 77
    n += 78
    n += 79
    n += 80
    n += 81
    n += 82
    n += 83
    n += 84
    n += 85
    n += 86
    n += 87
    n += 88
    n += 89
    n += 90
    n += 91
    n += 92
    n += 93
    n += 94
    n += 95
    n += 96
    n += 97
    n += 98
    n
  end

  # params: 7 (optional, splat, keyword, hash splat, block param each count as 1)
  def over_params(a, b = (true ? 1 : 0), c = 2, *args, key: 3, **kwargs, &blk)
    a + b + c + args.length + key + kwargs.length + (blk ? 1 : 0)
  end

  # Bound and anonymous stabby lambdas measured separately; do/end blocks stay inside method.
  def nested(xs, x)
    handler = ->(y) { y > 0 ? y : -y }
    invoke = ->(fn, v) { fn.call(v) }
    total = handler.call(x) + invoke.call(->(z) { z * 2 }, x)
    xs.each do |item|
      total += item if item > 0
    end
    total
  end

  # Every Ruby decision construct:
  # base 1 + if + && + elsif + unless + for + while + until + 2 whens + 1 in_clause
  # + ||= + rescue + ternary + || + rescue_modifier = 16
  def decisions(a, b, n, xs, fallback)
    total = 0
    if a && b
      total += 1
    elsif a
      total += 2
    end
    unless b
      total += 3
    end
    for item in xs
      total += item
    end
    while total < 10
      total += 1
    end
    until total >= 12
      total += 1
    end
    case n
    when 1
      total += 10
    when 2, 3
      total += 20
    else
      total += 0
    end
    case [n]
    in [1]
      total += 1
    else
      total += 0
    end
    fallback ||= 1
    begin
      total += fallback
    rescue StandardError
      total = (a || b) ? 1 : 0
    ensure
      total += 0
    end
    total += (1 / n) rescue 0
    total
  end

  # Multi-branch elsif chain: complexity 5; cognitive 5; depth 1
  def else_if_chain(x)
    if x == 1
      1
    elsif x == 2
      2
    elsif x == 3
      3
    elsif x == 4
      4
    else
      0
    end
  end

  # Flat dispatch: complexity 7 (base 1 + 6 when arms, else adds 0); cognitive 1; depth 1
  def flat_dispatch(code)
    case code
    when 1 then 10
    when 2 then 20
    when 3 then 30
    when 4 then 40
    when 5 then 50
    when 6 then 60
    else 0
    end
  end

  # Mixed boolean sequence: complexity 4; cognitive 3; bool_ops 3
  def mixed_boolean_sequence(a, b, c, d)
    a && b || c and d
  end

  # Over bool_ops limit: complexity 5; cognitive 1; bool_ops 4
  def over_bool_ops(a, b, c, d, e)
    a && b && c && d && e
  end

  # Construct nested three deep: complexity 4; cognitive 6; depth 3
  def nested_three_deep(a, b, c)
    if a
      if b
        if c
          return 1
        end
      end
    end
    0
  end

  # Negative case: operators and keywords inside strings and comments add 0.
  def string_operators
    # if a && b || c ? d : e
    "if a && b or case x when 1 then 2 rescue 0 end"
  end

  # Negative case: bare begin...end without rescue adds 0 depth/complexity/cognitive; ensure adds 0.
  def bare_begin_and_ensure(x)
    val = begin
      x + 1
    end
    val
  ensure
    val
  end

  # Negative case: if expression breaks outer bool_ops chain.
  def if_breaks_bool_chain(a, b, flag, c, d, e)
    (a && b) && (if flag then c && d else d && e end)
  end

  # Negative case: postfix if/unless modifiers break outer bool_ops chain.
  def modifier_breaks_bool_chain(a, b, c, d, e, f)
    x = (a && b) && (c if d && e && f)
    y = (a && b) && (c unless d && e && f)
    x || y
  end

  # Case with nested if inside when arm: complexity 3; cognitive 3 (case +1, if +2); depth 2
  def case_nested_if(x, flag)
    case x
    when 1
      if flag
        1
      end
    else
      0
    end
  end

  # Rescue modifier: protected body stays at outer level (cognitive 2), handler nests +1 (cognitive 3).
  def rescue_modifier_body(flag)
    (flag ? 1 : 0) rescue 0
  end

  def rescue_modifier_handler(flag)
    1 rescue (flag ? 2 : 3)
  end

  # Pattern matching: unguarded `in _` adds 0; guarded `in _ if flag` adds 1.
  def pattern_match_wildcard(x, flag)
    case x
    in 1 then 10
    in _ if flag then 20
    in _ then 0
    end
  end

  # Bound lambdas through operator assignment and grouping parens.
  def lambda_bindings(x)
    lazy ||= ->(a) { a + 1 }
    wrapped = (->(b) { b * 2 })
    lazy.call(wrapped.call(x))
  end

  def self.build(x)
    x > 0 ? x : 0
  end
end
