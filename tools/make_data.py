"""Builds data/game.json from the data file of tft-lite-overlay, and puts names
and composed texts into the files of data/lang.

    python tools/make_data.py ../tft-lite-overlay/data/set19.json [folder]

The folder has the files of CommunityDragon with the names in each language,
such as de_de.json from https://raw.communitydragon.org/latest/cdragon/tft/.
Without it the names of all languages but Polish stay as they are.

Polish stands next to English here. The other languages have the same words
under "words" in their files. tools/check_texts.py tells what is missing.

What the board has to show for an unlock is written down here by hand, from the
unlock texts. Conditions that no file or screen part tells are left as text.
"""
import json
import re
import sys
from pathlib import Path

# Keys are "name" or, for champions with two versions, "name/trait".
NEEDS = {
    "Alune": {"champions": {"count": 4, "traits": ["Heartsteel", "Prodigy"]}},
    "Evelynn": {"champions": {"count": 3, "traits": ["K/DA", "Renegade"]}},
    "Kayle": {"champions": {"count": 4, "traits": ["Pentakill", "Swiftstriker"]}},
    "Zac": {"champions": {"count": 5, "traits": ["Beach Pop", "Juggernaut"]}},
    "Pyke": {"gold": 85},
    "Smeech": {"traits": 9},
    "Aphelios": {"holder": {"names": ["Alune", "Yone"], "stars": 2, "items": 0}},
    "Ashe": {"holder": {"traits": ["Beach Pop"], "stars": 1, "items": 2}},
    "Jinx": {"holder": {"traits": ["Ionic Spark", "Hitmaker"], "stars": 1, "items": 3}},
    "Samira": {"holder": {"traits": ["Classical", "Renegade", "Trickshot"], "stars": 1, "items": 2}},
    "Kobuko": {"holder": {"names": ["Ziggs"], "stars": 2, "items": 1}},
    "Tibbers": {"holder": {"names": ["Annie"], "stars": 2, "items": 1}},
}

# Traits whose steps the source leaves out. With "stars" the stars of the
# champions count, not the champions.
STEPS = {
    "Beach Pop": {"steps": [3, 5, 7]},
    "K/DA": {"steps": [3, 5, 7, 10, 13, 15, 21], "stars": True},
}
# Rewards that the source has wrong. Four of the same cost: checked against
# https://tftips.app/en/set19/tables/twisted-fate-hands and a real match.
THIRD = 1 / 3
FOUR = [
    {"chance": THIRD, "loot": [{"kind": "champion", "cost": 4, "count": 2}]},
    {"chance": THIRD, "loot": [{"kind": "gold", "count": 6}]},
    {"chance": THIRD, "loot": [{"kind": "component", "count": 1}]},
]

# Hands of Twisted Fate: name, what has to be in the shop. English, Polish.
HANDS = {
    "pair": (
        ("Fewer than 3 of the same cost", "? The description promises 100 gold with a 3-star Twisted Fate, after a refresh in the same round and in a fight against a player. In our own tries it did not come, so do not count on it."),
        ("Mniej niż 3 o tym samym koszcie", "? Opis obiecuje 100 golda z Twisted Fate na 3*, po odświeżeniu sklepu w tej samej rundzie i w walce z graczem. W naszych próbach gold nie przyszedł, więc na niego nie licz."),
    ),
    "three": (
        ("3 of the same cost", "Three different 4-costs, for example"),
        ("3 o tym samym koszcie", "Np. trzy różne postacie za 4 golda"),
    ),
    "four": (
        ("4 of the same cost", "They can be different champions"),
        ("4 o tym samym koszcie", "Nie muszą być tą samą postacią"),
    ),
    "five": (
        ("5 of the same cost", "The whole shop, for the first time in the game"),
        ("5 o tym samym koszcie", "Cały sklep, pierwszy raz w grze"),
    ),
    "five_again": (
        ("5 of the same cost, once more", "Every other time in this game"),
        ("5 o tym samym koszcie, kolejny raz", "Każdy następny raz w tej grze"),
    ),
    "fire": (
        ("Fire Started", "K/DA Evelynn, Ahri, Kai'Sa and Akali at once"),
        ("Fire Started", "Evelynn, Ahri, Kai'Sa i Akali z K/DA naraz"),
    ),
    "royal": (
        ("Royal Flush", "5 different ones of: Ashe, Viego, Qiyana, Wukong, Elise, Baron Nashor, Swain, Mel"),
        ("Royal Flush", "5 różnych z: Ashe, Viego, Qiyana, Wukong, Elise, Baron Nashor, Swain, Mel"),
    ),
    "sevens": (
        ("Lucky 7s", "3 next to each other of: Baron Nashor, Sona, Smeech, Rakan (repeats count)"),
        ("Lucky 7s", "3 obok siebie z: Baron Nashor, Sona, Smeech, Rakan (mogą się powtarzać)"),
    ),
    "jhins": (("FOUR!", "Exactly 4 Jhins"), ("FOUR!", "Dokładnie 4 Jhinów")),
    "graves": (
        ("Partner in Crime", "At least 4 Graves"),
        ("Partner in Crime", "Co najmniej 4 Gravesów"),
    ),
    "SilverOrb_Stage12": (("Silver, stages 1-2", ""), ("Srebrna, etapy 1-2", "")),
    "SilverOrb_Stage3+": (("Silver, from stage 3", ""), ("Srebrna, od etapu 3", "")),
    "BlueOrb_Stage123": (("Blue, stages 1-3", ""), ("Niebieska, etapy 1-3", "")),
    "BlueOrb_Stage4+": (("Blue, from stage 4", ""), ("Niebieska, od etapu 4", "")),
    "GoldOrb_Stage23": (("Gold, stages 2-3", ""), ("Złota, etapy 2-3", "")),
    "GoldOrb_Stage4+": (("Gold, from stage 4", ""), ("Złota, od etapu 4", "")),
    "egg": (("After 11 rounds", ""), ("Po 11 rundach", "")),
    "chaos": (
        ("Call To Chaos", "One of these rewards. The game does not tell the odds."),
        ("Call To Chaos", "Jedna z tych nagród. Gra nie podaje szans."),
    ),
    "expedition": (
        ("Expedition", "After giving away champions worth 33 gold"),
        ("Expedition", "Po oddaniu postaci wartych 33 golda"),
    ),
    "warpath": (
        ("Warpath", "After dealing 80 damage to players"),
        ("Warpath", "Po zadaniu 80 obrażeń graczom"),
    ),
}
# Champions that make the special hands.
CARDS = {
    "royal": ["Ashe", "Viego", "Qiyana", "Wukong", "Elise", "Baron Nashor", "Swain", "Mel"],
    "sevens": ["Baron Nashor", "Sona", "Smeech", "Rakan"],
    "fire": ["Evelynn", "Ahri", "Kai'Sa", "Akali"],
    "jhins": ["Jhin"],
    "graves": ["Graves"],
}
# Title, what is counted, how it works. English, Polish.
SHEETS = {
    "twistedFate": (
        ("Twisted Fate hands", "", "When combat starts, the 5 champions in the shop count, as long as the shop was refreshed this round. There is no need to buy them."),
        ("Układy Twisted Fate", "", "Na początku walki liczy się 5 postaci w sklepie, o ile sklep odświeżył się w tej rundzie. Nie trzeba ich kupować."),
    ),
    "orbs": (
        ("Loot orbs", "", "An orb gives one of these rewards."),
        ("Kule z łupem", "", "Z kuli losuje się jedna nagroda."),
    ),
    "trueDamage": (
        ("True Damage", "Bling", "You can cash out every 4 rounds. A step gives one of its rewards, all equally likely."),
        ("True Damage", "Bling", "Co 4 rundy możesz wypłacić. Z progu losuje się jedna nagroda, szanse są równe."),
    ),
    "hyperpop": (
        ("Hyperpop", "Hype", "Every step gives its own reward. The champion or the emblem can be random."),
        ("Hyperpop", "Hype", "Każdy próg daje swoją nagrodę. Postać lub emblemat bywa losowy."),
    ),
    "eightBit": (
        ("Miss Fortune", "points", "Every high score pays once, all of its reward."),
        ("Miss Fortune", "punktów", "Każdy rekord płaci raz, od razu całą nagrodę."),
    ),
    "seraphine": (
        ("Seraphine", "champions at 3*", "Rewards for 3-star upgrades while Seraphine is in the team."),
        ("Seraphine", "postaci na 3*", "Nagrody za ulepszanie postaci na 3*, gdy Seraphine jest w drużynie."),
    ),
    "goldenEgg": (
        ("Golden Egg", "", "Every fight won brings the hatching one more round closer."),
        ("Złote jajo", "", "Każda wygrana walka przyspiesza wyklucie o dodatkową rundę."),
    ),
    "augments": (("Augments with a hidden reward", "", ""), ("Augmenty z ukrytą nagrodą", "", "")),
}
# What stands on the tab of a sheet when the title is too long for it.
SHORT = {
    "odds": ("Odds", "Szanse"),
    "twistedFate": ("Twisted Fate", "Twisted Fate"),
    "orbs": ("Orbs", "Kule"),
    "goldenEgg": ("Egg", "Jajo"),
    "augments": ("Augments", "Augmenty"),
    "secrets": ("Secrets", "Sekrety"),
}
# Pictures next to the secrets, in their order.
SECRET_MARKS = ["DA_TacticiansCrown", "DA_IonicSpark", "DA_ThiefsGloves", "unlock", "DA_BaronNashor19"]
SECRETS = (
    [
        "# Three crowns", "Put the crown, the cape and the shield on one champion. Gold keeps coming for as long as it lives, even outside of combat.",
        "# A spark in a spark", "Have 10 Ionic Spark active and build the item Ionic Spark on each of these champions. Presents from fans then come every second instead of every 4 seconds.",
        "? The speed is in the files of the game. How to get it is known from players only, Riot has not confirmed it.",
        "# Gloves grow with the stage", "The best pool of items from Thief's Gloves: 0% up to stage 3, 10% in stage 4, 40% in stage 5 and 60% in stage 6.",
        "# Unlocked, but not bought", "An unlocked champion that you have no copy of shows up less and less, down to 20% of the usual chance. Buy one if you want to collect it.",
        "# The Baron's orchestra", "The instruments of Baron Nashor have a pool of their own: 30 drums, 25 accordions, 18 cellos, 10 trumpets, 9 Rift Heralds.",
    ],
    [
        "# Trzy korony", "Załóż koronę, pelerynę i tarczę na jedną postać. Złoto leci bez końca, dopóki ta postać żyje, także poza walką.",
        "# Iskra w iskrze", "Miej aktywne 10 Ionic Spark i zbuduj item Ionic Spark na każdej z tych postaci. Prezenty od fanów lecą wtedy co sekundę zamiast co 4 sekundy.",
        "? Tempo jest w plikach gry. Sam sposób znamy tylko od graczy, Riot go nie potwierdził.",
        "# Rękawice rosną z etapem", "Najlepsza pula itemów z rękawic złodzieja: 0% do etapu 3, 10% w etapie 4, 40% w etapie 5 i 60% w etapie 6.",
        "# Odblokowany, ale niekupiony", "Odblokowana postać, której nie masz ani jednej kopii, pojawia się w sklepie coraz rzadziej, nawet do 20% zwykłej szansy. Kup jedną, jeśli chcesz ją zbierać.",
        "# Orkiestra Barona", "Instrumenty Barona Nashora mają własną pulę: bęben 30 sztuk, akordeon 25, wiolonczela 18, trąbka 10, Riff Herald 9.",
    ],
)
KINDS = {
    "champion": ("random champion", "losowa postać"),
    "reroll": ("free reroll", "darmowy reroll"),
    "component": ("random component", "losowy komponent"),
    "item": ("random finished item", "losowy gotowy item"),
    "emblem": ("random emblem", "losowy emblemat"),
    "spatula_or_pan": ("spatula or frying pan", "łyżka lub patelnia"),
    "artifact": ("random artifact", "losowy artefakt"),
    "radiant": ("random radiant item", "losowy radiant"),
    "tactician": ("random crown, shield or cape", "losowa korona, tarcza lub peleryna"),
    "component_anvil": ("component anvil", "kowadło komponentów"),
    "item_anvil": ("finished item anvil", "kowadło gotowych itemów"),
    "all_radiant": ("all items turn radiant", "wszystkie itemy zmieniają się w radianty"),
    "artifact_anvil": ("artifact anvil", "kowadło artefaktów"),
}
# What works on an enemy only once, however many sources there are: less healing,
# less armor, less magic resist. Items and champions by name, from the texts of
# the game. Flat reductions, such as Xayah's, add up and are left out.
EFFECTS = {
    "wound": ["Morellonomicon", "Red Buff", "Sunfire Cape", "Annie", "Twisted Fate"],
    "sunder": ["Last Whisper", "Evenshroud"],
    "shred": ["Ionic Spark", "Void Staff", "Malzahar"],
}
# Opening encounters by id: Polish name, what it does in Polish, and how to tell
# it by the text on the screen: one word of each group, without accents. The
# first one that fits counts, so the narrow ones come first.
FIRST, LAST = ("first", "pierwsz"), ("last", "final", "ostatni")
AUGMENT, REROLL = ("augment", "ulepszen"), ("reroll", "refresh", "odswiez", "wymian")
GOLD, PRISMATIC = ("gold", "zlot"), ("prismatic", "pryzmat")
COMPONENT, ANVIL = ("component", "skladnik"), ("anvil", "kowad")
CHAMPION, STAGE = ("champion", "unit", "bohater", "jednostk"), ("stage", "round", "etap", "rund")
ENCOUNTERS = {
    "DA_19_CrescendoEncounter": (
        "Crescendo ulepszeń", "Ulepszenia będą kolejno srebrne, złote i pryzmatyczne.",
        [("silver", "srebrn"), GOLD, PRISMATIC]),
    "DA_19_ScoutingParty": (
        "Drużyna Zwiadowcza", "Zyskujesz w tej grze 1 dodatkową wymianę ulepszeń.",
        [AUGMENT, REROLL]),
    "DA_19_PrismaticTour": (
        "Prismatic Tour", "Wszystkie ulepszenia będą pryzmatyczne. Zaczynasz z 3 różnymi postaciami Prismatic Tour za 1.",
        [PRISMATIC, ("1-cost", "1 cost", "members", "tour", "1. kategorii")]),
    "DA_19_PrismaticOpener": (
        "Pryzmatyczne otwarcie", "Pierwsze ulepszenie będzie pryzmatyczne.",
        [FIRST, AUGMENT, PRISMATIC]),
    "DA_19_LastAugmentPrismatic": (
        "Pryzmatyczny Finał", "Ostatnie ulepszenie będzie pryzmatyczne.",
        [LAST, AUGMENT, PRISMATIC]),
    "DA_19_PrismaticParty": (
        "Pryzmatyczna Impreza", "Wszystkie ulepszenia będą pryzmatyczne.",
        [AUGMENT, PRISMATIC]),
    "DA_19_GoldenPrelude": (
        "Złote Preludium", "Pierwsze ulepszenie będzie złote.",
        [FIRST, AUGMENT, GOLD]),
    "DA_19_GoldenFinale": (
        "Złoty Finał", "Ostatnie ulepszenie będzie złote.",
        [LAST, AUGMENT, GOLD]),
    "DA_19_GoldenGala": (
        "Złota Gala", "Wszystkie ulepszenia będą złote.",
        [AUGMENT, GOLD]),
    "DA_19_SalvagerEncounter": (
        "Dary Gwen", "Po 2 pierwszych karuzelach dostajesz komponent i nożyce, które rozkładają itemy.",
        [("carousel", "karuzel")]),
    "DA_19_AnvilComponents": (
        "Kowadła Składników", "Zaczynasz z 2 kowadłami komponentów.",
        [COMPONENT, ANVIL]),
    "DA_19_Encounter_CompletedAnvil": (
        "Kowadło Ukończonych Przedmiotów", "Zaczynasz z kowadłem gotowych itemów.",
        [ANVIL]),
    "DA_19_EmblemEnsemble": (
        "Zestaw Emblematów", "Zaczynasz z 3 losowymi emblematami.",
        [("emblem",)]),
    "DA_19_ItemForge": (
        "Kuźnia itemów", "W rundzie 3-3 każdy dostaje 2 losowe gotowe itemy i 2 przekuwacze.",
        [("reforger", "forge", "przeku", "kuzni")]),
    "DA_19_RadiantItemEncounter": (
        "Szczęśliwy skarb", "W rundzie 3-5 każdy dostaje skrzynię z radiantem.",
        [("radiant", "swietlist", "promienn")]),
    "DA_19_CheaperLevels": (
        "Tańsze Poziomy", "Każdy poziom kosztuje o 2 XP mniej.",
        [("level", "poziom"), ("less", "cheaper", "reduce", "mniej", "tansz", "zmniejsz")]),
    "DA_19_ScuttleParty": (
        "Krabia Impreza", "Zamiast potworów walczysz z krabami, z których wypada więcej łupów.",
        [("crab", "krab")]),
    "DA_19_StimmyEncounter": (
        "Więcej Basu", "Gdy zostanie Ci 40 HP, dostaniesz kulę z mocnymi łupami.",
        [("40",), ("health", "zdrowi")]),
    "DA_19_5CostEncounter": (
        "Gwiazda programu", "Dostajesz postać za 5 z itemem. Wystawisz ją dopiero od rundy 4-6.",
        [("5-cost", "5 cost", "4-6", "5. kategorii")]),
    "DA_19_SuperstarEncounter": (
        "Supergwiazda", "Co 2 walki dostajesz kolejną kopię swojej pierwszej postaci.",
        [("another copy", "copy of", "copies of", "kopi")]),
    "DA_19_UpgradedStart": (
        "Ulepszony start", "Zaczynasz z postacią 2-gwiazdkową.",
        [("2-star", "2 star", "2-gwiazdk", "upgrades", "ulepsza")]),
    "DA_19_2CostStart": (
        "Start z postacią za 2", "Zaczynasz z losową postacią za 2.",
        [("2-cost", "2 cost", "2. kategorii"), CHAMPION]),
    "DA_19_3CostStart": (
        "Start z postacią za 3", "Zaczynasz z losową postacią za 3.",
        [("3-cost", "3 cost", "3. kategorii"), CHAMPION]),
    "DA_19_RerollSubscription": (
        "Subskrypcja rolli", "Na początku każdego etapu dostajesz darmowe odświeżenia sklepu.",
        [REROLL]),
    "DA_19_GoldSubscription": (
        "Złota Subskrypcja", "Na każdym etapie dostajesz losową ilość złota, każdy gracz tyle samo.",
        [GOLD, STAGE]),
}
LANGUAGES = ("en", "pl")


def both(english, polish):
    """One text when the languages do not differ."""
    return english if polish in (None, english) else {"en": english, "pl": polish}


def translate(value, words: dict[str, str]):
    """Each text in the value by the words of a language."""
    if isinstance(value, str):
        # A heading, or a line that explains the one before it.
        head = value[:2] if value.startswith(("# ", "? ")) else ""
        return head + words.get(value.removeprefix(head), value.removeprefix(head))
    return type(value)(translate(inner, words) for inner in value)


def pick(pair, language):
    """One of an English and a Polish version, or the English one translated."""
    return pair[language] if isinstance(language, int) else translate(pair[0], language)


def loot(drop: dict, names: dict[str, str], language) -> str:
    count = drop["count"]
    times = f"{count}x " if count > 1 else ""
    if drop.get("id"):
        return times + names[drop["id"]]
    kind = drop["kind"]
    if kind == "gold":
        return pick(("{amount} gold", "{amount} zł"), language).replace("{amount}", str(count))
    if kind == "xp":
        return f"{count} XP"
    if kind == "champion" and drop.get("cost"):
        cost = drop["cost"]
        return times + pick((f"random {cost}-cost", f"losowa postać za {cost}"), language)
    # Some rewards are named instead of having an id.
    return times + (pick(KINDS[kind], language) if kind in KINDS else kind)


def rewards(step: dict, names: dict[str, str], language) -> list[str]:
    lines = []
    for option in step["options"]:
        text = " + ".join(loot(drop, names, language) for drop in option["loot"])
        chance = option["chance"]
        lines.append(text if chance == 0 or chance >= 1 else f"{chance * 100:.0f}%: {text}")
    return lines


def mark(drop: dict) -> str:
    """Tells the program which picture goes with a reward."""
    if drop.get("id"):
        return drop["id"]
    kind = drop["kind"]
    if kind == "champion":
        return f"champion:{drop.get('cost') or ''}"
    if kind in ("gold", "xp", "reroll"):
        return f"{kind}:{drop['count']}"
    # Those with a name instead of a kind are special items.
    return kind if kind in KINDS else "item"


def sheets(source: dict, names: dict[str, str], language) -> list[dict]:
    """Pages to look something up. Every line has its marks, which are the same
    in all languages. The program has the numbers of the first page itself."""

    def page(key: str, title: str, lines: list[str], marks: list[list[str]]) -> dict:
        assert len(lines) == len(marks), key
        short = pick(SHORT[key], language) if key in SHORT else title
        return {"key": key, "title": title, "short": short, "lines": lines, "marks": marks}

    pool = pick([
        ["All players share one pool. A 2-star takes 3 copies, a 3-star takes nine.",
         "Only the scroll for 4 Gu Feng champions leads to level 11."],
        ["Wspólna pula dla wszystkich graczy. Na 2* potrzeba 3 kopii, na 3* dziewięciu.",
         "Na poziom 11 prowadzi tylko zwój za 4 postacie Gu Feng."],
    ], language)
    title = pick(("Champion pool and odds", "Pula postaci i szanse"), language)
    found = [page("odds", title, pool, [[], []])]
    for key in SHEETS:
        payout = next(p for p in source["payouts"] + source["rewards"] if p["key"] == key)
        title, counter, note = pick(SHEETS[key], language)
        lines = [note] if note else []
        marks = [[] for _ in lines]
        for step in payout["steps"]:
            if hand := step.get("hand"):
                name, needed = pick(HANDS[hand], language)
                lines.append(f"# {name}")
                if needed:
                    lines.append(needed)
            else:
                lines.append(f"# {step['from']:,} {counter}".replace(",", " "))
            marks += [[] for _ in lines[len(marks):]]
            lines += rewards(step, names, language)
            marks += [[mark(drop) for drop in option["loot"]] for option in step["options"]]
        found.append(page(key, title, lines, marks))
    title = pick(("Secrets and tricks", "Sekrety i triki"), language)
    lines, pictures = pick(SECRETS, language), iter(SECRET_MARKS)
    marks = [[next(pictures)] if line.startswith("# ") else [] for line in lines]
    found.append(page("secrets", title, lines, marks))
    return found


def words_of(sheet: dict) -> list[str]:
    return [sheet["title"], sheet["short"], *sheet["lines"]]


def split(out: dict) -> tuple[dict[str, str], dict[str, str]]:
    """Leaves only English in the data. Returns the Polish names and texts."""
    names, texts = {}, {}

    def add(to: dict[str, str], key: str, polish: str) -> None:
        assert to.setdefault(key, polish) == polish, f"two translations of {key}"

    def english(value):
        if isinstance(value, dict) and set(value) == {"en", "pl"}:
            add(texts, value["en"], value["pl"])
            return value["en"]
        if isinstance(value, dict):
            return {key: english(inner) for key, inner in value.items()}
        return [english(inner) for inner in value] if isinstance(value, list) else value

    for entry in out["champions"] + out["augments"]:
        if polish := entry.pop("pl", None):
            names[entry["id"]] = polish
    for name, entry in out["traits"].items():
        if (polish := entry.pop("pl")) != name:
            names[name] = polish
    for ident, name in out["items"].items():
        if isinstance(name, dict):
            names[ident], out["items"][ident] = name["pl"], name["en"]
    hands = out["fate"]["hands"]
    for key, lines in hands["en"].items():
        for one, other in zip(lines, hands["pl"][key], strict=True):
            add(texts, one, other)
    out["fate"]["hands"] = hands["en"]
    for one, other in zip(out["sheets"]["en"], out["sheets"]["pl"], strict=True):
        for pair in zip(words_of(one), words_of(other), strict=True):
            add(texts, *pair)
    out["sheets"] = out["sheets"]["en"]
    changed = english(out)
    out.clear()
    out.update(changed)
    return names, texts


def save(file: Path, language: dict) -> None:
    text = json.dumps(language, ensure_ascii=False, indent=1)
    file.write_text(text + "\n", encoding="utf-8", newline="\n")


def others(source: dict, out: dict, hands: list[dict], folder: Path) -> None:
    """Names and composed texts of all languages but English and Polish."""
    ours = {one["id"]: one["name"] for one in out["champions"] + out["augments"]} | out["items"]
    traits = {t["id"]: t["name"] for t in source["traits"]}
    downloads = Path(sys.argv[2]) if len(sys.argv) > 2 else None
    for file in sorted(folder.glob("*.json")):
        if file.stem == "pl":
            continue
        language = json.loads(file.read_text(encoding="utf-8"))
        if downloads:
            there = next(downloads.glob(f"{file.stem}_*.json"), None)
        if downloads and there:
            english = json.loads((downloads / "en_us.json").read_text(encoding="utf-8"))
            english = {one["apiName"]: one["name"] for one in english["items"] if one.get("name")}
            found = official(there, english, ours | traits)
            language["names"] = {
                traits.get(ident, ident): name for ident, name in found.items() if name != (ours | traits)[ident]
            }
        names = ours | language["names"]
        words = language["words"] | {"{amount} gold": language["texts"].get("{amount} gold", "{amount} gold")}
        composed = {}
        for step in hands:
            composed |= zip(out["fate"]["hands"][step["hand"]], hand(step, names, words), strict=True)
        for one, other in zip(out["sheets"], sheets(source, names, words), strict=True):
            composed |= zip(words_of(one), words_of(other), strict=True)
        language["texts"] |= composed
        save(file, language)


def hand(step: dict, names: dict[str, str], language) -> list[str]:
    """What a hand of Twisted Fate is called and what it gives."""
    return [pick(HANDS[step["hand"]], language)[0], ", ".join(rewards(step, names, language))]


# Said of traits that gather something over the rounds and pay it out later.
GATHERS = r"player combat|after combat|permanent|high score|Rounds\w*@ rounds"


def colours(traits: dict[str, dict]) -> dict[str, dict]:
    """How the game colours each step of a trait: 1 bronze, 3 silver, 5 gold, 6 prismatic.
    And whether the trait gathers something, which the text before the steps tells."""
    if len(sys.argv) < 3:
        old = json.loads((Path(__file__).parent.parent / "data/game.json").read_text(encoding="utf-8"))
        return {name: {k: t[k] for k in ("looks", "gathers") if k in t} for name, t in old["traits"].items()}
    data = json.loads((Path(sys.argv[2]) / "en_us.json").read_text(encoding="utf-8"))
    ids = {t["id"]: name for name, t in traits.items()}
    found = {}
    for part in data["setData"]:
        for one in part["traits"]:
            if (name := ids.get(one["apiName"])) and name not in found:
                steps = (STEPS.get(name) or {}).get("steps") or traits[name].get("thresholds", [])
                # Some steps have a second colour that a special condition brings.
                known = {effect["minUnits"]: effect["style"] for effect in reversed(one["effects"])}
                found[name] = {"looks": [known[step] for step in steps]}
                about = re.split(r"\(\d", re.sub(r"<[^>]+>", " ", one.get("desc") or ""))[0]
                if re.search(GATHERS, about, re.IGNORECASE):
                    found[name]["gathers"] = True
    return found


# What a stat is good for: tanks, attack or magic, and how much of it counts as one.
STATS = [
    (0, 20, r"(base)?(armor|mr|magicresist)(base)?"),
    (0, 150, r"(base|max)?(health|hp)(max)?(base|bonus)?"),
    (0, 0.06, r"(max)?health(max)?multiplierminusone|healthmaxpercentminusone"),
    (1, 0.1, r"(base)?(attackdamage|ad)(base|bonus)?"),
    (1, 0.15, r"(base)?(attackspeed|as)(base)?minusone"),
    (1, 0.2, r"(base)?(critchance|criticalstrikechance)(base)?"),
    (2, 0.1, r"(base)?(abilitypower|ap)(base|bonus)?"),
]
# Its attack speed depends on the missing health, and gloves are for anybody.
ROLES = {"DA_Artifact_HellfireHatchet": [1, 2, 0], "DA_ThiefsGloves": None, "DA_ThiefsGlovesRadiant": None}


def item_role(effects: dict) -> list[int] | None:
    """How much an item is for tanks, attack and magic, 0 to 2 each."""
    points = [0.0, 0.0, 0.0]
    for key, value in effects.items():
        key = key.replace("_", "").lower()
        for kind, unit, stat in STATS:
            if isinstance(value, (int, float)) and re.fullmatch(stat, key):
                points[kind] += value / unit
    most = max(points)
    return [2 if p >= 0.6 * most else int(p >= 0.25 * most) for p in points] if most else None


def champion_role(role: str) -> list[int]:
    """The same for a champion, from words such as "ADCarry"."""
    school = [int(role.startswith("AD")), int(role.startswith("AP"))]
    if role.endswith("Tank"):
        return [2, 0, 0]
    tough = int(role.endswith("Fighter") or not any(school))
    return [tough, *(2 * one if any(school) else 1 for one in school)]


def roles(champions: list[dict], items: dict) -> dict[str, list[int]]:
    """What champions and finished items are for, by id."""
    if len(sys.argv) < 3:
        old = json.loads((Path(__file__).parent.parent / "data/game.json").read_text(encoding="utf-8"))
        return old["roles"]
    data = json.loads((Path(sys.argv[2]) / "en_us.json").read_text(encoding="utf-8"))
    known = {one["apiName"]: one.get("role") for part in data["setData"] for one in part["champions"]}
    found = {c["id"]: champion_role(known[c["id"]]) for c in champions if known.get(c["id"])}
    for one in data["items"]:
        ident = one["apiName"]
        if ident in items and ident not in found and "_Component_" not in ident and "_Emblem" not in ident:
            role = ROLES[ident] if ident in ROLES else item_role(one.get("effects") or {})
            if role:
                found[ident] = role
    return found


# What an augment asks for on the board, by the words of its description.
PLACES = [
    ("front", r"exactly (\d+) allies in your first row"),
    ("center", r"starts combat in the center of the front row"),
    ("pairs", r"isolated in pairs"),
]
# Items that an augment gives, with their worth in components.
GIFTS = [
    (1, r"(?:(\d+)|an?)( different)?( additional)?( random)?( item)? components?( anvils?)?"),
    (2, r"(?:(\d+)|an?)( random)? (completed item|artifact|radiant item|radiant lucky item chest)s?( anvils?)?"),
]
MOST = 4


def augment_effects() -> dict[str, dict]:
    """What augments do to items and to places on the board, by id."""
    if len(sys.argv) < 3:
        old = json.loads((Path(__file__).parent.parent / "data/game.json").read_text(encoding="utf-8"))
        return {a["id"]: {k: a[k] for k in ("gives", "place", "shuffles") if k in a} for a in old["augments"]}
    data = json.loads((Path(sys.argv[2]) / "en_us.json").read_text(encoding="utf-8"))
    found = {}
    for one in data["items"]:
        if not one.get("isAugment"):
            continue
        text = re.sub(r"<[^>]+>", " ", one.get("desc") or "")
        for name, value in (one.get("effects") or {}).items():
            text = text.replace(f"@{name}@", f"{value:g}" if isinstance(value, (int, float)) else str(value))
        text = " ".join(text.lower().split())
        effects = {}
        if "items on your bench are randomized" in text:
            effects["shuffles"] = True
        for place, words in PLACES:
            if match := re.search(words, text):
                effects["place"] = {"kind": place, "count": int(match[1]) if match.groups() else 1}
        worth = 0
        # What has to be earned first, or is chosen instead of something, is not counted twice.
        for sentence in re.split(r"(?<=[a-z)])\.", text):
            verb = re.search(r"\b(gain|choose)\b", sentence)
            if not verb or "whenever you would" in sentence:
                continue
            times = re.search(r"next (\d+) (times|rounds)", sentence)
            worth += 2 * ("and another in" in sentence)
            for each, words in GIFTS:
                for gift in re.finditer(words, sentence[verb.start():]):
                    count = 1 if re.search(r"choose 1 of", sentence) else int(gift[1] or 1)
                    worth += each * count * (int(times[1]) if times else 1)
        if worth:
            effects["gives"] = min(worth, MOST)
        if effects:
            found[one["apiName"]] = effects
    return found


def official(file: Path, english: dict[str, str], ours: dict[str, str]) -> dict[str, str]:
    """The names of a language by id, from a file of CommunityDragon."""
    data = json.loads(file.read_text(encoding="utf-8"))
    names = {one["apiName"]: one["name"] for one in data["items"] if one.get("name")}
    for part in data["setData"]:
        for champion in part["champions"]:
            names[champion["apiName"]] = champion["name"]
            # Traits have no ids in our data.
        for trait in part["traits"]:
            names[trait["apiName"]] = trait["name"]
    found = {}
    for ident, name in ours.items():
        if not (theirs := names.get(ident)):
            continue
        # Versions of an augment can share one name there: "+", "II".
        base = english.get(ident, name)
        if name != base:
            if not name.startswith(base):
                continue
            theirs += name[len(base):]
        found[ident] = theirs
    return found


def main() -> None:
    source = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
    for payout in source["payouts"]:
        for step in payout["steps"]:
            if step.get("hand") == "four":
                step["options"] = FOUR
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
            entry["unlock"] = {"text": both(unlock["text"], unlock.get("text_pl"))}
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
            "tips": [both(note["en"], note.get("pl")) for note in comp.get("notes", [])],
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
    names = [{i["id"]: i["name"] for i in source["items"]}, {i["id"]: i.get("name_pl") or i["name"] for i in source["items"]}]
    names[0] |= {c["id"]: c["name"] for c in champions}
    names[1] |= {c["id"]: c.get("pl", c["name"]) for c in champions}
    # Some rewards are known by ids that the item list does not have.
    names[0].setdefault("TFT_Consumable_ChampionDuplicator_I", "Lesser Champion Duplicator")
    names[1].setdefault("TFT_Consumable_ChampionDuplicator_I", "Mały powielacz postaci")
    hands = next(p for p in source["payouts"] if p["key"] == "twistedFate")["steps"]
    by_case = {name.lower(): name for name in traits}
    effects = {}
    for effect, sources in EFFECTS.items():
        for name in sources:
            found = [items[name]] if name in items else [c["id"] for c in by_name[name]]
            effects |= dict.fromkeys(found, effect)
    looks, acts = colours(traits), augment_effects()
    known = {e["id"]: e for e in source["encounters"]}
    assert set(known) == set(ENCOUNTERS), f"encounters: {set(known) ^ set(ENCOUNTERS)}"
    out = {
        "set": source["set"],
        "version": source["data_version"],
        "champions": champions,
        "traits": {
            name: {
                "pl": t.get("name_pl") or name,
                "icon": t["id"],
                **(STEPS.get(name) or {"steps": t.get("thresholds", [])}),
                **looks.get(name, {}),
                **({"varies": True} if t.get("varies") else {}),
            }
            for name, t in traits.items()
        },
        "emblems": {
            ident: by_case[name.removesuffix(" Emblem").lower()]
            for name, ident in items.items()
            if name.endswith(" Emblem")
        },
        "effects": effects,
        "encounters": [
            {
                "id": ident,
                "name": both(known[ident]["name"], name),
                "about": both(known[ident]["about"], about),
                **({"favours": known[ident]["favours"]} if known[ident].get("favours") else {}),
                "read": read,
            }
            for ident, (name, about, read) in ENCOUNTERS.items()
        ],
        "items": {i["id"]: both(i["name"], i.get("name_pl")) for i in source["items"]},
        "recipes": {i["id"]: i["recipe"] for i in source["items"] if i.get("recipe")},
        "roles": roles(champions, {i["id"] for i in source["items"]}),
        "augments": [
            {
                "id": a["id"],
                "name": a["name"],
                **({"rarity": a["rarity"]} if a.get("rarity") else {}),
                **({"pl": a["name_pl"]} if a.get("name_pl") and a["name_pl"] != a["name"] else {}),
                **({"aliases": a["aliases"]} if a.get("aliases") else {}),
                **acts.get(a["id"], {}),
            }
            for a in source["augments"]
        ],
        "fate": {
            "dealer": by_name["Twisted Fate"][0]["id"],
            "cards": {
                key: [c["id"] for n in names_of for c in by_name[n] if n != "Akali" or "K/DA" in c["traits"]]
                for key, names_of in CARDS.items()
            },
            "hands": {
                name: {
                    s["hand"]: hand(s, names[at], at) for s in hands
                }
                for at, name in enumerate(LANGUAGES)
            },
        },
        "sheets": {name: sheets(source, names[at], at) for at, name in enumerate(LANGUAGES)},
        "comps": comps,
        "tempo": {
            plan["id"]: [[s["round"], s["level"]] for s in plan["lines"][0]["steps"]]
            for plan in source["tempo"]
        },
        "plans": {
            plan["id"]: [both(line["en"], line.get("pl")) for line in plan["roll"] + plan["reset"]]
            for plan in source["tempo"]
        },
        "odds": shop["odds"],
        "xp": shop["xp"],
        "copies": shop["copies"],
    }
    names, texts = split(out)
    folder = Path(__file__).parent.parent / "data"
    file = folder / "lang" / "pl.json"
    polish = json.loads(file.read_text(encoding="utf-8"))
    # The texts of the program itself are in there as well.
    save(file, {"names": names, "texts": polish["texts"] | texts})
    others(source, out, hands, folder / "lang")
    target = folder / "game.json"
    text = json.dumps(out, ensure_ascii=False, separators=(",", ":"))
    # One champion, item list or comp per line keeps the diffs readable.
    for start in ('{"id":"DA_', '{"name"', '{"key"', '{"carry"'):
        text = text.replace("}," + start, "},\n" + start)
    target.write_text(text + "\n", encoding="utf-8", newline="\n")
    print(f"{target}: {len(champions)} champions, {len(comps)} comps, {len(text) // 1024} KB")


main()
