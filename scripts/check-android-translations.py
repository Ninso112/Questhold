#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Questhold contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""Check that every Android string in values/ exists in each translation.

Usage: check-android-translations.py <android-project-dir>

For each module's src/main/res/values/strings.xml the script compares every
values-<lang>/strings.xml next to it:
  * all translatable <string>, <plurals> and <string-array> keys must exist,
  * placeholders (%s, %1$d, ...) must match per string / plural item,
  * every <plurals> must define the "other" quantity.
Exits non-zero and lists all problems if anything is missing.
"""

import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

PLACEHOLDER = re.compile(r"%(?:\d+\$)?[-#+ 0,(]*\d*(?:\.\d+)?[a-zA-Z]")


def placeholders(text: str) -> list[str]:
    return sorted(PLACEHOLDER.findall((text or "").replace("%%", "")))


def load(path: Path) -> dict[str, tuple[str, dict[str, str]]]:
    """Map key -> (tag, {variant: text}); variant is "" for strings, the quantity for plurals."""
    result = {}
    for el in ET.parse(path).getroot():
        if el.get("translatable") == "false":
            continue
        name = el.get("name")
        if el.tag == "string":
            result[name] = (el.tag, {"": "".join(el.itertext())})
        elif el.tag == "plurals":
            result[name] = (el.tag, {i.get("quantity"): "".join(i.itertext()) for i in el})
        elif el.tag == "string-array":
            result[name] = (el.tag, {str(n): "".join(i.itertext()) for n, i in enumerate(el)})
    return result


def check(project: Path) -> list[str]:
    problems = []
    for base_file in sorted(project.glob("**/src/main/res/values/strings.xml")):
        base = load(base_file)
        for tr_file in sorted(base_file.parent.parent.glob("values-*/strings.xml")):
            tr = load(tr_file)
            rel = tr_file.relative_to(project)
            for key, (tag, variants) in base.items():
                if key not in tr:
                    problems.append(f"{rel}: missing '{key}'")
                    continue
                tr_variants = tr[key][1]
                if tag == "plurals":
                    if "other" not in tr_variants:
                        problems.append(f"{rel}: plurals '{key}' lacks quantity 'other'")
                    expected = placeholders(variants.get("other", ""))
                    for qty, text in tr_variants.items():
                        # "one" may drop the number ("an hour"), so it is not compared.
                        if qty != "one" and placeholders(text) != expected:
                            problems.append(f"{rel}: '{key}' [{qty}] placeholders differ")
                else:
                    for variant, text in variants.items():
                        if placeholders(tr_variants.get(variant, "")) != placeholders(text):
                            problems.append(f"{rel}: '{key}' placeholders differ")
    return problems


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__)
        return 2
    project = Path(sys.argv[1])
    if not any(project.glob("**/src/main/res/values/strings.xml")):
        print(f"No values/strings.xml found below {project}")
        return 1
    problems = check(project)
    for p in problems:
        print(p)
    print("Translations OK." if not problems else f"{len(problems)} translation problem(s).")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
