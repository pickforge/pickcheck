// Hand-derived golden fixture for Kotlin.

// complexity: 1 (base 1); cognitive: 0
fun trivial(x: Int): Int {
    return x + 1
}

// complexity: 15 (base 1 + 14 ifs); cognitive: 14
fun atLimit(x: Int): Int {
    var n = 0
    if (x == 1) n++
    if (x == 2) n++
    if (x == 3) n++
    if (x == 4) n++
    if (x == 5) n++
    if (x == 6) n++
    if (x == 7) n++
    if (x == 8) n++
    if (x == 9) n++
    if (x == 10) n++
    if (x == 11) n++
    if (x == 12) n++
    if (x == 13) n++
    if (x == 14) n++
    return n
}

// complexity: 16 (base 1 + 15 ifs); cognitive: 15
fun overComplexity(x: Int): Int {
    var n = 0
    if (x == 1) n++
    if (x == 2) n++
    if (x == 3) n++
    if (x == 4) n++
    if (x == 5) n++
    if (x == 6) n++
    if (x == 7) n++
    if (x == 8) n++
    if (x == 9) n++
    if (x == 10) n++
    if (x == 11) n++
    if (x == 12) n++
    if (x == 13) n++
    if (x == 14) n++
    if (x == 15) n++
    return n
}

// complexity: 6 (base 1 + if + for + while + inner if + catch);
// cognitive: 18 (if +1, for +2, while +3, try +0, inner if +4, catch +4... wait: try leaves nesting unchanged -> inner if +4, catch +4 => 1+2+3+4+4 = 14); depth: 5
fun overDepth(xs: List<Int>, flag: Boolean): Int {
    var n = 0
    if (flag) {
        for (x in xs) {
            while (n < x) {
                try {
                    if (x > 0) {
                        n++
                    }
                } catch (e: Exception) {
                    break
                }
            }
        }
    }
    return n
}

// complexity: 1; cognitive: 0; lines: 102
fun overLines(): Int {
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

// params: 7 (default values and vararg modifiers do not inflate count)
fun overParams(a: Int, b: Int = 1, c: Int, d: Int, e: Int, f: Int, vararg g: Int): Int {
    return a + b + c + d + e + f + g.size
}

// Nested local function and bound lambda are measured separately.
fun nested(x: Int): Int {
    fun inner(y: Int): Int {
        return if (y > 0) y else 0
    }
    val handler = { z: Int -> if (z > 0) z else -z }
    return inner(x) + handler(x)
}

// Every Kotlin decision construct:
// base 1 + if + && + else if + for + while + do-while + 2 non-default when entries
// + catch + || + ?: = 12
fun decisions(a: Boolean, b: Boolean, n: Int, fallback: Int?): Int {
    var total = 0
    if (a && b) {
        total += 1
    } else if (a) {
        total += 2
    }
    for (i in 0..n) {
        total += i
    }
    while (total < 10) {
        total += 1
    }
    do {
        total -= 1
    } while (total > 20)
    when (n) {
        1 -> total += 10
        2, 3 -> total += 20
        else -> total += 0
    }
    try {
        total += fallback ?: 0
    } catch (e: RuntimeException) {
        total = if (a || b) 1 else 0
    } finally {
        total += 1
    }
    return total
}

interface Contract {
    fun abstractMethod(x: Int = 1): Int
}

class Counter(private var count: Int) : Contract {
    var sealedValue: Int = 0
        private set

    init {
        if (count < 0) {
            count = 0
        }
    }

    constructor(seed: Int, extra: Int) : this(seed + extra) {
        if (extra > 0) {
            count += 1
        }
    }

    var amount: Int
        get() = if (count > 0) count else 0
        set(v) {
            count = if (v > 0) v else 0
        }

    override fun abstractMethod(x: Int): Int = x

    fun increment(step: Int): Int {
        if (step > 0) {
            count += step
        }
        return count
    }

    companion object {
        fun create(start: Int): Counter = Counter(if (start > 0) start else 0)
    }
}

// Multi-branch if / else if / else if / else (including comment between else and if)
fun elseIfChain(x: Int): Int {
    return if (x == 1) {
        1
    } else if (x == 2) {
        2
    } else /* comment */ if (x == 3) {
        3
    } else {
        0
    }
}

// Flat dispatch with 5 arms + else: complexity 6; cognitive 1
fun flatDispatch(kind: Int): String {
    return when (kind) {
        1 -> "one"
        2 -> "two"
        3 -> "three"
        4 -> "four"
        5 -> "five"
        else -> "other"
    }
}

// Parenthesised boolean chain: complexity 4; cognitive 2; bool_ops 3
fun boolChain(a: Boolean, b: Boolean, c: Boolean, d: Boolean): Boolean {
    return a && (b || c) && d
}

// Mixed boolean + Elvis sequence: complexity 4; cognitive 3; bool_ops 3
fun mixedSequence(a: Boolean?, b: Boolean, c: Boolean, d: Boolean): Boolean {
    return (a ?: b) && c || d
}

// Labeled break and continue add +1 each; unlabeled break adds 0.
fun labeledJump(rows: List<List<Int>>): Int {
    var n = 0
    outer@ for (row in rows) {
        for (cell in row) {
            if (cell > 0) {
                continue@outer
            }
            if (cell < 0) {
                break@outer
            }
            if (cell == 0) {
                break
            }
            n += cell
        }
    }
    return n
}

// Negative cases: safe calls (?.), not-null (!!), default parameter values with
// decisions, comments, and strings add nothing.
fun negativeSafeCallsAndDefaults(
    s: String?,
    fallback: Int = if (true) 1 else 2,
    flag: Boolean = true && false,
): Int {
    // if (a && b || c) while (true) {}
    val text = "if (a && b) a ?: b"
    val len = s?.length
    val forced = text!!.length
    return (len ?: 0) + forced + fallback + if (flag) 0 else 0
}

// Negative case: unbraced else with loop is else (+1) + nested for (+2), not else if.
fun unbracedElseLoop(flag: Boolean, items: List<Int>): Int {
    var n = 0
    if (flag) n = 1
    else for (x in items) n += x
    return n
}

// Negative case: unbraced for with nested if scores for (+1) + if (+2 at nesting 1).
fun unbracedForIf(items: List<Int>): Int {
    var n = 0
    for (x in items) if (x > 0) n += x
    return n
}

// Cognitive at default limit (15):
// for +1, for +2, for +3, if +4, else if +1, else if +1, && +1, || +1, when +1 -> 15
fun cognitiveAtLimit(xs: List<List<List<Int>>>, flag: Boolean): Int {
    var n = 0
    for (a in xs) {
        for (b in a) {
            for (c in b) {
                if (c > 0) {
                    n += 1
                } else if (c < 0) {
                    n -= 1
                } else if (a.isEmpty() && b.isEmpty() || flag) {
                    n = 0
                }
            }
        }
    }
    return when (n) {
        1 -> 1
        else -> 0
    }
}

// Over cognitive default limit (16): cognitiveAtLimit with extra top-level while (+1)
fun overCognitive(xs: List<List<List<Int>>>, flag: Boolean): Int {
    var n = 0
    while (n < 0) {
        n += 1
    }
    for (a in xs) {
        for (b in a) {
            for (c in b) {
                if (c > 0) {
                    n += 1
                } else if (c < 0) {
                    n -= 1
                } else if (a.isEmpty() && b.isEmpty() || flag) {
                    n = 0
                }
            }
        }
    }
    return when (n) {
        1 -> 1
        else -> 0
    }
}

// Conditional if-expression breaks a boolean chain:
// outer (a && b) && (...) has 2 ops; inner branches each have 1 op -> bool_ops 2.
// complexity: 6 (base 1 + 4 && + if); cognitive: 5 (&& +1, if +1, && +1, else +1, && +1); depth: 1
fun conditionalChainBreak(a: Boolean, b: Boolean, flag: Boolean, c: Boolean, d: Boolean, e: Boolean): Boolean {
    return (a && b) && (if (flag) c && d else d && e)
}
