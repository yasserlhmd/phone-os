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

path = pathlib.Path(sys.argv[1]) / "pmb" / "parse" / "apkindex.py"
src = path.read_text()
if "phoneos: duplicate keys allowed" in src:
    print("pmbootstrap already patched")
    sys.exit(0)
lines = src.splitlines(keepends=True)
found = None
for node in ast.walk(ast.parse(src)):
    if isinstance(node, ast.Raise) and "specified twice" in ast.get_source_segment(src, node):
        found = node
        break
if found is None:
    # Nothing to patch (a newer pmbootstrap may have fixed it): carry on.
    print(f"no duplicate-key check found in {path}; nothing patched")
    sys.exit(0)
start, end = found.lineno - 1, found.end_lineno
indent = lines[start][: len(lines[start]) - len(lines[start].lstrip())]
print("patching pmbootstrap (duplicate index keys); was:")
print("".join(lines[start:end]), end="")
lines[start:end] = [f"{indent}pass  # phoneos: duplicate keys allowed\n"]
path.write_text("".join(lines))
py_compile.compile(str(path), doraise=True)
