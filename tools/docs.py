#!/usr/bin/env python3
"""Checks that every page exists in English and in Chinese, that both say the same in the same
places, that every link leads somewhere, and that every number in the code says where it comes from, see `origins.py`.
Run it in the root: python3 tools/docs.py"""

import pathlib
import re
import sys

import origins

ROOT = pathlib.Path(__file__).resolve().parent.parent
HAN = re.compile(r"[\u4e00-\u9fff]")


def code_blocks(text):
    return re.findall(r"```.*?```", text, re.S)


def prose(text):
    text = re.sub(r"```.*?```", "", text, flags=re.S)
    return re.sub(r"`[^`\n]*`", "", text)


def shape(text):
    plain = prose(text)
    return {
        "anchors": re.findall(r'<a id="([^"]+)">', plain),
        "headings": [len(marks) for marks in re.findall(r"^(#+) ", plain, re.M)],
        "rows of tables": len(re.findall(r"^\|", plain, re.M)),
        "blocks of code": len(code_blocks(text)),
        "marks": ["[ ]" if mark else "" for mark in re.findall(r"^(?:- |\| )(\[ \] )?", plain, re.M)],
    }


def pages():
    """Yields a name with the English and the Chinese file. One of them may be missing."""
    for name in ("README", "CONTRIBUTING", "SECURITY"):
        yield name, ROOT / f"{name}.md", ROOT / f"{name}.zh-CN.md"
    english, chinese = ROOT / "docs", ROOT / "docs" / "zh-CN"
    for name in sorted({p.name for d in (english, chinese) for p in d.glob("*.md")}):
        yield name, english / name, chinese / name


def compare(name, english, chinese):
    for path in (english, chinese):
        if not path.exists():
            yield f"{path.relative_to(ROOT)} is missing"
            return
    texts = [path.read_text(encoding="utf-8") for path in (english, chinese)]
    first, second = map(shape, texts)
    for what in first:
        if first[what] != second[what]:
            yield f"{name}: {what} differ: {first[what]} in English, {second[what]} in Chinese"
    if any("[x]" in prose(text) for text in texts):
        yield f"{name}: what works needs no mark, take the [x] away"
    without_links = re.sub(r"\[[^\]]*\]\([^)]*\)", "", prose(texts[0]))
    if len(HAN.findall(without_links)) > 20:
        yield f"{english.relative_to(ROOT)} holds Chinese text"
    if len(HAN.findall(prose(texts[1]))) < 100:
        yield f"{chinese.relative_to(ROOT)} is not translated"


def links(path):
    for target in re.findall(r"\]\(([^)\s]+)\)", prose(path.read_text(encoding="utf-8"))):
        if re.match(r"[a-z]+:", target):
            continue
        place, _, anchor = target.partition("#")
        found = (path.parent / place).resolve() if place else path
        if not found.exists():
            yield f"{path.relative_to(ROOT)}: {target} leads nowhere"
        elif anchor and found.suffix == ".md":
            if f'<a id="{anchor}">' not in found.read_text(encoding="utf-8"):
                yield f"{path.relative_to(ROOT)}: {target} has no such anchor"


def reached():
    """Every page has to be linked from the README in its language."""
    for readme, folder in (("README.md", "docs"), ("README.zh-CN.md", "docs/zh-CN")):
        text = (ROOT / readme).read_text(encoding="utf-8")
        for path in sorted((ROOT / folder).glob("*.md")):
            if f"({folder}/{path.name}" not in text:
                yield f"{readme} does not mention {folder}/{path.name}"


def main():
    faults = []
    for name, english, chinese in pages():
        faults += compare(name, english, chinese)
        faults += [fault for path in (english, chinese) if path.exists() for fault in links(path)]
    faults += reached()
    faults += sorted(origins.problems())
    print("\n".join(faults) or "every page is there in both languages, every link works, and every number has an origin")
    return bool(faults)


if __name__ == "__main__":
    sys.exit(main())
