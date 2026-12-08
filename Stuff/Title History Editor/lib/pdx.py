"""A small Paradox-script parser.

parse(text) returns a list of Node(key, op, value, line). value is a str for scalars or a list of Nodes for blocks.
Bare values inside a block (e.g. `flags = { a b c }`) become Node(None, None, 'a', line).
Colour blocks written as `rgb { 1 2 3 }` / `hsv { ... }` become value = Node list with key '__color__' = 'rgb'.
"""
import re
from bisect import bisect_right

_TOKEN = re.compile(r'#[^\n]*|"(?:[^"\\]|\\.)*"|[<>!?]=|[=<>{}]|[^\s{}=<>!?#"]+|[!?]')
OPS = {'=', '<', '>', '<=', '>=', '!=', '?='}


class Node:
    __slots__ = ('key', 'op', 'value', 'line')

    def __init__(self, key, op, value, line):
        self.key, self.op, self.value, self.line = key, op, value, line

    @property
    def is_block(self):
        return isinstance(self.value, list)

    def __repr__(self):
        v = f'[{len(self.value)}]' if self.is_block else self.value
        return f'Node({self.key!r} {self.op} {v} @{self.line})'


def tokenize(text):
    nl = [m.start() for m in re.finditer('\n', text)]
    out = []
    for m in _TOKEN.finditer(text):
        t = m.group(0)
        if t[0] == '#':
            continue
        out.append((t, bisect_right(nl, m.start()) + 1))
    return out


def parse(text, errors=None):
    """errors: optional list; brace problems are appended as (line, message) (2026-11-24). The parse itself stays
    tolerant, as the game is: a stray `}` at top level is skipped, an unclosed block runs to the end of the file."""
    if text.startswith('﻿'):
        text = text[1:]
    toks = tokenize(text)
    pos = 0
    n = len(toks)

    def unq(t):
        return t[1:-1] if len(t) >= 2 and t[0] == '"' and t[-1] == '"' else t

    def block(opener=None):
        """opener: (line, key) of the block being read, None at top level."""
        nonlocal pos
        items = []
        while pos < n:
            t, line = toks[pos]
            if t == '}':
                pos += 1
                if opener is None and errors is not None:
                    errors.append((line, "stray '}' at top level"))
                return items
            if t == '{':  # anonymous block inside a block
                pos += 1
                items.append(Node(None, None, block((line, '{')), line))
                continue
            if pos + 1 < n and toks[pos + 1][0] in OPS:
                key = unq(t)
                op = toks[pos + 1][0]
                pos += 2
                if pos >= n:
                    if errors is not None:
                        errors.append((line, f"'{key} {op}' with no value at the end of the file"))
                    break
                v, vline = toks[pos]
                if v == '{':
                    pos += 1
                    items.append(Node(key, op, block((line, key)), line))
                else:
                    pos += 1
                    val = unq(v)
                    if val in ('rgb', 'hsv', 'hsv360') and pos < n and toks[pos][0] == '{':
                        pos += 1
                        inner = block((vline, key))
                        inner.insert(0, Node('__color__', '=', val, vline))
                        items.append(Node(key, op, inner, line))
                    else:
                        items.append(Node(key, op, val, line))
            else:
                items.append(Node(None, None, unq(t), line))
                pos += 1
        if opener is not None and errors is not None:
            errors.append((opener[0], f"'{opener[1]} = {{' is never closed"))
        return items

    result = []
    while pos < n:
        result.extend(block())  # tolerate stray closing braces at top level
    return result


def first(nodes, key):
    for x in nodes:
        if x.key == key:
            return x
    return None


def values(nodes):
    """Bare values in a block (e.g. a colour or a flag list)."""
    return [x.value for x in nodes if x.key is None and not x.is_block]


DATE = re.compile(r'^(-?\d+)\.(\d+)\.(\d+)$')


def as_date(s):
    m = DATE.match(s or '')
    return tuple(int(g) for g in m.groups()) if m else None


def date_str(d):
    return f'{d[0]}.{d[1]}.{d[2]}'


def read(path):
    with open(path, encoding='utf-8-sig', errors='replace') as f:
        return f.read()
