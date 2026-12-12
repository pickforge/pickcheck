// Hand-derived golden fixture for C++.
#include <stdexcept>
#include <string>
#include <vector>

class CppFixture {
public:
    CppFixture() = default;
    CppFixture(const CppFixture&) = delete;

    // complexity: 1 (base 1); cognitive: 0
    int trivial(int x) const {
        return x + 1;
    }

    // complexity: 15 (base 1 + 14 ifs); cognitive: 14
    int at_limit(int x) const {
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
    int over_complexity(int x) const {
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

    // complexity: 6 (base 1 + if + range for + while + inner if + catch);
    // cognitive: 14 (if +1, for +2, while +3, inner if +4, catch +4); depth: 5
    int over_depth(const std::vector<int>& xs, bool flag) const {
        int n = 0;
        if (flag) {
            for (int x : xs) {
                while (n < x) {
                    try {
                        if (x > 0) {
                            n += 1;
                        }
                    } catch (const std::exception&) {
                        break;
                    }
                }
            }
        }
        return n;
    }

    // complexity: 1; cognitive: 0; lines: 102
    int over_lines() const {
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

    // params: 7 (default expression excluded from body)
    int over_params(int a = true ? 1 : 0, int b = 2, int c = 3, int d = 4, int e = 5, int f = 6, int g = 7) const {
        return a + b + c + d + e + f + g;
    }

    // Bound and anonymous lambdas are measured separately.
    int nested(int x) const {
        auto handler = [](int y) { return y > 0 ? y : -y; };
        auto invoke = [](auto fn, int v) { return fn(v); };
        return handler(x) + invoke([](int z) { return z * 2; }, x);
    }

    int out_of_line(bool a, bool b, int n, const std::vector<int>& xs) const;

    ~CppFixture() {
        if (false) {
            return;
        }
    }
};

// Every C++ decision construct:
// base 1 + if + && + else if + for + range for + while + do + 2 switch cases + catch + ternary + || = 13
int CppFixture::out_of_line(bool a, bool b, int n, const std::vector<int>& xs) const {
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
    case 2:
        total += 20;
        break;
    default:
        total += 0;
        break;
    }
    try {
        total += 1;
    } catch (const std::exception&) {
        total = (a || b) ? 1 : 0;
    }
    return total;
}

// Multi-branch else-if chain: complexity 5; cognitive 5; depth 1
int else_if_chain(int x) {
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

// Flat dispatch: complexity 7 (base 1 + 6 cases); cognitive 1; depth 1
int flat_dispatch(int code) {
    switch (code) {
    case 1: return 10;
    case 2: return 20;
    case 3: return 30;
    case 4: return 40;
    case 5: return 50;
    case 6: return 60;
    default: return 0;
    }
}

// Mixed boolean sequence with alternative tokens: complexity 4; cognitive 3; bool_ops 3
bool mixed_boolean_sequence(bool a, bool b, bool c, bool d) {
    return a and b or c and d;
}

// Over bool_ops limit: complexity 5; cognitive 1; bool_ops 4
bool over_bool_ops(bool a, bool b, bool c, bool d, bool e) {
    return a && b && c && d && e;
}

// Goto statement: flat +1 cognitive
int goto_jump(int n) {
    int total = 0;
    for (int i = 0; i < n; i++) {
        if (i > 5) {
            goto done;
        }
        total += i;
    }
done:
    return total;
}

// Construct nested three deep: complexity 4; cognitive 6; depth 3
int nested_three_deep(bool a, bool b, bool c) {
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
std::string string_operators() {
    // if (a && b) || c ? d : e
    return "if (a && b) or switch (x) { case 1: goto done; }";
}

// Constructor function-try-block: complexity 3 (base 1 + if + catch); cognitive 2 (if +1, catch +1); depth 2
struct TryBox {
    explicit TryBox(int x) try {
        if (x < 0) {
            throw std::runtime_error("neg");
        }
    } catch (const std::exception&) {
    }
};
