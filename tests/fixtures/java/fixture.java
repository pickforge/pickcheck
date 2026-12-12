// Hand-derived golden fixture for Java.
import java.io.Closeable;
import java.io.IOException;
import java.util.List;
import java.util.function.IntBinaryOperator;
import java.util.function.IntUnaryOperator;

class JavaFixture {
    // complexity: 1 (base 1); cognitive: 0
    int trivial(int x) {
        return x + 1;
    }

    // complexity: 15 (base 1 + 14 ifs); cognitive: 14
    int atLimit(int x) {
        int n = 0;
        if (x == 1) { n += 1; }
        if (x == 2) { n += 1; }
        if (x == 3) { n += 1; }
        if (x == 4) { n += 1; }
        if (x == 5) { n += 1; }
        if (x == 6) { n += 1; }
        if (x == 7) { n += 1; }
        if (x == 8) { n += 1; }
        if (x == 9) { n += 1; }
        if (x == 10) { n += 1; }
        if (x == 11) { n += 1; }
        if (x == 12) { n += 1; }
        if (x == 13) { n += 1; }
        if (x == 14) { n += 1; }
        return n;
    }

    // complexity: 16 (base 1 + 15 ifs); cognitive: 15
    int overComplexity(int x) {
        int n = 0;
        if (x == 1) { n += 1; }
        if (x == 2) { n += 1; }
        if (x == 3) { n += 1; }
        if (x == 4) { n += 1; }
        if (x == 5) { n += 1; }
        if (x == 6) { n += 1; }
        if (x == 7) { n += 1; }
        if (x == 8) { n += 1; }
        if (x == 9) { n += 1; }
        if (x == 10) { n += 1; }
        if (x == 11) { n += 1; }
        if (x == 12) { n += 1; }
        if (x == 13) { n += 1; }
        if (x == 14) { n += 1; }
        if (x == 15) { n += 1; }
        return n;
    }

    // complexity: 6 (base 1 + if + enhanced for + while + inner if + catch);
    // cognitive: 14 (if +1, for +2, while +3, inner if +4, catch +4); depth: 5
    int overDepth(List<Integer> xs, boolean flag) {
        int n = 0;
        if (flag) {
            for (int x : xs) {
                while (n < x) {
                    try {
                        if (x > 0) {
                            n += 1;
                        }
                    } catch (RuntimeException e) {
                        break;
                    }
                }
            }
        }
        return n;
    }

    // complexity: 1; cognitive: 0; lines: 102
    int overLines() {
        int n = 0;
        n += 1;
        n += 2;
        n += 3;
        n += 4;
        n += 5;
        n += 6;
        n += 7;
        n += 8;
        n += 9;
        n += 10;
        n += 11;
        n += 12;
        n += 13;
        n += 14;
        n += 15;
        n += 16;
        n += 17;
        n += 18;
        n += 19;
        n += 20;
        n += 21;
        n += 22;
        n += 23;
        n += 24;
        n += 25;
        n += 26;
        n += 27;
        n += 28;
        n += 29;
        n += 30;
        n += 31;
        n += 32;
        n += 33;
        n += 34;
        n += 35;
        n += 36;
        n += 37;
        n += 38;
        n += 39;
        n += 40;
        n += 41;
        n += 42;
        n += 43;
        n += 44;
        n += 45;
        n += 46;
        n += 47;
        n += 48;
        n += 49;
        n += 50;
        n += 51;
        n += 52;
        n += 53;
        n += 54;
        n += 55;
        n += 56;
        n += 57;
        n += 58;
        n += 59;
        n += 60;
        n += 61;
        n += 62;
        n += 63;
        n += 64;
        n += 65;
        n += 66;
        n += 67;
        n += 68;
        n += 69;
        n += 70;
        n += 71;
        n += 72;
        n += 73;
        n += 74;
        n += 75;
        n += 76;
        n += 77;
        n += 78;
        n += 79;
        n += 80;
        n += 81;
        n += 82;
        n += 83;
        n += 84;
        n += 85;
        n += 86;
        n += 87;
        n += 88;
        n += 89;
        n += 90;
        n += 91;
        n += 92;
        n += 93;
        n += 94;
        n += 95;
        n += 96;
        n += 97;
        n += 98;
        return n;
    }

    // params: 7 (receiver_parameter excluded, spread_parameter counts as 1)
    int overParams(JavaFixture this, int a, int b, int c, int d, int e, int f, int... rest) {
        return a + b + c + d + e + f + rest.length;
    }

    // Bound lambdas and anonymous callback are measured separately.
    int nested(List<Integer> xs, int x) {
        IntUnaryOperator handler = y -> y > 0 ? y : -y;
        IntBinaryOperator combine = (a, b) -> a + b;
        int mapped = xs.stream().mapToInt(v -> v * 2).sum();
        return combine.applyAsInt(handler.applyAsInt(x), mapped);
    }

    // Every Java decision construct:
    // base 1 + if + && + else if + for + enhanced for + while + do + 2 switch cases
    // + catch + ternary + || = 13
    int decisions(boolean a, boolean b, int n, List<Integer> xs, Closeable res) {
        int total = 0;
        if (a && b) {
            total += 1;
        } else if (a) {
            total += 2;
        }
        for (int i = 0; i < n; i++) {
            total += i;
        }
        for (int item : xs) {
            total += item;
        }
        while (total < 10) {
            total += 1;
        }
        do {
            total -= 1;
        } while (total > 20);
        switch (n) {
            case 1:
                total += 10;
                break;
            case 2, 3:
                total += 20;
                break;
            default:
                total += 0;
                break;
        }
        try (Closeable c = res) {
            total += c.hashCode();
        } catch (IOException e) {
            total = (a || b) ? 1 : 0;
        } finally {
            total += 0;
        }
        return total;
    }

    // Multi-branch else-if chain: complexity 5 (base 1 + 4 ifs); cognitive 5 (if + 3 else if + else); depth 1
    int elseIfChain(int x) {
        if (x == 1) {
            return 1;
        } else if (x == 2) {
            return 2;
        } else if (x == 3) {
            return 3;
        } else if (x == 4) {
            return 4;
        } else {
            return 0;
        }
    }

    // Flat dispatch with many arms: complexity 7 (base 1 + 6 cases); cognitive 1 (single switch); depth 1
    int flatDispatch(int code) {
        return switch (code) {
            case 1 -> 10;
            case 2 -> 20;
            case 3 -> 30;
            case 4 -> 40;
            case 5 -> 50;
            case 6 -> 60;
            default -> 0;
        };
    }

    // Mixed boolean sequence: complexity 4 (base 1 + && + || + &&); cognitive 3 (&&, ||, &&); bool_ops 3
    boolean mixedBooleanSequence(boolean a, boolean b, boolean c, boolean d) {
        return a && b || c && d;
    }

    // Over bool_ops limit: complexity 5 (base 1 + 4 &&); cognitive 1 (single && sequence); bool_ops 4
    boolean overBoolOps(boolean a, boolean b, boolean c, boolean d, boolean e) {
        return a && b && c && d && e;
    }

    // Labeled break and continue: complexity 4 (base 1 + 2 for + if);
    // cognitive 8 (outer for +1, inner for +2, if +3, labeled break +1, labeled continue +1); depth 3
    int labeledJump(int n) {
        int total = 0;
        outer:
        for (int i = 0; i < n; i++) {
            for (int j = 0; j < n; j++) {
                if (i + j > 5) {
                    break outer;
                }
                continue outer;
            }
        }
        return total;
    }

    // Construct nested three deep: complexity 4 (base 1 + 3 ifs);
    // cognitive 6 (if +1, if +2, if +3); depth 3
    int nestedThreeDeep(boolean a, boolean b, boolean c) {
        if (a) {
            if (b) {
                if (c) {
                    return 1;
                }
            }
        }
        return 0;
    }

    // Negative case: operators and keywords inside strings and comments add 0.
    String stringOperators() {
        // if (a && b) || c ? d : e
        return "if (a && b) || switch (x) { case 1: break outer; }";
    }

    // Negative case: unlabeled break, continue, return, assert, and finally add 0 to cognitive/complexity.
    int negativeUnlabeledAndFinally(int n) {
        assert n >= 0;
        int total = 0;
        for (int i = 0; i < n; i++) {
            if (i == 2) {
                continue;
            }
            if (i == 5) {
                break;
            }
            total += i;
        }
        try {
            return total;
        } finally {
            total += 1;
        }
    }

    // Negative case: switch expression breaks outer bool_ops chain.
    boolean switchBreaksBoolChain(boolean a, boolean b, int mode, boolean c, boolean d) {
        return (a && b) && switch (mode) {
            case 1 -> c && d;
            default -> false;
        };
    }

    static {
        if (Boolean.getBoolean("debug")) {
            System.out.println("init");
        }
    }

    JavaFixture() {
        this(0);
    }

    JavaFixture(int seed) {
        if (seed < 0) {
            throw new IllegalArgumentException("seed");
        }
    }
}

interface JavaContract {
    void abstractOnly(int x);

    default int defaultMethod(int x) {
        return x > 0 ? x : 0;
    }
}

record JavaPoint(int x, int y) {
    JavaPoint {
        if (x < 0 || y < 0) {
            throw new IllegalArgumentException("negative");
        }
    }
}
