// Hand-derived golden fixture for C#.
using System;
using System.Collections.Generic;
using System.Linq;

namespace Fixtures;

public interface IContract
{
    int AbstractOnly(int x);
    int DefaultMethod(int x) => x > 0 ? x : 0;
}

public class CSharpFixture : IContract
{
    private int _value;

    public int AutoProp { get; set; } = 0;

    public int ExprProp => _value > 0 ? _value : 0;

    public int Value
    {
        get
        {
            return _value > 0 ? _value : 0;
        }
        set
        {
            if (value >= 0) { _value = value; }
        }
    }

    public int this[int row, int col = 0] => row > 0 && col > 0 ? row + col : 0;

    public int AbstractOnly(int x) => x;

    // complexity: 1 (base 1); cognitive: 0
    public int Trivial(int x)
    {
        return x + 1;
    }

    // complexity: 15 (base 1 + 14 ifs); cognitive: 14
    public int AtLimit(int x)
    {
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
    public int OverComplexity(int x)
    {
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

    // complexity: 6 (base 1 + if + foreach + while + inner if + catch);
    // cognitive: 14 (if +1, foreach +2, while +3, inner if +4, catch +4); depth: 5
    public int OverDepth(IEnumerable<int> xs, bool flag)
    {
        int n = 0;
        if (flag)
        {
            foreach (int x in xs)
            {
                while (n < x)
                {
                    try
                    {
                        if (x > 0)
                        {
                            n += 1;
                        }
                    }
                    catch (Exception)
                    {
                        break;
                    }
                }
            }
        }
        return n;
    }

    // complexity: 1; cognitive: 0; lines: 102
    public int OverLines()
    {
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

    // params: 7 (params array counts as 1; default expression excluded from body)
    public int OverParams(int a, int b = 1, int c = 2, int d = 3, int e = 4, int f = 5, params int[] rest)
    {
        return a + b + c + d + e + f + rest.Length;
    }

    // Local function, bound lambda, anonymous method, and callback measured separately.
    public int Nested(List<int> xs, int x)
    {
        int Inner(int y) => y > 0 ? y : 0;
        Func<int, int> handler = z => z > 0 ? z : -z;
        Func<int, int> anon = delegate(int w) { return w + 1; };
        int mapped = xs.Select(v => v * 2).Sum();
        return Inner(x) + handler(x) + anon(x) + mapped;
    }

    // Every C# decision construct:
    // base 1 + if + && + else if + for + foreach + while + do + 2 switch cases
    // + ?? + ??= + catch + catch filter && + ternary + || = 16
    public int Decisions(bool a, bool b, int n, List<int> xs, int? fallback)
    {
        int total = 0;
        if (a && b)
        {
            total += 1;
        }
        else if (a)
        {
            total += 2;
        }
        for (int i = 0; i < n; i++)
        {
            total += i;
        }
        foreach (int item in xs)
        {
            total += item;
        }
        while (total < 10)
        {
            total += 1;
        }
        do
        {
            total -= 1;
        } while (total > 20);
        switch (n)
        {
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
        fallback ??= 1;
        try
        {
            total += fallback ?? 0;
        }
        catch (Exception) when (a && b)
        {
            total = (a || b) ? 1 : 0;
        }
        finally
        {
            total += 0;
        }
        return total;
    }

    // Multi-branch else-if chain: complexity 5; cognitive 5; depth 1
    public int ElseIfChain(int x)
    {
        if (x == 1)
        {
            return 1;
        }
        else if (x == 2)
        {
            return 2;
        }
        else if (x == 3)
        {
            return 3;
        }
        else if (x == 4)
        {
            return 4;
        }
        else
        {
            return 0;
        }
    }

    // Flat dispatch with switch expression: 6 arms + guarded discard (counts) + unguarded _ (0)
    // complexity: 8 (base 1 + 7 non-default arms); cognitive: 1 (single switch); depth: 1
    public int FlatDispatch(int code, bool flag) => code switch
    {
        1 => 10,
        2 => 20,
        3 => 30,
        4 => 40,
        5 => 50,
        6 => 60,
        _ when flag => 70,
        _ => 0,
    };

    // Mixed boolean sequence: complexity 4; cognitive 3; bool_ops 3
    public bool MixedBooleanSequence(bool a, bool b, bool c, bool d)
    {
        return a && b || c && d;
    }

    // Over bool_ops limit: complexity 5; cognitive 1; bool_ops 4
    public bool OverBoolOps(bool a, bool b, bool c, bool d, bool e)
    {
        return a && b && c && d && e;
    }

    // Goto statement: flat +1 cognitive
    public int GotoJump(int n)
    {
        int total = 0;
        for (int i = 0; i < n; i++)
        {
            if (i > 5)
            {
                goto done;
            }
            total += i;
        }
    done:
        return total;
    }

    // Construct nested three deep: complexity 4; cognitive 6; depth 3
    public int NestedThreeDeep(bool a, bool b, bool c)
    {
        if (a)
        {
            if (b)
            {
                if (c)
                {
                    return 1;
                }
            }
        }
        return 0;
    }

    // Negative case: operators and keywords inside strings/comments and null-conditional ?. add 0.
    public int NegativeStringsAndNullConditional(string? s)
    {
        // if (a && b) || c ? d : e
        string literal = "if (a && b) ?? c switch { 1 => 2, _ => 0 }";
        return (s?.Length ?? 0) + literal.Length;
    }

    // Negative case: switch expression breaks outer bool_ops chain.
    public bool SwitchBreaksBoolChain(bool a, bool b, int mode, bool c, bool d)
    {
        return (a && b) && (mode switch
        {
            1 => c && d,
            _ => false,
        });
    }

    public CSharpFixture(int seed)
    {
        if (seed < 0) { throw new ArgumentOutOfRangeException(nameof(seed)); }
        _value = seed;
    }

    ~CSharpFixture()
    {
        if (_value > 0) { _value = 0; }
    }

    public static CSharpFixture operator +(CSharpFixture left, CSharpFixture right)
    {
        return new CSharpFixture(left._value + right._value);
    }
}
