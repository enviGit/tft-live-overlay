# How it works

As of 2027-01-01, set 19. Since November 2026 TFT has its own client on Unreal Engine 5, which offers no local API.

## Where the data comes from

| Data | Source | When it changes |
|---|---|---|
| Start and end of a match, mode, planning or combat | log of the TFT client | at once |
| HP, boards of all players, stars, items | statistics file of the TFT client | when a combat starts |
| Round, level, XP, gold, shop, augments, items on the bench, cards of anvils and chests | small parts of the screen | usually within a second |
| Augment that was taken | the card under the mouse pointer right before the cards fade, then its icon above the item bench; the player can correct it in the panel | at once, and for sure a few seconds later |
| Champions that were sold | gold that comes in, the price at the shop while one is dragged there, the key that sells (as in the hotkeys of the game, or chosen in the settings; no other key is looked at) | at once with the key or by dragging, else after 3 seconds |
| Comps | [BunnyMuffins](https://bunnymuffins.lol/meta/) and [TFTAcademy](https://tftacademy.com/) | twice a day at most, or when the player asks |
| Grades of augments | [TFTAcademy](https://tftacademy.com/) | twice a day at most, or when the player asks |
| Comps in Double Up | [SeeMeta](https://seemeta.com/en/tft/double-up) | twice a day at most, or when the player asks |
| Artifacts and radiant items on each champion | [tactics.tools](https://tactics.tools/units), for the champions of the chosen comp | every three days at most |
| Players in the lobby, only when switched on | statistics file of the TFT client for the names, public profiles on [tactics.tools](https://tactics.tools/) for the rest | once in a match |
| New versions | releases of this repository | twice a day at most, or when the player asks |
| Newest patch | [TFTips](https://tftips.app/en/patches), otherwise the pages with comps | at the start and with the comps |
| Age of the data in the program | list of versions of Riot's Data Dragon | at the start and with the comps |
| Icons | [Riot Data Dragon](https://developer.riotgames.com/docs/lol#data-dragon) | with a patch |

Nothing about the player or the match is written down, and nothing is sent anywhere, with one exception: "Who is in the lobby" asks tactics.tools for the public profiles of the other players, so their Riot IDs and the region go there. It is off at first. The own name is never sent, and the profiles are gone when the match ends.

### Files of the client

The first two lie in `%LOCALAPPDATA%\TFT\Saved\Logs\`. All of them are only read.

- `TFTEoGStats.json` holds HP, place and board of every player: champions, stars, items. It has no bench, positions, gold, level or round. The client writes it when a combat starts, so during planning it shows the board of the last fight.
- `TFT.log` tells when a match starts and ends, its mode and phases. It also holds sign-in data and chat, so the program picks out the few lines it knows and keeps nothing else.

- `EnhancedInputUserSettings.sav` in `%LOCALAPPDATA%\TFT\Saved\SaveGames\` holds the hotkeys that the player has changed. The program looks for the one that sells and takes the usual E when there is no such line.
- `RiotClientSettings.yaml` of the Riot Client has a line with the region, which the lobby needs. When it is not there, the player chooses the region in the settings.

Riot does not document these files and may change or drop them in any patch. That is the weakest point of this approach.

### Parts of the screen

- A part is copied, reduced and compared with how it looked before. Only a change that has settled is read.
- All of this happens on a thread of its own (`src/sight.rs`), so the panel answers the mouse in the meantime. During a match it looks two or three times a second. From the moment when the gold or the shop changes until three seconds after the last change, it looks at these two about eight times a second.
- The picture comes from Desktop Duplication (`src/lens.rs`): the graphics card hands over what is on the screen anyway, and all parts of a look are cut out of this one picture. Windows also has an older way (GDI), which [puts the whole picture together once more](https://devblogs.microsoft.com/oldnewthing/20211223-00/?p=106050) for every part. That slows the game down and does not show up as work of this program. It is only used where the first way does not work, for example for a window that lies across two screens. After five seconds without a look the program lets go of the screen.
- Gold, XP and the names in the shop change from one picture of the game to the next, without steps or a fade (measured in two recordings at 60 pictures a second). So two looks in a row that agree are enough.
- Round and gold are read by the shape of their digits. The rest goes through the text recognition of Windows.
- Items on the bench are found by comparing them with the icons.
- Cards of an anvil or a chest are read by the names of the items, only while the gold is not visible, because the choice hides the shop. Their place was measured on a recording at 1920x1080.
- At the board of somebody else, their items stand where the own ones were, and a button to go back takes the place of the shop. The program knows that button by its colour and place, measured on a recording. Until it is gone, items, gold, level and shop keep the values they had, and nothing is drawn on the board.
- The encounter is read once, from the text in round 1-1. Tocker's Trials has none.
- When a menu, the Team Planner or a choice of augments covers the board, the drawings on the game go away.
- The program asks Windows to leave its own windows out of pictures of the screen, so that it sees the game behind them. Windows 10 refuses that for a transparent window that was already painted, unless the window is visible and becomes transparent anew, so the program does that first. Where Windows still does not help, the settings say so, and what lies under the panel is not read.

## What is a guess

- **Bench.** Champions that were bought are remembered from the shop, and sales from the price on the screen. While you roll, the program compares the cards with your gold several times a second. One from a carousel stays unknown until it fights.
- **Chance to win** comes from stars, items, costs and traits of both boards. The program does not know who is next.
- **Double Up.** The partner is recognised by the shared HP. The grade of a comp comes from its average place there, and a comp on few boards is pulled to the middle. SeeMeta counts a few thousand matches and names comps in its own way, so the program matches them by champions: two thirds of the board and the carry have to agree. About three in five guides find a counterpart, the others keep their general tier. Comps for a single augment get no grade.
- **Who plays what.** The comp of a rival is the guide with the most champions in common, four at least and half of the board. AD or AP goes by who wears the items.
- **The lobby.** A one-trick has the same carry in more than half of the last matches, about ten of them. The site renews a profile only when somebody opens it, so it may be old. Players without matches in this set say nothing. Last places leave Double Up out, because the site counts them for teams. Everything about the others is forgotten when the match ends.
- **Effects.** Less healing, armor and magic resist do not add up, so the program knows which items and champions cause them. It cannot see effects from augments.
- **Chance to hit** is for the next copy and for the whole goal of the advice, such as all copies that three stars still need. With several champions to roll for, the panel also gives the chance to see any of them. Free rerolls count, and so does a duplicator when it makes the last copy. In Double Up the copies of the partner count as gone, too, since all eight players buy from one pool. Copies that rivals hold on their benches are not known.
- **Three stars of an expensive champion.** With six copies or more of a champion for 4 or 5 gold, the panel shows how many are missing, how many the others have on their boards and the chance for all the gold at hand. A rival with four copies or more on the board is a warning, unless too few are left in the pool. So is one with two stars and two items on such a champion, as long as nine copies are possible. Most of these never get there: what lies on their bench is the best sign, and the program cannot see it. Both wait until three quarters of the lobby have seven champions on the board, or until stage 5. Tocker's Trials has no such limit.
- **Who gets an item** follows the guide, then the lists of good items. Without either, the stats of the item have to fit the role that the game gives the champion. Artifacts and radiant items go by matches first: how much better or worse a champion ends up with them, where a few matches count less than many. An item that makes a champion worse is not suggested for it, whatever a list says. An artifact waits for the champion whose list has it, even when that one is full. When several champions use an item, the one that wears more gets it, so that one is finished before the next. The guide has the last word on the carry.
- **Half an item.** A component cannot be taken off again, so it is finished on the champion that wears it, before anything else: with an item of the guide, or else with a good one for that champion. Up to level 5 the items of the guide's early board go before those of the final one, as long as their owner is missing. Until the next fight the program only guesses who got a component.
- **A better board** compares strength from stars, items, costs and traits, with the comp as a goal. Champions from the shop are weighed against the gold and the interest that they cost. It is a rule of thumb, not statistics, so a champion takes the place of another one only for a reason that you can see: a trait, a place in the plan, a step towards an unlock, more stars, or two gold more in cost without breaking a trait. Whoever waits on the bench counts as fielded while there is a free place, because the board is only known from the last fight. A worn crown, cape or shield of the Tactician counts as one more place. It never breaks up a trait that gathers something over the rounds and pays it out later, such as True Damage or Hyperpop, unless the late plan of the guide says so. It never tells anybody to take items off for that, and it does not know how much stronger your augments make somebody.
- **Many traits at once**, as Smeech needs, are searched among the champions you hold, those in the shop and cheap ones. A board like that may lose the fight.
- **Places for items.** Nobody gets a fourth item. Thief's Gloves take all three places, and what they roll for one round is left out where the board is read. What went from the bench to a champion since the last fight counts for the one that the advice named, and that is a guess until the next fight begins. Items that come back together were on somebody who was sold, or a remover took them off.
- **Hands of Twisted Fate.** The rewards come from the League of Legends Wiki, those of four of a kind from [TFTips](https://tftips.app/en/set19/tables/twisted-fate-hands), because players have seen other ones than the wiki lists. Take them as likely. The 100 gold for a 3-star Twisted Fate comes only in a fight against a player, so not in Tocker's Trials.
- **Fitting comps** need two champions that you have, on the final board or on the guide's board for the early game. The missing copies of a pair in the shop count like one. With less than that, up to three comps with a single champion fill the list. A comp made for an augment (tier X) comes only after that augment was on offer.
- **Taken augments.** The game writes them in no file, so the program looks where the pointer is while a choice is open, and only then. The last card before the cards fade counts, because whoever has clicked moves on. That is a guess. A moment later the game shows the icons of the taken augments above the item bench, and the program compares them with the official icons of the cards that were on offer. One that fits replaces the guess. Some new augments still have a placeholder in the game, and two versions of an augment can share a picture: then the guess stays. A stage has one augment, in Tocker's Trials a round, so a later choice there takes the place of an earlier guess, and words that only look like an offer do not count outside of the usual rounds unless all three cards were read. Whoever chooses in another way corrects it in the panel, and that stays.
- **Idol and instruments.** Where the idol of Rock and the instruments of Beach Pop stand comes from the boards of the guides. No source tells where Rakan's clones belong.
- **What augments do** is worked out from their descriptions by `tools/make_data.py`: whether they give items, shuffle the bench or ask for places on the board. Twin Guardians keeps the two toughest champions in the first row. Strange Duet puts champions in pairs, unless there are too many of them for that. Other effects are not known.
- **An emblem frees a place** when a champion of the comp is only there for that trait: no step of the plan may get lost, and somebody of the same cost or more has to switch on another one. The carry, champions with items and those that an item on the bench waits for always stay.
- **Grades of items** come from TFTAcademy. The best pick also weighs who in the comp can still wear the item, and which component finishes one now. Tactician's items have no grade.
- **Duplicators** wait for the last copy of three stars in a reroll. Other comps use them for a second star: first on somebody who unlocks a champion of the comp (Annie for Tibbers), then on one that holds items. The smallest one finishes any pair of a 1-cost.
- **Late game** comes from TFTAcademy. A guide that is silent about it borrows from the comp with the most champions in common. Where the parts of a guide come from stands below all of it. Comps from BunnyMuffins take their early game and carousel from their closest variant there.
- **BunnyMuffins** has no list for programs, only a page. Every board on it links to a team builder, and the program reads the board from that link: places, items, stars, augments, idol. The text of the guides stays on their page. When the page changes its form or does not answer, the last comps stay.
- **Variants.** Guides to the same idea share one place in the list, whoever wrote them: those that a source puts together, those made for the same augment, and those with the same levelling plan and one other champion at most, or two when each carry wears items in both. The one with the best tier leads, and with equal tiers the one from TFTAcademy, because its guides say more.
- **Advice** follows plain rules from the guide of the comp, not statistics.
- **What comes first** goes by the time that is left for it. An open choice comes before the shop, which the next roll takes away, then the board, items and gold. Advice that cannot be followed yet, such as a level without the gold for it, is at the end. A carousel is expected in the fourth round of every stage from the second on, except in Tocker's Trials.

## Languages

English stands in the code. Every other language is a file in `data/lang` that is part of the program: texts by the English ones, and the official names of champions, traits, items and augments from [CommunityDragon](https://www.communitydragon.org/). Hints of the guides stay in the language of their source. Names on the screen are compared with all languages, so the game may use another one than the panel.

## Updates

The program asks GitHub for the newest release at the start and every 12 hours outside of a match. It compares the SHA-256 of the download with the one that GitHub gives, then puts the new file in place of its own. The running version goes on until the next start. "Update by itself" in the settings turns that into a click. A release without `TFT-Live.zip` is not installed: a click opens its page instead. Versions up to 0.3.0 look for a file with another name and do not find releases after 0.6.0, so they have to be replaced by hand once.

## Why not something else

| Source | Why not |
|---|---|
| Game memory | Not allowed, and blocked by Riot for third-party programs since October 2026 ([announcement](https://support.riotgames.com/en-us/riot/performance/game-memory-access-removed-for-third-party-apps)) |
| Overwolf Game Events | Needs a public app with their ads or subscriptions ([requirements](https://dev.overwolf.com/ow-native/getting-started/guidelines-and-requirements)) |
| Live Client Data, port 2999 | Documented for League only ([docs](https://developer.riotgames.com/docs/lol)); the TFT client does not serve it |
| API of the League client | Knows nothing about a running TFT match |
| LoLCHESS for the lobby | Turns programs away |

The layout of the client's files was first described by other open projects: [Amberstone](https://github.com/Remus3/Amberstone), [test-trackers](https://github.com/pablopopeye2/test-trackers) and [tft-archipelago](https://github.com/Alpaka623/tft-archipelago).

## Riot's rules

[Riot's policy for TFT](https://developer.riotgames.com/docs/tft) allows fixed lists of comps, items and positions, also during a match. It does not allow advice that depends on the state of the game, nor showing what opponents do. The program does both when "Tips" and "Rivals and chance" are on. Both are off at first, and using them is at your own risk. Riot's documents do not mention reading the client's files or the screen. That is not a permission.

## Tests

Every change is built on GitHub Actions. `tools/smoke.ps1` starts the real program against a simulated match: a window at 1920x1080 with texts where the game has them, and files in the format of the client. That runs on two versions of Windows, because they treat transparent windows differently. It checks what the program understood, takes screenshots and measures processor time. The reading of digits is also tested on pictures from recorded games.

This does not replace a real match.
