<?php
// Hand-derived golden fixture for PHP.

interface PhpContract
{
    public function abstractOnly(int $x): int;
}

class PhpFixture implements PhpContract
{
    public function __construct(
        private int $seed = 0,
    ) {}

    public function abstractOnly(int $x): int
    {
        return $x;
    }

    // complexity: 1 (base 1); cognitive: 0
    public function trivial(int $x): int
    {
        return $x + 1;
    }

    // complexity: 15 (base 1 + 14 ifs); cognitive: 14
    public function atLimit(int $x): int
    {
        $n = 0;
        if ($x === 1) { $n += 1; }
        if ($x === 2) { $n += 1; }
        if ($x === 3) { $n += 1; }
        if ($x === 4) { $n += 1; }
        if ($x === 5) { $n += 1; }
        if ($x === 6) { $n += 1; }
        if ($x === 7) { $n += 1; }
        if ($x === 8) { $n += 1; }
        if ($x === 9) { $n += 1; }
        if ($x === 10) { $n += 1; }
        if ($x === 11) { $n += 1; }
        if ($x === 12) { $n += 1; }
        if ($x === 13) { $n += 1; }
        if ($x === 14) { $n += 1; }
        return $n;
    }

    // complexity: 16 (base 1 + 15 ifs); cognitive: 15
    public function overComplexity(int $x): int
    {
        $n = 0;
        if ($x === 1) { $n += 1; }
        if ($x === 2) { $n += 1; }
        if ($x === 3) { $n += 1; }
        if ($x === 4) { $n += 1; }
        if ($x === 5) { $n += 1; }
        if ($x === 6) { $n += 1; }
        if ($x === 7) { $n += 1; }
        if ($x === 8) { $n += 1; }
        if ($x === 9) { $n += 1; }
        if ($x === 10) { $n += 1; }
        if ($x === 11) { $n += 1; }
        if ($x === 12) { $n += 1; }
        if ($x === 13) { $n += 1; }
        if ($x === 14) { $n += 1; }
        if ($x === 15) { $n += 1; }
        return $n;
    }

    // complexity: 6 (base 1 + if + foreach + while + inner if + catch);
    // cognitive: 14 (if +1, foreach +2, while +3, inner if +4, catch +4); depth: 5
    public function overDepth(array $xs, bool $flag): int
    {
        $n = 0;
        if ($flag) {
            foreach ($xs as $x) {
                while ($n < $x) {
                    try {
                        if ($x > 0) {
                            $n += 1;
                        }
                    } catch (\RuntimeException $e) {
                        break;
                    }
                }
            }
        }
        return $n;
    }

    // complexity: 1; cognitive: 0; lines: 103
    public function overLines(): int
    {
        $n = 0;
        $n += 1;
        $n += 2;
        $n += 3;
        $n += 4;
        $n += 5;
        $n += 6;
        $n += 7;
        $n += 8;
        $n += 9;
        $n += 10;
        $n += 11;
        $n += 12;
        $n += 13;
        $n += 14;
        $n += 15;
        $n += 16;
        $n += 17;
        $n += 18;
        $n += 19;
        $n += 20;
        $n += 21;
        $n += 22;
        $n += 23;
        $n += 24;
        $n += 25;
        $n += 26;
        $n += 27;
        $n += 28;
        $n += 29;
        $n += 30;
        $n += 31;
        $n += 32;
        $n += 33;
        $n += 34;
        $n += 35;
        $n += 36;
        $n += 37;
        $n += 38;
        $n += 39;
        $n += 40;
        $n += 41;
        $n += 42;
        $n += 43;
        $n += 44;
        $n += 45;
        $n += 46;
        $n += 47;
        $n += 48;
        $n += 49;
        $n += 50;
        $n += 51;
        $n += 52;
        $n += 53;
        $n += 54;
        $n += 55;
        $n += 56;
        $n += 57;
        $n += 58;
        $n += 59;
        $n += 60;
        $n += 61;
        $n += 62;
        $n += 63;
        $n += 64;
        $n += 65;
        $n += 66;
        $n += 67;
        $n += 68;
        $n += 69;
        $n += 70;
        $n += 71;
        $n += 72;
        $n += 73;
        $n += 74;
        $n += 75;
        $n += 76;
        $n += 77;
        $n += 78;
        $n += 79;
        $n += 80;
        $n += 81;
        $n += 82;
        $n += 83;
        $n += 84;
        $n += 85;
        $n += 86;
        $n += 87;
        $n += 88;
        $n += 89;
        $n += 90;
        $n += 91;
        $n += 92;
        $n += 93;
        $n += 94;
        $n += 95;
        $n += 96;
        $n += 97;
        $n += 98;
        return $n;
    }

    // params: 7 (variadic counts as 1; default value excluded from body)
    public function overParams(int $a, int $b = 1, int $c = 2, int $d = 3, int $e = 4, int $f = 5, int ...$rest): int
    {
        return $a + $b + $c + $d + $e + $f + count($rest);
    }

    // Bound arrow/anonymous functions and anonymous callback measured separately.
    public function nested(array $xs, int $x): int
    {
        $handler = fn(int $y): int => $y > 0 ? $y : -$y;
        $anon = function (int $z): int { return $z + 1; };
        $mapped = array_map(fn(int $v): int => $v * 2, $xs);
        return $handler($x) + $anon($x) + count($mapped);
    }

    // Every PHP decision construct:
    // base 1 + if + && + elseif + for + foreach + while + do + 2 switch cases
    // + ??= + ?? + catch + ternary + || = 15
    public function decisions(bool $a, bool $b, int $n, array $xs, ?int $fallback): int
    {
        $total = 0;
        if ($a && $b) {
            $total += 1;
        } elseif ($a) {
            $total += 2;
        }
        for ($i = 0; $i < $n; $i++) {
            $total += $i;
        }
        foreach ($xs as $item) {
            $total += $item;
        }
        while ($total < 10) {
            $total += 1;
        }
        do {
            $total -= 1;
        } while ($total > 20);
        switch ($n) {
            case 1:
                $total += 10;
                break;
            case 2:
                $total += 20;
                break;
            default:
                $total += 0;
                break;
        }
        $fallback ??= 1;
        try {
            $total += $fallback ?? 0;
        } catch (\RuntimeException $e) {
            $total = ($a || $b) ? 1 : 0;
        } finally {
            $total += 0;
        }
        return $total;
    }

    // Multi-branch elseif / else if chain: complexity 5; cognitive 5; depth 1
    public function elseIfChain(int $x): int
    {
        if ($x === 1) {
            return 1;
        } elseif ($x === 2) {
            return 2;
        } else if ($x === 3) {
            return 3;
        } elseif ($x === 4) {
            return 4;
        } else {
            return 0;
        }
    }

    // Flat dispatch with PHP 8 match: complexity 7 (base 1 + 6 arms, default adds 0); cognitive 1; depth 1
    public function flatDispatch(int $code): int
    {
        return match ($code) {
            1 => 10,
            2 => 20,
            3 => 30,
            4 => 40,
            5 => 50,
            6 => 60,
            default => 0,
        };
    }

    // Mixed boolean sequence: complexity 4; cognitive 3; bool_ops 3
    public function mixedBooleanSequence(bool $a, bool $b, bool $c, bool $d): bool
    {
        return $a && $b || $c and $d;
    }

    // Over bool_ops limit: complexity 5; cognitive 1; bool_ops 4
    public function overBoolOps(bool $a, bool $b, bool $c, bool $d, bool $e): bool
    {
        return $a && $b && $c && $d && $e;
    }

    // Goto statement: flat +1 cognitive
    public function gotoJump(int $n): int
    {
        $total = 0;
        for ($i = 0; $i < $n; $i++) {
            if ($i > 5) {
                goto done;
            }
            $total += $i;
        }
        done:
        return $total;
    }

    // Construct nested three deep: complexity 4; cognitive 6; depth 3
    public function nestedThreeDeep(bool $a, bool $b, bool $c): int
    {
        if ($a) {
            if ($b) {
                if ($c) {
                    return 1;
                }
            }
        }
        return 0;
    }

    // Negative case: operators inside strings/comments and nullsafe ?-> add 0.
    public function negativeStringsAndNullsafe(?object $obj): int
    {
        // if ($a && $b) || $c ? $d : $e
        $text = 'if ($a && $b) ?? match ($x) { 1 => 2, default => 0 }';
        return ($obj?->value ?? 0) + strlen($text);
    }

    // Negative case: match expression breaks outer bool_ops chain.
    public function matchBreaksBoolChain(bool $a, bool $b, int $mode, bool $c, bool $d): bool
    {
        return ($a && $b) && match ($mode) {
            1 => $c && $d,
            default => false,
        };
    }

    // Case-insensitive keyword logical operators and augmented-assignment lambda binding.
    public function keywordOpsAndLazy(bool $a, bool $b, bool $c): int
    {
        $lazy ??= fn(int $v): int => $v + 1;
        return ($a AND $b OR $c) ? $lazy(1) : 0;
    }

    // PHP 8.4 property hooks: concrete hooks measured, bodyless interface hooks skipped.
    public string $tag {
        get => $this->tag !== '' ? $this->tag : 'default';
        set(string $value) {
            if ($value !== '') {
                $this->tag = $value;
            }
        }
    }

    // Anonymous class inside a named class does not inherit the outer class qualifier.
    public function makeRunner(): object
    {
        return new class {
            public function run(int $x): int
            {
                return $x > 0 ? $x : 0;
            }
        };
    }
}

function phpTopLevel(int $x): int
{
    return $x ?: 1;
}
