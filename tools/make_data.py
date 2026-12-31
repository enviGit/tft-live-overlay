"""Builds data/game.json from the data file of tft-lite-overlay.

    python tools/make_data.py ../tft-lite-overlay/data/set19.json

What the board has to show for an unlock is written down here by hand, from the
unlock texts. Conditions that no file or screen part tells are left as text.
"""
import json
import sys
from pathlib import Path

# Keys are "name" or, for champions with two versions, "name/trait".
NEEDS = {
    "Alune": {"champions": {"count": 4, "traits": ["Heartsteel", "Prodigy"]}},
    "Evelynn": {"champions": {"count": 3, "traits": ["K/DA", "Renegade"]}},
    "Kayle": {"champions": {"count": 4, "traits": ["Pentakill", "Swiftstriker"]}},
    "Zac": {"champions": {"count": 5, "traits": ["Beach Pop", "Juggernaut"]}},
    "Pyke": {"gold": 85},
    "Aphelios": {"holder": {"names": ["Alune", "Yone"], "stars": 2, "items": 0}},
    "Ashe": {"holder": {"traits": ["Beach Pop"], "stars": 1, "items": 2}},
    "Jinx": {"holder": {"traits": ["Ionic Spark", "Hitmaker"], "stars": 1, "items": 3}},
    "Samira": {"holder": {"traits": ["Classical", "Renegade", "Trickshot"], "stars": 1, "items": 2}},
    "Kobuko": {"holder": {"names": ["Ziggs"], "stars": 2, "items": 1}},
    "Tibbers": {"holder": {"names": ["Annie"], "stars": 2, "items": 1}},
}


def main() -> None:
    source = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
    traits = {t["name"]: t for t in source["traits"]}
    by_name: dict[str, list[dict]] = {}
    for champion in source["champions"]:
        by_name.setdefault(champion["name"], []).append(champion)
    items = {i["name"]: i["id"] for i in source["items"]}

    champions = []
    for c in source["champions"]:
        entry = {"id": c["id"], "name": c["name"], "cost": c["cost"], "traits": c["traits"]}
        if c.get("name_pl") and c["name_pl"] != c["name"]:
            entry["pl"] = c["name_pl"]
        if unlock := c.get("unlock"):
            needs = NEEDS.get(c["name"])
            for need in (needs or {}).values():
                if isinstance(need, dict):
                    for name in need.get("traits", []):
                        assert name in traits, f"{c['name']}: no trait {name}"
                    for name in need.get("names", []):
                        assert name in by_name, f"{c['name']}: no champion {name}"
            old = unlock.get("needs")
            assert old is None or old == needs, f"{c['name']}: {old} is not {needs}"
            entry["unlock"] = {"text": unlock.get("text_pl") or unlock["text"]}
            if "level" in unlock:
                entry["unlock"]["level"] = unlock["level"]
            if needs:
                needs = json.loads(json.dumps(needs))
                holder = needs.get("holder", {})
                if "names" in holder:
                    holder["ids"] = [found["id"] for n in holder.pop("names") for found in by_name[n]]
                entry["unlock"]["needs"] = needs
        champions.append(entry)
    missing = set(NEEDS) - {c["name"] for c in champions if "unlock" in c}
    assert not missing, f"no such locked champions: {missing}"

    def champion_id(name: str, comp: dict) -> str:
        found = by_name[name]
        # Two versions of one champion: the one that shares a trait with the comp.
        found = sorted(found, key=lambda c: -len(set(c["traits"]) & set(comp["traits"])))
        return found[0]["id"]

    comps = []
    for comp in source["comps"]:
        comps.append({
            "name": comp["name"],
            "tier": comp.get("tier"),
            "tempo": comp.get("tempo"),
            "board": [
                {
                    "id": champion_id(u["name"], comp),
                    "row": u["row"],
                    "col": u["col"],
                    "stars": u.get("stars"),
                    "items": [items[i] for i in u.get("items", [])],
                }
                for u in comp["board"]
            ],
        })
    shop = source["shop"]
    out = {
        "set": source["set"],
        "version": source["data_version"],
        "champions": champions,
        "traits": {
            name: {"pl": t.get("name_pl") or name, "steps": t.get("thresholds", [])}
            for name, t in traits.items()
        },
        "items": {i["id"]: i.get("name_pl") or i["name"] for i in source["items"]},
        "comps": comps,
        "tempo": {
            plan["id"]: [[s["round"], s["level"]] for s in plan["lines"][0]["steps"]]
            for plan in source["tempo"]
        },
        "xp": shop["xp"],
        "copies": shop["copies"],
    }
    target = Path(__file__).parent.parent / "data" / "game.json"
    text = json.dumps(out, ensure_ascii=False, separators=(",", ":"))
    # One champion, item list or comp per line keeps the diffs readable.
    text = text.replace('},{"id":"DA_', '},\n{"id":"DA_').replace('},{"name"', '},\n{"name"')
    target.write_text(text + "\n", encoding="utf-8", newline="\n")
    print(f"{target}: {len(champions)} champions, {len(comps)} comps, {len(text) // 1024} KB")


main()
