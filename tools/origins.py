#!/usr/bin/env python3
"""Says where the numbers in the code come from, and finds those of which nobody has said it.

    python3 tools/origins.py           checks that each number has an origin
    python3 tools/origins.py --write   takes over numbers that have changed, and adds new ones with the origin `?`
    python3 tools/origins.py --open    lists those that nobody has compared with the original

It looks at the constants, the functions and the parameters of the crates that decide how the game goes. `origins.tsv`
beside it has a line for each of them: the file, the name, the origin and the numbers. These are the origins:

    file <name>            a file of the game, of its module system or of that of WSE2
    program <page#part>    the description of the program of the original, see docs/provenance.md
    said <page#part>       the same, but no example from the original has checked it yet
    public <name>          source that its authors have published
    own <why>              the original has nothing like it: a limit, a search, a unit, a look ...
    open <page#part>       nobody has compared it yet. The rule stands there, or `missing` if nobody knows it

Nothing needs a line if its comment names the file of the game, if its name begins with `MOST_`, as limits do, if it is a
tolerance such as 1e-6, or if a function has nothing but units such as 100 and 255 in it. The first line of the file says how many may be open. It only ever gets lower."""

import pathlib
import re
import sys
import zlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
LIST = ROOT / "tools" / "origins.tsv"
CRATES = ("mission", "script", "play", "terrain", "screens", "stage")
ORIGINS = ("file", "program", "said", "public", "own", "open")
PARAMETER = "parameter"
# What the page of the parameters says of those that are not compared yet.
NOT_COMPARED = ("not compared with the original yet", "measured, its rule is still missing")

NUMBER = re.compile(
    r"(?<![\w.'])(0x[0-9a-fA-F_]+|\d[\d_]*\.\d[\d_]*(?:e-?\d+)?|\d[\d_]*\.(?![\w.])|\d[\d_]*e-?\d+|\d[\d_]*)"
    r"(?:_?(?:f32|f64|[iu](?:8|16|32|64|size)))?(?!\w)"
)
ITEM = re.compile(
    r"^[ \t]*(?:pub(?:\([a-z ]+\))? )?"
    r"(?:(?:const|static) (?:mut )?([A-Z_][A-Z_0-9]*)\s*:|(?:const |async |unsafe |extern \"[^\"]*\" )*fn (\w+))",
    re.M,
)
OPERATION = re.compile(r'\(\s*"(\w+)",')
GAME_FILE = re.compile(r"(?:header|module|ID|process)_\w+\.py|\w+\.(?:txt|ini|brf|fx|fxh|xml|sco|csv)\b")
# Numbers that say nothing by themselves: small counts, halves, and whole units of something.
PLAIN = {"0", "1", "2", "3", "4", "0.0", "1.0", "2.0", "0.5"}
UNITS = {"8", "16", "24", "32", "64", "60.0", "100", "100.0", "180.0", "255", "255.0", "360", "360.0", "1000", "1000.0"}
UNITS |= {"3600.0", "10_000.0", "100_000", "1e6"}
# Before these stands a place in a list, and not a number of its own.
BEFORE = ("[", "..", "..=", "<<", ">>", "take(", "get(", "get_mut(", "skip(", "nth(", "with_capacity(", "m.get(v,")
AFTER = ("]", "..", "<<")
# Lists of more numbers than this are kept as a sum.
MOST = 12


def blanked(text):
    """The same text with blanks in place of comments, texts and characters. Every sign stays where it is."""
    out, at = [], 0
    blank = lambda part: re.sub(r"[^\n]", " ", part)
    while at < len(text):
        rest = text[at : at + 300]
        raw = re.match(r'r(#*)"', rest) if not text[at - 1 : at].isidentifier() else None
        sign = re.match(r"'(\\.[^']*|[^'\\])'", rest)
        if rest.startswith("//"):
            end = text.find("\n", at)
        elif rest.startswith("/*"):
            end = text.find("*/", at) + 2
        elif raw:
            end = text.find('"' + raw[1], at + raw.end()) + 1 + len(raw[1])
        elif rest[0] == '"':
            end = at + 1
            while text[end : end + 1] not in ('"', ""):
                end += 2 if text[end] == "\\" else 1
            end += 1
        elif sign:
            end = at + sign.end()
        else:
            out.append(rest[0])
            at += 1
            continue
        end = end if end > at else len(text)
        out.append(blank(text[at:end]))
        at = end
    return "".join(out)


def closed(code, at):
    """Where the bracket closes that opens here."""
    pairs, depth = {"(": ")", "{": "}", "[": "]"}, 0
    opens, closes = code[at], pairs[code[at]]
    for end in range(at, len(code)):
        depth += (code[end] == opens) - (code[end] == closes)
        if depth == 0:
            return end
    return len(code)


def spans(code):
    """Name, beginning, and beginning and end of what is in it, for each constant and function."""
    for item in ITEM.finditer(code):
        if item[1]:
            depth, end = 0, item.end()
            while end < len(code) and (depth or code[end] != ";"):
                depth += (code[end] in "([{") - (code[end] in ")]}")
                end += 1
            begins = code.find("=", item.end(), end)
            yield item[1], item.start(), max(begins, item.end()), end, True
            continue
        takes = code.find("(", item.end())
        given = closed(code, takes)
        begins, ends = code.find("{", given), code.find(";", given)
        if begins < 0 or (given < ends < begins and "[" not in code[given:ends]):
            continue
        yield item[2], item.start(), begins, closed(code, begins), False


def numbers(code, is_list):
    """Those that somebody has chosen. In a list of constants, every one counts."""
    for found in NUMBER.finditer(code):
        number, before, after = found[1], code[: found.start()].rstrip(" "), code[found.end() :].lstrip(" ")
        # A short one picks out some bits, and so does one that is all F. Longer ones are colours or make chance.
        is_mask = number.startswith("0x") and (len(number.replace("_", "")) < 8 or not number.strip("0x7fF_"))
        if is_list or not (number in PLAIN or is_mask or before.endswith(BEFORE) or after.startswith(AFTER)):
            yield number


def comment(text):
    """The comment and the attributes right before something."""
    lines = []
    for line in reversed(text.split("\n")[:-1]):
        if not line.strip().startswith(("//", "#[")):
            break
        lines.insert(0, line.strip())
    return " ".join(lines)


def says_itself(name, found, words, is_constant):
    """Whether nobody has to say where this comes from."""
    units = set() if is_constant else UNITS
    tells_nothing = all("e-" in number or number in units for number in found)
    return tells_nothing or name.startswith("MOST") or bool(GAME_FILE.search(words))


def items():
    """File, name and numbers of everything that needs an origin."""
    for crate in CRATES:
        for path in sorted((ROOT / "crates" / crate / "src").rglob("*.rs")):
            text = path.read_text(encoding="utf-8")
            code = blanked(text)
            for tests in re.finditer(r"#\[cfg\(test\)\]\s*(?:pub )?mod \w+ \{", code):
                end = closed(code, tests.end() - 1)
                code = code[: tests.start()] + re.sub(r"[^\n]", " ", code[tests.start() : end]) + code[end:]
            short = str(path.relative_to(ROOT / "crates")).replace("\\", "/").replace("/src/", "/")
            yield from of_file(short, text, code)


def of_file(short, text, code):
    known = list(spans(code))
    for name, start, begins, ends, is_constant in known:
        words = comment(text[:start])
        if "#[test]" in words or "#[cfg(test)]" in words or "Parameter::" in code[begins:ends]:
            continue
        body = list(code[begins:ends])
        for _, other, _, last, _ in known:
            if start < other and begins <= other and last <= ends:
                body[other - begins : last - begins] = " " * (last - other)
        body = "".join(body)
        parts = [(name, body, is_constant)]
        if is_constant and re.search(r"\|m, ?(?:v|_)\b", body):
            heads = list(OPERATION.finditer(text[begins:ends]))
            lasts = [head.start() for head in heads[1:]] + [len(body)]
            parts = [(f"{name}/{head[1]}", body[head.end() : last], False) for head, last in zip(heads, lasts)]
        for part, inside, is_list in parts:
            found = list(numbers(inside, is_list))
            if found and not says_itself(part, found, words, is_list):
                yield short, part, found


def parameters():
    """The parameters that the page lists as not compared yet."""
    page = (ROOT / "docs" / "parameters.md").read_text(encoding="utf-8")
    for line in page.split("\n"):
        cells = [cell.strip() for cell in line.split("|")]
        if len(cells) > 5 and cells[4] in NOT_COMPARED:
            yield PARAMETER, cells[1].strip("`"), [cells[2]]


def told(found):
    """Numbers as the list has them."""
    if len(found) <= MOST:
        return " ".join(found)
    return f"{len(found)} numbers, {zlib.crc32(' '.join(found).encode()):08x}"


def gathered():
    """Everything that needs an origin now. Several things of one name in a file are one."""
    all_found = {}
    for path, name, found in [*items(), *parameters()]:
        all_found.setdefault((path, name), []).extend(found)
    return {key: told(found) for key, found in all_found.items()}


def read():
    """How many may be open, and the list."""
    first, *lines = LIST.read_text(encoding="utf-8").rstrip("\n").split("\n")
    # Some editors take away the tab behind which nothing stands.
    rows = [[*line.split("\t"), ""][:4] for line in lines]
    return int(first.split()[0]), {(path, name): (origin, has) for path, name, origin, has in rows}


def write(known, most):
    found = gathered()
    rows = {key: (known.get(key, ("?", ""))[0], has) for key, has in found.items()}
    count = sum(origin.startswith("open") for origin, _ in rows.values())
    # Nobody has to look at the numbers of what is not in the original.
    rows = {key: (origin, "" if origin.startswith("own") else has) for key, (origin, has) in rows.items()}
    lines = ["\t".join([*key, *rows[key]]) for key in sorted(rows)]
    LIST.write_text(f"{min(most, count)} may be open\n" + "\n".join(lines) + "\n", encoding="utf-8")


def problems():
    most, known = read()
    found = gathered()
    for key, has in found.items():
        place = f"{key[0]}: {key[1]}"
        origin, had = known.get(key, ("?", ""))
        if origin.split(" ")[0] not in ORIGINS or " " not in origin:
            yield f"{place} has the numbers {has}, and nobody has said where they come from. See tools/origins.py"
        elif had != has and not origin.startswith("own"):
            yield f"{place} had {had} and has {has} now. Is that from `{origin}`? Then run tools/origins.py --write"
    for path, name in known.keys() - found.keys():
        yield f"{path}: {name} is gone. Run tools/origins.py --write"
    count = sum(origin.startswith("open") for origin, _ in known.values())
    if count != most:
        yield f"{count} numbers are not compared with the original, and the list says {most}. It only gets shorter"


def main():
    if "--write" in sys.argv:
        most, known = read()
        write(known, most)
    elif "--open" in sys.argv:
        for (path, name), (origin, has) in read()[1].items():
            if origin.startswith("open"):
                print(path, name, origin.split(" ", 1)[1], has, sep="\t")
        return
    found = sorted(problems())
    print("\n".join(found) or "every number has an origin")
    sys.exit(bool(found))


if __name__ == "__main__":
    main()
