#!/usr/bin/env python3
"""Make pmbootstrap accept a package index block that names a key twice.

Since late December 2026 the Alpine index has a block (ocaml-compiler-libs)
with two "provides" lines, and pmbootstrap 3.12.1 stops with "Key provides
specified twice in block". We use none of those packages, so instead of
stopping we keep going (the later line wins). Remove this once the pinned
pmbootstrap handles it.

Usage: pmb-tolerate-duplicate-keys.py <pmbootstrap checkout>
"""
import ast
import pathlib
import py_compile
import sys


def patch(path):
    """Turn each "specified twice" raise in this file into a no-op."""
    src = path.read_text()
    if "specified twice" not in src or "phoneos: duplicate keys allowed" in src:
        return False
    raises = [
        n
        for n in ast.walk(ast.parse(src))
        if isinstance(n, ast.Raise) and "specified twice" in ast.get_source_segment(src, n)
    ]
    if not raises:
        return False
    lines = src.splitlines(keepends=True)
    for node in sorted(raises, key=lambda n: n.lineno, reverse=True):
        start, end = node.lineno - 1, node.end_lineno
        indent = lines[start][: len(lines[start]) - len(lines[start].lstrip())]
        print(f"patching {path} (duplicate index keys); was:")
        print("".join(lines[start:end]), end="")
        lines[start:end] = [f"{indent}pass  # phoneos: duplicate keys allowed\n"]
    path.write_text("".join(lines))
    py_compile.compile(str(path), doraise=True)
    return True


root = pathlib.Path(sys.argv[1]) / "pmb"
patched = [p for p in sorted(root.rglob("*.py")) if patch(p)]
if not patched:
    # A newer pmbootstrap may have fixed it, or this one is already patched.
    print("pmbootstrap: no duplicate-key check to patch")
