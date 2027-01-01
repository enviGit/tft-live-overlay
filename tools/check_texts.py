"""Checks the files in data/lang: every text of the program has to be there, with
the same values in braces. Texts of the data change with the game and may be
missing. They are shown in English then, and only their number is told.

    python tools/check_texts.py            lists what is wrong
    python tools/check_texts.py --all      writes all texts as JSON
"""
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).parent.parent
CALL = re.compile(r'(?<![\w!.])(?:tr|fill)\(\s*"((?:[^"\\]|\\.)*)"', re.S)


def plain(literal: str) -> str:
    """The text that a string in the code stands for."""
    literal = re.sub(r"\\\n\s*", "", literal)
    literal = re.sub(r"\\u\{(\w+)\}", lambda m: chr(int(m[1], 16)), literal)
    return literal.replace("\\n", "\n").replace('\\"', '"').replace("\\\\", "\\")


def unique(found: list[str]) -> list[str]:
    return list(dict.fromkeys(text for text in found if text))


def of_program() -> list[str]:
    found = []
    for path in sorted((ROOT / "src").rglob("*.rs")):
        code = path.read_text(encoding="utf-8").split("#[cfg(test)]\nmod tests")[0]
        found += [plain(literal) for literal in CALL.findall(code)]
    return unique(found)


def of_data() -> list[str]:
    data = json.loads((ROOT / "data" / "game.json").read_text(encoding="utf-8"))
    found = [c["unlock"]["text"] for c in data["champions"] if "unlock" in c]
    for one in data["encounters"]:
        found += [one["name"], one["about"]]
    for hand in data["fate"]["hands"].values():
        found += hand
    for sheet in data["sheets"]:
        found += [sheet["title"], sheet["short"], *sheet["lines"]]
    found += [line for comp in data["comps"] for line in comp["tips"]]
    found += [line for lines in data["plans"].values() for line in lines]
    return unique(found)


def main() -> None:
    wanted, extra = of_program(), of_data()
    if "--all" in sys.argv:
        print(json.dumps(unique(wanted + extra), ensure_ascii=False, indent=1))
        return
    braces = re.compile(r"\{\w+\}")
    problems = 0
    for path in sorted((ROOT / "data" / "lang").glob("*.json")):
        known = json.loads(path.read_text(encoding="utf-8"))["texts"]
        missing = [text for text in wanted if text not in known]
        wrong = [text for text in known if set(braces.findall(text)) != set(braces.findall(known[text]))]
        unused = [text for text in known if text not in wanted and text not in extra]
        print(f"{path.stem}: {sum(text not in known for text in extra)} texts of the data are in English")
        for what, found in (("missing", missing), ("other values", wrong), ("not used", unused)):
            problems += len(found)
            for text in found:
                print(f"{path.stem}: {what}: {text!r}")
    sys.exit(problems > 0)


main()
