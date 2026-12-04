#!/usr/bin/env python3
"""Check the Kconfig output of a ZMK build for options from our .conf that were ignored.

Zephyr already aborts on assignments to undefined symbols (typos). What it only warns
about is an option we set that ends up with another value because its dependencies
are not met ("was assigned the value 'y' but got the value 'n'"): the option is
silently ignored.

The .conf applies to both halves, so central-only options are expected to be
ignored on the peripheral. Rules:
  - central (left half): any option from our .conf that got another value -> error
  - peripheral: same -> notice only
  - undefined symbol (typo) -> error (whatever the half)
Output uses GitHub annotations pointing at the .conf line.

Usage: check_kconfig.py --log build.log --conf config/lily58.conf --role central|peripheral
"""

import argparse
import os
import re
import sys

ASSIGNED_RE = re.compile(
    r"warning: (\w+) \(defined at .*?\) was assigned the value '(.*?)' but got the value '(.*?)'"
)
UNDEFINED_RE = re.compile(r"attempt to assign the value '(.*?)' to the undefined symbol (\w+)")
DEPRECATED_RE = re.compile(r"warning: Deprecated symbol (\w+)")
CONF_RE = re.compile(r"^\s*CONFIG_(\w+)\s*=")


def conf_symbols(path):
    out = {}
    with open(path, encoding="utf-8") as f:
        for n, line in enumerate(f, 1):
            m = CONF_RE.match(line)
            if m:
                out[m.group(1)] = n
    return out


def warning_blocks(log):
    """Kconfig warnings are wrapped over several lines and separated by blank lines."""
    block = []
    for line in log.splitlines():
        if line.strip():
            block.append(line.strip())
        elif block:
            yield " ".join(block)
            block = []
    if block:
        yield " ".join(block)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--log", required=True)
    ap.add_argument("--conf", required=True)
    ap.add_argument("--role", choices=["central", "peripheral"], required=True)
    ap.add_argument("--name", default=None, help="label used in messages")
    args = ap.parse_args()

    name = args.name or args.role
    symbols = conf_symbols(args.conf)
    with open(args.log, encoding="utf-8", errors="replace") as f:
        log = f.read()

    errors, notices = [], []
    seen = set()
    for block in warning_blocks(log):
        if "warning" not in block:
            continue
        m = UNDEFINED_RE.search(block)
        if m:
            value, sym = m.groups()
            if sym not in seen:
                seen.add(sym)
                errors.append((sym, f"CONFIG_{sym} does not exist (typo?)"))
            continue
        m = ASSIGNED_RE.search(block)
        if m:
            sym, wanted, got = m.groups()
            if sym in seen:
                continue
            seen.add(sym)
            deps = re.search(r"unsatisfied dependencies: (.*?)\. See", block)
            why = f" (unsatisfied: {deps.group(1)})" if deps else ""
            msg = f"CONFIG_{sym}={wanted} is ignored on the {name} half, it got '{got}'{why}"
            if sym in symbols and args.role == "central":
                errors.append((sym, msg))
            else:
                notices.append((sym, msg))
            continue
        m = DEPRECATED_RE.search(block)
        if m:
            notices.append((m.group(1), f"deprecated symbol {m.group(1)} is enabled"))

    for sym, msg in errors:
        line = symbols.get(sym)
        loc = f" file={args.conf},line={line}" if line else ""
        print(f"::error{loc}::{msg}")
    for sym, msg in notices:
        line = symbols.get(sym)
        loc = f" file={args.conf},line={line}" if line else ""
        print(f"::notice{loc}::{msg}")

    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as f:
            f.write(f"### Kconfig: {name} half\n\n")
            if not errors and not notices:
                f.write("No ignored option.\n\n")
            for _, msg in errors:
                f.write(f"- ❌ {msg}\n")
            for _, msg in notices:
                f.write(f"- ℹ️ {msg}\n")
            f.write("\n")

    print(f"{name}: {len(errors)} error(s), {len(notices)} notice(s)")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
