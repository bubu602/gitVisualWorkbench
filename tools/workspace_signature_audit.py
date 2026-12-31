"""Bounded syntactic duplicate-definition audit, not a C++ parser/compiler.

Scans ordinary in-class member definitions and MainWindow::member definitions
with a direct function body. Ignores comments, string/char/raw literals and
preprocessor lines; recognizes distinct arms of the SAME #if group as mutually
exclusive. Does not solve separate conditional expressions, macros, templates,
operators, constructor initializer lists, typedef aliases or arbitrary C++
declarators. Native compiler remains authoritative.
"""
from collections import defaultdict
from dataclasses import dataclass
from pathlib import Path
from bisect import bisect_right
from itertools import combinations
import argparse
import re

MASK = re.compile(
    r'''(?:u8|u|U|L)?R"(?P<d>[^ ()\\\t\r\n]{0,16})\(.*?\)(?P=d)"'''
    r'''|//[^\n]*|/\*.*?\*/|(?:u8|u|U|L)?"(?:\\.|[^"\\\n])*"'''
    r"""|(?<![\w])(?:u8|u|U|L)?'(?:\\.|[^'\\\n])*'"""
    r'''|(?P<pp>^[ \t]*\#(?:[^\n]*\\\n)*[^\n]*)''',
    re.M | re.S,
)
TOKEN = re.compile(r"[A-Za-z_][A-Za-z_0-9]*|::|&&|->|\.\.\.|[^\s]")
ID = re.compile(r"[A-Za-z_][A-Za-z_0-9]*\Z")
QUAL = {"const", "volatile", "&", "&&", "override", "final", "noexcept"}
TYPES = {"const", "volatile", "signed", "unsigned", "short", "long", "int",
         "char", "bool", "float", "double", "void", "wchar_t", "char8_t",
         "char16_t", "char32_t", "auto"}


@dataclass(frozen=True)
class Definition:
    signature: tuple
    file: str
    line: int
    guards: tuple


class Lexed:
    def __init__(self, source, filename):
        self.source, self.filename = source, filename
        self.positions, self.guards = [-1], [()]
        stack = []

        def mask(m):
            if m.group("pp"):
                directive = re.match(r"[ \t]*\#[ \t]*(\w+)", m.group())
                word = directive.group(1) if directive else ""
                if word in ("if", "ifdef", "ifndef"):
                    stack.append(((filename, m.start()), 0))
                elif word in ("elif", "elifdef", "elifndef", "else") and stack:
                    key, arm = stack[-1]
                    stack[-1] = (key, arm + 1)
                elif word == "endif" and stack:
                    stack.pop()
                self.positions.append(m.end())
                self.guards.append(tuple(stack))
            return "".join("\n" if c == "\n" else " " for c in m.group())

        masked = MASK.sub(mask, source)
        self.tokens = [(m.group(), m.start()) for m in TOKEN.finditer(masked)]

    def definition(self, key, pos):
        return Definition(key, self.filename, self.source.count("\n", 0, pos) + 1,
                          self.guards[bisect_right(self.positions, pos) - 1])


def matching(tokens, i, left, right):
    depth = 1
    for j in range(i + 1, len(tokens)):
        if tokens[j][0] == left:
            depth += 1
        elif tokens[j][0] == right:
            depth -= 1
            if not depth:
                return j
    raise ValueError(f"unbalanced {left} at {tokens[i]}")


def parameters(ts):
    # Bounded ordinary parameter grammar. Keep type and qualifiers distinct;
    # discard defaults and an unambiguous ordinary trailing parameter name.
    out, cur = [], []
    angles = parens = brackets = braces = 0
    default = False
    for x in ts + [","]:
        if x == "," and not (angles or parens or brackets or braces):
            if (len(cur) > 1 and ID.fullmatch(cur[-1]) and cur[-1] not in TYPES
                and cur[-2] != "::" and any(y not in ("const", "volatile") for y in cur[:-1])):
                cur = cur[:-1]
            if cur:
                out.append(tuple(cur))
            cur, default = [], False
            continue
        if x == "=" and not (angles or parens or brackets or braces):
            default = True
            continue
        if not default:
            cur.append(x)
        if x == "<":
            angles += 1
        elif x == ">":
            angles = max(0, angles - 1)
        elif x == "(":
            parens += 1
        elif x == ")":
            parens -= 1
        elif x == "[":
            brackets += 1
        elif x == "]":
            brackets -= 1
        elif x == "{":
            braces += 1
        elif x == "}":
            braces -= 1
    return tuple(out)


def signature(tokens, open_i):
    if open_i == 0 or not ID.fullmatch(tokens[open_i - 1][0]):
        return None
    end = matching(tokens, open_i, "(", ")")
    j, quals = end + 1, []
    while j < len(tokens) and tokens[j][0] in QUAL:
        x = tokens[j][0]
        if x in ("const", "volatile", "&", "&&"):
            quals.append(x)
        j += 1
        if x == "noexcept" and j < len(tokens) and tokens[j][0] == "(":
            j = matching(tokens, j, "(", ")") + 1
    if j >= len(tokens) or tokens[j][0] != "{":
        return None
    typ = parameters([x for x, _ in tokens[open_i + 1:end]])
    return (tokens[open_i - 1][0], typ, tuple(quals)), tokens[open_i - 1][1], j


def class_definitions(source, name="WorkspaceFlowTest", filename="<memory>"):
    lexed = Lexed(source, filename)
    tokens = lexed.tokens
    begin = next(i for i in range(len(tokens) - 1)
                 if tokens[i][0] == "class" and tokens[i + 1][0] == name)
    i = next(i for i in range(begin, len(tokens)) if tokens[i][0] == "{") + 1
    result = []
    while i < len(tokens) and tokens[i][0] != "}":
        if tokens[i][0] == "(":
            fn = signature(tokens, i)
            if fn:
                key, pos, body = fn
                result.append(lexed.definition(key, pos))
                i = matching(tokens, body, "{", "}") + 1
                continue
            i = matching(tokens, i, "(", ")") + 1
            continue
        if tokens[i][0] == "{":
            i = matching(tokens, i, "{", "}") + 1
            continue
        i += 1
    return result


def qualified_definitions(source, name="MainWindow", filename="<memory>"):
    lexed = Lexed(source, filename)
    tokens = lexed.tokens
    result = []
    for i in range(3, len(tokens)):
        if tokens[i][0] == "(" and tokens[i - 3][0] == name and tokens[i - 2][0] == "::":
            fn = signature(tokens, i)
            if fn:
                result.append(lexed.definition(fn[0], fn[1]))
    return result


def mutually_exclusive(a, b):
    left, right = dict(a.guards), dict(b.guards)
    return any(left[group] != right[group] for group in left.keys() & right.keys())


def duplicate_signatures(definitions):
    seen = defaultdict(list)
    for definition in definitions:
        seen[definition.signature].append(definition)
    # Distinct #if/#elif/#else arms of one original condition do not co-exist.
    return [(key, a, b) for key, group in seen.items()
            for a, b in combinations(group, 2) if not mutually_exclusive(a, b)]


def audit(root):
    root = Path(root)
    test = root / "desktop/tests/WorkspaceFlowTest.cpp"
    workspace = class_definitions(test.read_text(encoding="utf-8"), filename=str(test))
    source = root / "desktop/src"
    methods = []
    for path in sorted(source.iterdir()):
        if path.suffix in (".cpp", ".inc"):
            methods.extend(qualified_definitions(path.read_text(encoding="utf-8"), filename=str(path)))
    header = source / "MainWindow.h"
    methods.extend(class_definitions(header.read_text(encoding="utf-8"), "MainWindow", str(header)))
    for label, definitions in (("WorkspaceFlowTest", workspace), ("MainWindow", methods)):
        duplicates = duplicate_signatures(definitions)
        print(f"{root}: {label}: {len(definitions)} ordinary definitions, {len(duplicates)} duplicate pairs")
        for key, a, b in duplicates:
            print(f"  {key}: {a.file}:{a.line}, {b.file}:{b.line}")
    return workspace, methods


def self_test():
    sample = r'''
class WorkspaceFlowTest {
    static int x() { return 0; }
    static int x() { return 1; }
    int same(int a) { return a; }
    int same(int b) { return b; }
    int overload(int a) { return a; }
    int overload(QString s) { return 0; }
    int cv() const { return 0; }
    int cv() { return 0; }
#if defined(FIRST)
    int conditional() { return 1; }
#else
    int conditional() { return 2; }
#endif
    int lambda() { auto f = []{ return "brace } and fake() {"; }; return 0; }
    int literal() { const char *s = R"one({ static int x() {} })one"; return 0; }
    // static int x() {}
    /* static int x() {} */
};'''
    defs = class_definitions(sample)
    duplicates = duplicate_signatures(defs)
    assert sorted(key[0] for key, a, b in duplicates) == ["same", "x"], duplicates
    assert len(defs) == 12, defs
    print("Bounded lexical duplicate audit self-test passed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", nargs="*")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        self_test()
    failed = False
    for root in args.root:
        left, right = audit(root)
        failed |= bool(duplicate_signatures(left) or duplicate_signatures(right))
    raise SystemExit(int(failed))
