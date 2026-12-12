// Hand-derived golden fixture for Swift.

// complexity: 1 (base 1); cognitive: 0
func trivial(_ x: Int) -> Int {
    return x + 1
}

// complexity: 15 (base 1 + 14 ifs); cognitive: 14
func atLimit(_ x: Int) -> Int {
    var n = 0
    if x == 1 { n += 1 }
    if x == 2 { n += 1 }
    if x == 3 { n += 1 }
    if x == 4 { n += 1 }
    if x == 5 { n += 1 }
    if x == 6 { n += 1 }
    if x == 7 { n += 1 }
    if x == 8 { n += 1 }
    if x == 9 { n += 1 }
    if x == 10 { n += 1 }
    if x == 11 { n += 1 }
    if x == 12 { n += 1 }
    if x == 13 { n += 1 }
    if x == 14 { n += 1 }
    return n
}

// complexity: 16 (base 1 + 15 ifs); cognitive: 15
func overComplexity(_ x: Int) -> Int {
    var n = 0
    if x == 1 { n += 1 }
    if x == 2 { n += 1 }
    if x == 3 { n += 1 }
    if x == 4 { n += 1 }
    if x == 5 { n += 1 }
    if x == 6 { n += 1 }
    if x == 7 { n += 1 }
    if x == 8 { n += 1 }
    if x == 9 { n += 1 }
    if x == 10 { n += 1 }
    if x == 11 { n += 1 }
    if x == 12 { n += 1 }
    if x == 13 { n += 1 }
    if x == 14 { n += 1 }
    if x == 15 { n += 1 }
    return n
}

// complexity: 6 (base 1 + if + for + while + inner if + catch);
// cognitive: 14 (if +1, for +2, while +3, do-try stays at 3, inner if +4, catch +4); depth: 5
func overDepth(_ xs: [Int], flag: Bool) -> Int {
    var n = 0
    if flag {
        for x in xs {
            while n < x {
                do {
                    if x > 0 {
                        n += 1
                    }
                } catch {
                    break
                }
            }
        }
    }
    return n
}

// complexity: 1; cognitive: 0; lines: 102
func overLines() -> Int {
    var n = 0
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
    return n
}

// params: 7 (external labels and default values do not inflate count)
func overParams(first a: Int, b: Int = 1, _ c: Int, d: Int, e: Int, f: Int, g: Int) -> Int {
    return a + b + c + d + e + f + g
}

// Nested local function and bound closure are measured separately.
func nested(_ x: Int) -> Int {
    func inner(_ y: Int) -> Int {
        return y > 0 ? y : 0
    }
    let handler = { (z: Int) -> Int in
        return z > 0 ? z : -z
    }
    return inner(x) + handler(x)
}

// Every Swift decision construct:
// base 1 + guard + if + && + else if + for + while + repeat-while + 2 non-default switch cases
// + ?? + catch + ternary + || = 14
func decisions(a: Bool, b: Bool, n: Int, fallback: Int?) -> Int {
    guard n >= 0 else {
        return 0
    }
    var total = 0
    if a && b {
        total += 1
    } else if a {
        total += 2
    }
    for i in 0...n where i > 0 {
        total += i
    }
    while total < 10 {
        total += 1
    }
    repeat {
        total -= 1
    } while total > 20
    switch n {
    case 1:
        total += 10
        fallthrough
    case 2, 3:
        total += 20
    default:
        total += 0
    }
    do {
        total += fallback ?? 0
    } catch {
        total = (a || b) ? 1 : 0
    }
    return total
}

protocol Countable {
    var count: Int { get set }
    init(count: Int)
    func step(_ n: Int) -> Int
}

class Counter: Countable {
    var count: Int {
        willSet(nextVal) {
            if nextVal < 0 {
                print("negative")
            }
        }
        didSet {
            if count > 100 {
                count = 100
            }
        }
    }

    required init(count: Int) {
        self.count = count > 0 ? count : 0
    }

    deinit {
        if count > 0 {
            count = 0
        }
    }

    var doubled: Int {
        return count > 0 ? count * 2 : 0
    }

    var clamped: Int {
        get {
            return count > 0 ? count : 0
        }
        set(v) {
            count = v > 0 ? v : 0
        }
    }

    func step(_ n: Int) -> Int {
        if n > 0 {
            count += n
        }
        return count
    }
}

extension Counter {
    func reset(ifNegative: Bool) {
        if ifNegative && count < 0 {
            count = 0
        }
    }
}

// Multi-branch if / else if / else if / else: complexity 4; cognitive 4; depth 1
func elseIfChain(_ x: Int) -> Int {
    if x == 1 {
        return 1
    } else if x == 2 {
        return 2
    } else if x == 3 {
        return 3
    } else {
        return 0
    }
}

// Flat dispatch with 5 cases + default: complexity 6; cognitive 1; depth 1
func flatDispatch(_ kind: Int) -> String {
    switch kind {
    case 1:
        return "one"
    case 2:
        return "two"
    case 3:
        return "three"
    case 4:
        return "four"
    case 5:
        return "five"
    default:
        return "other"
    }
}

// Parenthesised boolean chain (single-element tuple_expression): complexity 4; cognitive 2; bool_ops 3
func boolChain(a: Bool, b: Bool, c: Bool, d: Bool) -> Bool {
    return a && (b || c) && d
}

// Ternary breaks boolean chains: complexity 4; cognitive 3; bool_ops 1
func ternaryBreak(a: Bool, b: Bool, c: Bool, d: Bool, e: Bool) -> Bool {
    return (a && b) ? (c || d) : e
}

// Mixed nil-coalescing + boolean sequence: complexity 4; cognitive 3; bool_ops 3
func mixedSequence(a: Bool?, b: Bool, c: Bool, d: Bool) -> Bool {
    return (a ?? b) && c || d
}

// Labeled break and continue add +1 each; unlabeled break adds 0.
func labeledJump(_ rows: [[Int]]) -> Int {
    var n = 0
    outer: for row in rows {
        for cell in row {
            if cell > 0 {
                continue outer
            }
            if cell < 0 {
                break outer
            }
            if cell == 0 {
                break
            }
            n += cell
        }
    }
    return n
}

// Negative cases: optional chaining (?.), force unwrap (!), default parameter values
// with decisions, bare do-block without catch, comments, and strings add nothing.
func negativeCases(
    s: String?,
    fallback: Int = true ? 1 : 2,
    flag: Bool = true && false
) -> Int {
    // if a && b || c { while true {} }
    let text = "if a && b { a ?? b }"
    let len = s?.count
    let forced = text.first!
    var result = (len ?? 0) + fallback
    do {
        result += forced.isASCII ? 1 : 0
    }
    return flag ? result : 0
}

// Cognitive at default limit (15):
// for +1, for +2, for +3, if +4, else if +1, else if +1, && +1, || +1, switch +1 -> 15
func cognitiveAtLimit(_ xs: [[[Int]]], flag: Bool) -> Int {
    var n = 0
    for a in xs {
        for b in a {
            for c in b {
                if c > 0 {
                    n += 1
                } else if c < 0 {
                    n -= 1
                } else if a.isEmpty && b.isEmpty || flag {
                    n = 0
                }
            }
        }
    }
    switch n {
    case 1:
        return 1
    default:
        return 0
    }
}

// Over cognitive default limit (16): cognitiveAtLimit + 1 top-level while
func overCognitive(_ xs: [[[Int]]], flag: Bool) -> Int {
    var n = 0
    while n < 0 {
        n += 1
    }
    for a in xs {
        for b in a {
            for c in b {
                if c > 0 {
                    n += 1
                } else if c < 0 {
                    n -= 1
                } else if a.isEmpty && b.isEmpty || flag {
                    n = 0
                }
            }
        }
    }
    switch n {
    case 1:
        return 1
    default:
        return 0
    }
}
