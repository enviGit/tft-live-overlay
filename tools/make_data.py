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

# Hands of Twisted Fate: name, what has to be in the shop.
HANDS = {
    "pair": ("Mniej niż 3 o tym samym koszcie", "Twisted Fate na 3* daje 100 golda"),
    "three": ("3 o tym samym koszcie", "Np. trzy różne postacie za 4 golda"),
    "four": ("4 o tym samym koszcie", "Nie muszą być tą samą postacią"),
    "five": ("5 o tym samym koszcie", "Cały sklep, pierwszy raz w grze"),
    "five_again": ("5 o tym samym koszcie, kolejny raz", "Każdy następny raz w tej grze"),
    "fire": ("Fire Started", "Evelynn, Ahri, Kai'Sa i Akali z K/DA naraz"),
    "royal": ("Royal Flush", "5 różnych z: Ashe, Viego, Qiyana, Wukong, Elise, Baron Nashor, Swain, Mel"),
    "sevens": ("Lucky 7s", "3 obok siebie z: Baron Nashor, Sona, Smeech, Rakan (mogą się powtarzać)"),
    "jhins": ("FOUR!", "Dokładnie 4 Jhinów"),
    "graves": ("Partner in Crime", "Co najmniej 4 Gravesów"),
    "SilverOrb_Stage12": ("Srebrna, etapy 1-2", ""),
    "SilverOrb_Stage3+": ("Srebrna, od etapu 3", ""),
    "BlueOrb_Stage123": ("Niebieska, etapy 1-3", ""),
    "BlueOrb_Stage4+": ("Niebieska, od etapu 4", ""),
    "GoldOrb_Stage23": ("Złota, etapy 2-3", ""),
    "GoldOrb_Stage4+": ("Złota, od etapu 4", ""),
    "egg": ("Po 11 rundach", ""),
    "chaos": ("Call To Chaos", "Jedna z tych nagród. Gra nie podaje szans."),
    "expedition": ("Expedition", "Po oddaniu postaci wartych 33 golda"),
    "warpath": ("Warpath", "Po zadaniu 80 obrażeń graczom"),
}
# Champions that make the special hands.
CARDS = {
    "royal": ["Ashe", "Viego", "Qiyana", "Wukong", "Elise", "Baron Nashor", "Swain", "Mel"],
    "sevens": ["Baron Nashor", "Sona", "Smeech", "Rakan"],
    "fire": ["Evelynn", "Ahri", "Kai'Sa", "Akali"],
    "jhins": ["Jhin"],
    "graves": ["Graves"],
}
# Title, what is counted, how it works.
SHEETS = {
    "orbs": ("Kule z łupem", "", "Z kuli losuje się jedna nagroda."),
    "twistedFate": ("Układy Twisted Fate", "", "Na początku walki liczy się 5 postaci w sklepie, o ile sklep odświeżył się w tej rundzie. Nie trzeba ich kupować."),
    "trueDamage": ("True Damage", "Bling", "Co 4 rundy możesz wypłacić. Z progu losuje się jedna nagroda, szanse są równe."),
    "hyperpop": ("Hyperpop", "Hype", "Każdy próg daje swoją nagrodę. Postać lub emblemat bywa losowy."),
    "eightBit": ("Miss Fortune", "punktów", "Każdy rekord płaci raz, od razu całą nagrodę."),
    "seraphine": ("Seraphine", "postaci na 3*", "Nagrody za ulepszanie postaci na 3*, gdy Seraphine jest w drużynie."),
    "goldenEgg": ("Złote jajo", "", "Każda wygrana walka przyspiesza wyklucie o dodatkową rundę."),
    "augments": ("Augmenty z ukrytą nagrodą", "", ""),
}
SECRETS = [
    "# Trzy korony", "Załóż koronę, pelerynę i tarczę na jedną postać. Złoto leci bez końca, dopóki ta postać żyje, także poza walką.",
    "# Iskra w iskrze", "Miej aktywne 10 Ionic Spark i zbuduj item Ionic Spark na każdej z tych postaci. Prezenty od fanów lecą wtedy co sekundę zamiast co 4 sekundy.",
    "# Rękawice rosną z etapem", "Najlepsza pula itemów z rękawic złodzieja: 0% do etapu 3, 10% w etapie 4, 40% w etapie 5 i 60% w etapie 6.",
    "# Odblokowany, ale niekupiony", "Odblokowana postać, której nie masz ani jednej kopii, pojawia się w sklepie coraz rzadziej, nawet do 20% zwykłej szansy. Kup jedną, jeśli chcesz ją zbierać.",
    "# Orkiestra Barona", "Instrumenty Barona Nashora mają własną pulę: bęben 30 sztuk, akordeon 25, wiolonczela 18, trąbka 10, Riff Herald 9.",
]
KINDS = {
    "champion": "losowa postać", "reroll": "darmowy reroll", "component": "losowy komponent",
    "item": "losowy gotowy item", "emblem": "losowy emblemat", "spatula_or_pan": "łyżka lub patelnia",
    "artifact": "losowy artefakt", "radiant": "losowy radiant",
    "tactician": "losowa korona, tarcza lub peleryna", "component_anvil": "kowadło komponentów",
    "item_anvil": "kowadło gotowych itemów", "all_radiant": "wszystkie itemy zmieniają się w radianty",
    "artifact_anvil": "kowadło artefaktów",
}


def loot(drop: dict, names: dict[str, str]) -> str:
    count = drop["count"]
    times = f"{count}x " if count > 1 else ""
    if drop.get("id"):
        return times + names[drop["id"]]
    kind = drop["kind"]
    if kind == "gold":
        return f"{count} zł"
    if kind == "xp":
        return f"{count} XP"
    if kind == "champion" and drop.get("cost"):
        return f"{times}losowa postać za {drop['cost']}"
    # Some rewards are named instead of having an id.
    return times + KINDS.get(kind, kind)


def rewards(step: dict, names: dict[str, str]) -> list[str]:
    lines = []
    for option in step["options"]:
        text = " + ".join(loot(drop, names) for drop in option["loot"])
        chance = option["chance"]
        lines.append(text if chance == 0 or chance >= 1 else f"{chance * 100:.0f}%: {text}")
    return lines


def sheets(source: dict, names: dict[str, str]) -> list[dict]:
    found = []
    for payout in source["payouts"] + source["rewards"]:
        title, counter, note = SHEETS[payout["key"]]
        lines = [note] if note else []
        for step in payout["steps"]:
            if hand := step.get("hand"):
                name, needed = HANDS[hand]
                lines.append(f"# {name}")
                if needed:
                    lines.append(needed)
            else:
                lines.append(f"# {step['from']:,} {counter}".replace(",", " "))
            lines += rewards(step, names)
        found.append({"title": title, "lines": lines})
    found.sort(key=lambda sheet: [SHEETS[key][0] for key in SHEETS].index(sheet["title"]))
    shop = source["shop"]
    pool = ["Wspólna pula dla wszystkich graczy. Na 2* potrzeba 3 kopii, na 3* dziewięciu.", "# Kopie każdej postaci"]
    pool += [f"Koszt {cost}: {copies}" for cost, copies in enumerate(shop["copies"], 1)]
    pool.append("# Szanse w sklepie, koszt 1 / 2 / 3 / 4 / 5")
    for level, odds in enumerate(shop["odds"], 1):
        pool.append(f"Poziom {level}: " + " / ".join(f"{part * 100:.0f}" for part in odds))
    pool.append("Na poziom 11 prowadzi tylko zwój za 4 postacie Gu Feng.")
    found.append({"title": "Pula postaci i szanse", "lines": pool})
    found.append({"title": "Sekrety i triki", "lines": SECRETS})
    return found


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
        if c.get("planner"):
            entry["planner"] = c["planner"]
        entry["good"] = [items[name] for name in c.get("good_items", []) if name in items]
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
        if carry := comp.get("carry"):
            carry = champion_id(carry, comp)
        comps.append({
            "carry": carry,
            "early": [
                {"id": champion_id(u["name"], comp), "items": [items[i] for i in u.get("items", [])]}
                for u in comp.get("early", [])
            ],
            "carousel": [items[i] for i in comp.get("carousel", [])],
            "augments": comp.get("augments", []),
            "good_augments": comp.get("good_augments", []),
            "tips": [note.get("pl") or note["en"] for note in comp.get("notes", [])],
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
    names = {i["id"]: i.get("name_pl") or i["name"] for i in source["items"]}
    names |= {c["id"]: c.get("pl", c["name"]) for c in champions}
    # Some rewards are known by ids that the item list does not have.
    names.setdefault("TFT_Consumable_ChampionDuplicator_I", "Mały powielacz postaci")
    hands = next(p for p in source["payouts"] if p["key"] == "twistedFate")["steps"]
    out = {
        "set": source["set"],
        "version": source["data_version"],
        "champions": champions,
        "traits": {
            name: {"pl": t.get("name_pl") or name, "steps": t.get("thresholds", [])}
            for name, t in traits.items()
        },
        "items": {i["id"]: i.get("name_pl") or i["name"] for i in source["items"]},
        "recipes": {i["id"]: i["recipe"] for i in source["items"] if i.get("recipe")},
        "augments": [
            {
                "id": a["id"],
                "name": a["name"],
                **({"pl": a["name_pl"]} if a.get("name_pl") and a["name_pl"] != a["name"] else {}),
                **({"aliases": a["aliases"]} if a.get("aliases") else {}),
            }
            for a in source["augments"]
        ],
        "fate": {
            "dealer": by_name["Twisted Fate"][0]["id"],
            "cards": {
                key: [c["id"] for n in names_of for c in by_name[n] if n != "Akali" or "K/DA" in c["traits"]]
                for key, names_of in CARDS.items()
            },
            "hands": {s["hand"]: [HANDS[s["hand"]][0], ", ".join(rewards(s, names))] for s in hands},
        },
        "sheets": sheets(source, names),
        "comps": comps,
        "tempo": {
            plan["id"]: [[s["round"], s["level"]] for s in plan["lines"][0]["steps"]]
            for plan in source["tempo"]
        },
        "plans": {
            plan["id"]: [line.get("pl") or line["en"] for line in plan["roll"] + plan["reset"]]
            for plan in source["tempo"]
        },
        "odds": shop["odds"],
        "xp": shop["xp"],
        "copies": shop["copies"],
    }
    target = Path(__file__).parent.parent / "data" / "game.json"
    text = json.dumps(out, ensure_ascii=False, separators=(",", ":"))
    # One champion, item list or comp per line keeps the diffs readable.
    for start in ('{"id":"DA_', '{"name"', '{"title"', '{"carry"'):
        text = text.replace("}," + start, "},\n" + start)
    target.write_text(text + "\n", encoding="utf-8", newline="\n")
    print(f"{target}: {len(champions)} champions, {len(comps)} comps, {len(text) // 1024} KB")


main()
