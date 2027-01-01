//! Items: what to build and for whom, who should wear what already lies on the
//! bench, emblems, and what weakens the enemy. Plain rules, like `advice`.

use std::{
    cmp::Reverse,
    collections::BTreeMap,
    time::{Duration, Instant},
};

use crate::{
    advice::copies_for,
    client::{PLACES, Unit, is_gloves},
    coach::{EARLY, Facts},
    guide::Comp,
    names::{Effect, Kind, Names, Needs},
    stats::Record,
};

/// Items on the bench by id.
pub type Held = BTreeMap<String, u8>;

/// More at once would only hide the rest.
const BUILDS: usize = 3;
const COMPONENTS: usize = 2;
/// The component to look for belongs to one of so many missing items.
const NEXT_ITEMS: usize = 3;
/// Other choices next to an item that is not the best one.
const CHOICES: usize = 2;
/// Finished things on the bench that nobody asked for.
const GIVES: usize = 2;
/// Emblems in the guide of a comp.
const EMBLEMS: usize = 4;
/// Trays that make room for one more champion.
const TEAM: &str = "DA_Tacticians";
/// The two components of emblems.
const TOOLS: [&str; 2] = ["DA_Component_Spatula", "DA_Component_FryingPan"];

/// Why an item is on the list.
#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    /// The comp asks for it.
    Best,
    /// The components make nothing better.
    Parts,
    /// The best one would only do what is done already.
    Has(Effect),
    /// It makes room for one more champion.
    Team,
    /// An emblem that the comp has a use for.
    Emblem(Cause),
}

/// An item for a champion.
#[derive(Clone, Debug, PartialEq)]
pub struct Build {
    pub item: String,
    pub champion: usize,
    /// It is finished and only has to be put on.
    pub ready: bool,
    pub why: Pick,
    /// What the same components could be as well, for the same champion.
    pub others: Vec<String>,
}

/// What an item does for a comp.
#[derive(Clone, Debug, PartialEq)]
pub enum Cause {
    /// The guide names it.
    Guide,
    /// The champion uses it well.
    Suits,
    /// Matches with this champion end better with it.
    Proven(Record),
    /// Better on this champion than on the bench.
    Room,
    /// Made for this champion, who wears three items already.
    Full,
    /// The emblem switches on this step of a trait.
    Step(String, usize),
    /// The comp has many champions of the trait.
    Trait(String),
    /// It copies a champion, which gets so many stars at once.
    Copies(u8),
    /// The same, but it has to wait for the last copy.
    Last(u8),
    /// Two stars on this one unlock another champion of the comp, now or once
    /// only the last copy is missing.
    Opens { champion: usize, now: bool },
}

/// Something finished with a champion that can use it.
#[derive(Clone, Debug, PartialEq)]
pub struct Use {
    pub item: String,
    /// None for an emblem that suits nobody in particular.
    pub champion: Option<usize>,
    pub cause: Cause,
    /// Compared with one champion of the comp, which is worth 1.
    pub worth: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Items {
    pub builds: Vec<Build>,
    /// Finished things that are left over, and who can wear them.
    pub gives: Vec<Use>,
    /// Components to look for.
    pub next: Vec<String>,
    /// Who gets what each of them finishes or begins.
    pub next_for: Vec<usize>,
    /// How many items of the comp are worn, held or can be built.
    pub covered: usize,
}

/// Where an effect on the enemy comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// An item that somebody wears or that lies on the bench.
    Item(String),
    /// A champion on the board.
    Champion(usize),
    /// An item of the plan and who gets it.
    Planned(String, usize),
    /// A champion of the plan.
    Later(usize),
    Nothing,
}

fn is_part(id: &str) -> bool {
    id.starts_with("DA_Component_")
}

/// How many places an item takes.
fn places(id: &str) -> usize {
    if is_gloves(id) { PLACES } else { 1 }
}

/// Good items for a champion besides those that the comp gives it: first the
/// ones that its guide names, then those that suit the champion in general.
pub fn replacements(names: &Names, comp: Option<&Comp>, champion: usize) -> Vec<String> {
    let kit = |comp: &Comp| {
        let spots = comp.board.iter().filter(|spot| spot.champion == champion);
        let best: Vec<String> = spots.flat_map(|spot| spot.items.clone()).collect();
        let others = comp.other.iter().filter(|kit| kit.champion == champion);
        let others: Vec<String> = others.flat_map(|kit| kit.items.clone()).collect();
        (best, others)
    };
    let (best, named) = comp.map(kit).unwrap_or_default();
    let best: Vec<&str> = best.iter().map(|id| names.plain(id)).collect();
    let mut found: Vec<String> = Vec::new();
    for id in named.iter().chain(&names.champions[champion].good) {
        let id = names.plain(id);
        let new = !best.contains(&id) && !found.iter().any(|one| one == id);
        if new && names.recipes.contains_key(id) {
            found.push(id.to_owned());
        }
    }
    found
}

/// Items that come back together were on one champion, which was sold or lost
/// them to a remover. Takes them off and returns them. `sure` says that there is
/// another sign of that: without one a single item may as well be new.
pub fn undress(units: &mut [Unit], before: &Held, now: &Held, sure: bool) -> Vec<String> {
    let mut new = now.clone();
    for (id, count) in &mut new {
        *count = count.saturating_sub(before.get(id).copied().unwrap_or(0));
    }
    let mut dressed: Vec<&mut Unit> = units.iter_mut().collect();
    dressed.retain(|unit| {
        let whole = unit.items.iter().any(|id| !is_part(id));
        whole && unit.items.len() > 1 || sure && !unit.items.is_empty()
    });
    dressed.sort_by_key(|unit| Reverse(unit.items.len()));
    let mut found = Vec::new();
    for unit in dressed {
        let mut left = new.clone();
        let all = unit.items.iter().all(|id| {
            let count = left.get_mut(id).filter(|count| **count > 0);
            count.map(|count| *count -= 1).is_some()
        });
        if all {
            new = left;
            found.append(&mut unit.items);
        }
    }
    found
}

/// A component that waits for a second one.
#[derive(Clone, Debug)]
pub struct Part {
    pub id: String,
    /// Whom the advice named for it.
    pub to: Option<usize>,
    pub since: Instant,
}

/// A finished item that somebody wears since the last fight began.
#[derive(Clone, Debug)]
pub struct Worn {
    pub item: String,
    /// Its components when those were seen to go.
    pub parts: Option<[String; 2]>,
    pub to: Option<usize>,
    pub since: Instant,
}

/// Items that went from the bench to champions after the last fight began. The
/// client writes the board down only when the next one starts.
#[derive(Default)]
pub struct Placed {
    pub parts: Vec<Part>,
    pub finished: Vec<Worn>,
}

/// A duplicator that is back so soon was only moved around.
pub const MOVED: Duration = Duration::from_secs(4);
/// The same for a component. A finished item that is back is always the same.
const BACK: Duration = Duration::from_secs(8);

impl Placed {
    /// Compares the bench with how it was before. `meant` tells whom the advice
    /// names for something on the bench.
    pub fn see(
        &mut self,
        before: &Held,
        now: &Held,
        names: &Names,
        meant: impl Fn(&str) -> Option<usize>,
        time: Instant,
    ) {
        let count = |held: &Held, id: &str| held.get(id).copied().unwrap_or(0);
        for id in now.keys() {
            for _ in count(before, id)..count(now, id) {
                self.back(id, time);
            }
        }
        for id in before.keys() {
            for _ in count(now, id)..count(before, id) {
                self.gone(id, names, meant(id), time);
            }
        }
    }

    /// Two components in a row become an item, as they went to one champion.
    fn gone(&mut self, id: &str, names: &Names, to: Option<usize>, since: Instant) {
        if names.kind(id) == Some(Kind::Remover) {
            return;
        }
        if !is_part(id) {
            self.finished.push(Worn {
                item: id.to_owned(),
                parts: None,
                to,
                since,
            });
            return;
        }
        let made = self.parts.last().and_then(|first| {
            let same = first.to.is_none() || to.is_none() || first.to == to;
            same.then(|| names.made_of(&first.id, id)).flatten()
        });
        if let Some(item) = made
            && let Some(first) = self.parts.pop()
        {
            self.finished.push(Worn {
                item: item.to_owned(),
                parts: Some([first.id, id.to_owned()]),
                to: first.to.or(to),
                since,
            });
        } else {
            self.parts.push(Part {
                id: id.to_owned(),
                to,
                since,
            });
        }
    }

    fn back(&mut self, id: &str, time: Instant) {
        let recent = |since: Instant| time.duration_since(since) < BACK;
        let part = |part: &Part| part.id == id && recent(part.since);
        if let Some(at) = self.parts.iter().rposition(part) {
            self.parts.remove(at);
            return;
        }
        let item = self.finished.iter().rposition(|one| {
            let mut parts = one.parts.iter().flatten();
            one.item == id || recent(one.since) && parts.any(|part| part == id)
        });
        let Some(at) = item else { return };
        let one = self.finished.remove(at);
        if let Some([first, second]) = one.parts.filter(|_| one.item != id) {
            self.parts.push(Part {
                id: if first == id { second } else { first },
                to: one.to,
                since: one.since,
            });
        }
    }
}

type Counts<'a> = BTreeMap<&'a str, u8>;

fn count(from: &Counts, id: &str) -> u8 {
    from.get(id).copied().unwrap_or(0)
}

/// Takes one out of the counted things.
fn take(from: &mut Counts, id: &str) -> bool {
    match from.get_mut(id) {
        Some(count) if *count > 0 => {
            *count -= 1;
            true
        }
        _ => false,
    }
}

/// Components on champions, one each. Without a champion it is not known whose.
type Halves<'a> = Vec<(Option<usize>, &'a str)>;

/// A component that this champion holds, as far as it is known.
fn half_of(halves: &Halves, champion: usize, part: &str) -> Option<usize> {
    let mut all = halves.iter();
    all.position(|(on, id)| *id == part && on.is_none_or(|on| on == champion))
}

/// Everything that the player has, by the ids of the plain items.
#[derive(Clone)]
struct Stock<'a> {
    worn: Counts<'a>,
    /// On the bench.
    held: Counts<'a>,
    /// Components that wait on a champion. Nobody else can use them.
    single: Halves<'a>,
    /// Those that were given to somebody after the last look at the board.
    fresh: Halves<'a>,
    /// Radiant items on the bench by the id of the plain ones.
    radiant: BTreeMap<&'a str, &'a str>,
}

impl Stock<'_> {
    /// The id that an item on the bench really has.
    fn real<'b>(&'b self, id: &'b str) -> &'b str {
        self.radiant.get(id).copied().unwrap_or(id)
    }

    /// Whether both components lie on the bench.
    fn has_both(&self, [first, second]: &[String; 2]) -> bool {
        let least = 1 + u8::from(first == second);
        count(&self.held, first) >= least && count(&self.held, second) >= least
    }

    /// Whether the champion holds one component and the other one is there.
    fn has_half(&self, [first, second]: &[String; 2], champion: usize) -> bool {
        let half = |part: &str| {
            half_of(&self.fresh, champion, part).is_some()
                || half_of(&self.single, champion, part).is_some()
        };
        let pair = |one, two| count(&self.held, one) > 0 && half(two);
        pair(first, second) || pair(second, first)
    }

    fn can_build(&self, recipe: &[String; 2], champion: usize) -> bool {
        self.has_both(recipe) || self.has_half(recipe, champion)
    }

    /// Components that a champion wears and that no item was made of yet. Each
    /// one is in the way of a finished item.
    fn open(&self, champion: usize) -> usize {
        let on = |halves: &Halves| {
            let same = halves.iter().filter(|(on, _)| *on == Some(champion));
            same.count()
        };
        on(&self.single).abs_diff(on(&self.fresh))
    }

    /// Takes a component off the champion.
    fn take_half(&mut self, part: &str, champion: usize) -> bool {
        for halves in [&mut self.fresh, &mut self.single] {
            if let Some(at) = half_of(halves, champion, part) {
                halves.remove(at);
                return true;
            }
        }
        false
    }

    /// Uses the components up. What the champion holds is of no other use.
    fn take_parts(&mut self, recipe: &[String; 2], champion: usize) {
        let [first, second] = recipe;
        for (one, two) in [(first, second), (second, first)] {
            if count(&self.held, one) > 0 && self.take_half(two, champion) {
                take(&mut self.held, one);
                return;
            }
        }
        if self.has_both(recipe) {
            take(&mut self.held, first);
            take(&mut self.held, second);
        }
    }

    /// Whether an item was finished since the last fight on somebody who had one
    /// half of it. Uses both up.
    fn take_finished(&mut self, [first, second]: &[String; 2]) -> bool {
        for (one, two) in [(first, second), (second, first)] {
            let fresh = self.fresh.iter().enumerate();
            let mut fresh = fresh.filter(|(_, (_, id))| id == one);
            let found = fresh.find_map(|(at, (to, _))| {
                let mut single = self.single.iter();
                let half = single
                    .position(|(on, id)| id == two && (to.is_none() || on.is_none() || on == to));
                Some((at, half?))
            });
            if let Some((at, half)) = found {
                self.fresh.remove(at);
                self.single.remove(half);
                return true;
            }
        }
        false
    }
}

/// An item to make.
struct Goal {
    item: String,
    champion: usize,
    /// It is one of those on the final board.
    is_planned: bool,
}

/// Takes the same item out of the plan, where it waits for somebody else. It
/// comes back when the one who holds it is sold.
fn borrow(plan: &mut Vec<(String, usize)>, item: &str, names: &Names) -> bool {
    let found = plan.iter().position(|(id, _)| names.plain(id) == item);
    found.map(|at| plan.remove(at)).is_some()
}

/// How many more items each champion can take.
type Room = BTreeMap<usize, usize>;

/// Item advice in the making.
struct Draft<'a> {
    found: Items,
    stock: Stock<'a>,
    missing: Vec<(&'a [String; 2], usize)>,
    /// What the items at hand do to the enemy.
    effects: Vec<Effect>,
    room: Room,
}

/// An item that a component finishes: its place among those to come, who gets
/// it, and its id.
pub type PartUse = (usize, usize, String);
/// Champions that wait for a component, with the place of the item.
pub type Waiting = Vec<(usize, usize)>;

impl Items {
    /// Whom the advice names for something on the bench.
    pub fn meant(&self, id: &str, names: &Names) -> Option<usize> {
        let mut builds = self.builds.iter();
        let build = builds.find(|one| {
            let mut parts = names.recipes.get(&one.item).into_iter().flatten();
            if one.ready {
                one.item == id
            } else {
                parts.any(|part| part == id)
            }
        });
        let mut gives = self.gives.iter();
        let mut give = || gives.find(|one| one.item == id && one.cause != Cause::Full);
        build
            .map(|one| one.champion)
            .or_else(|| give().and_then(|one| one.champion))
    }
}

impl<'a> Facts<'a> {
    /// The board of the last fight without those that were sold since.
    pub fn here(&self) -> impl Iterator<Item = &'a Unit> {
        let (units, names, hand) = (self.units, self.names, self.hand);
        let mut units = units.iter();
        std::iter::from_fn(move || {
            units.find(|unit| names.by_id(&unit.id).is_none_or(|at| hand.has(at)))
        })
    }

    fn stock(&self) -> Stock<'a> {
        let mut stock = Stock {
            worn: Counts::new(),
            held: Counts::new(),
            single: Halves::new(),
            fresh: Halves::new(),
            radiant: BTreeMap::new(),
        };
        let names = self.names;
        for unit in self.here() {
            let on = names.by_id(&unit.id);
            for id in &unit.items {
                if is_part(id) {
                    stock.single.push((on, id));
                } else {
                    // It may wait there until the right champion comes.
                    *stock.worn.entry(names.plain(id)).or_default() += 1;
                }
            }
        }
        for one in &self.placed.finished {
            *stock.worn.entry(names.plain(&one.item)).or_default() += 1;
        }
        let fresh = self.placed.parts.iter();
        stock.fresh.extend(fresh.map(|part| (part.to, &*part.id)));
        for (id, count) in self.items.into_iter().flatten() {
            let plain = names.plain(id);
            *stock.held.entry(plain).or_default() += count;
            if plain != id {
                stock.radiant.insert(plain, id);
            }
        }
        stock
    }

    /// The items of the comp, or without one those that suit the strongest
    /// champions on the board. The most important first.
    fn wanted(&self, comp: Option<&Comp>) -> Vec<(String, usize)> {
        let kits: Vec<(usize, Vec<String>)> = if let Some(comp) = comp {
            let mut spots: Vec<_> = comp.board.iter().collect();
            spots.sort_by_key(|spot| {
                let carry = comp.carry == Some(spot.champion);
                Reverse((carry, spot.items.len()))
            });
            let kits = spots.into_iter();
            kits.map(|spot| (spot.champion, spot.items.clone()))
                .collect()
        } else {
            let known = self.here();
            let known = known.filter_map(|unit| Some((self.names.by_id(&unit.id)?, unit)));
            let mut known: Vec<_> = known.collect();
            known.sort_by_key(|(at, unit)| {
                let cost = self.names.champions[*at].cost;
                Reverse((unit.worn(), unit.stars, cost))
            });
            let kits = known.into_iter().take(2).map(|(at, _)| {
                let good = self.names.champions[at].good.iter();
                let good = good.filter(|id| self.names.recipes.contains_key(*id));
                (at, good.take(3).cloned().collect())
            });
            kits.collect()
        };
        let kits = kits.into_iter();
        let mut wanted: Vec<(String, usize)> = kits
            .flat_map(|(at, items)| items.into_iter().map(move |item| (item, at)))
            .collect();
        // The one item that the comp is about may stand on no board.
        if let Some(comp) = comp
            && let Some(core) = &comp.core
            && self.names.recipes.contains_key(core)
            && wanted.iter().all(|(item, _)| item != core)
            && let Some(champion) = self.wearer(comp, core).or_else(|| self.idle(comp, core))
        {
            wanted.insert(0, (core.clone(), champion));
        }
        wanted
    }

    /// What to make, in this order: whatever a component on somebody is good
    /// for, then what the guide begins with, then the items of the plan. Nobody
    /// takes a component off again, so it is best finished where it is.
    fn to_make(&self, comp: Option<&Comp>, stock: &mut Stock<'a>) -> Vec<Goal> {
        let names = self.names;
        let mut plan = self.wanted(comp);
        let goal = |plan: &mut Vec<(String, usize)>, item: &str, champion| Goal {
            is_planned: borrow(plan, item, names),
            item: item.to_owned(),
            champion,
        };
        let mut first: Vec<Goal> = Vec::new();
        let is_early = self.level.is_some_and(|level| level <= EARLY);
        for kit in comp
            .filter(|_| is_early)
            .into_iter()
            .flat_map(|comp| &comp.early)
        {
            for item in kit.items.iter().map(|id| names.plain(id)) {
                let has_owner = plan
                    .iter()
                    .any(|(id, at)| names.plain(id) == item && self.hand.has(*at));
                if self.hand.has(kit.champion) && !has_owner && names.recipes.contains_key(item) {
                    first.push(goal(&mut plan, item, kit.champion));
                }
            }
        }
        // Nobody saw where a component went: to somebody who is there and who
        // has the best use for it.
        let needs = |item: &str, part: &str| {
            let recipe = names.recipes.get(names.plain(item));
            recipe.is_some_and(|recipe| recipe.iter().any(|one| one == part))
        };
        let mut own: Vec<(usize, &Unit)> = self
            .here()
            .filter_map(|unit| Some((names.by_id(&unit.id)?, unit)))
            .collect();
        own.sort_by_key(|(at, unit)| Reverse((unit.worn(), unit.stars, names.champions[*at].cost)));
        for (on, part) in stock.fresh.iter_mut().filter(|(on, _)| on.is_none()) {
            let early = first.iter().map(|one| (&one.item, one.champion));
            let later = plan.iter().map(|(item, at)| (item, *at));
            let mut all = early.chain(later);
            let named = all.find(|(item, at)| self.hand.has(*at) && needs(item, part));
            let good = || {
                let uses = |at: usize| {
                    let mut good = names.champions[at].good.iter();
                    good.any(|item| needs(item, part))
                };
                own.iter().map(|(at, _)| *at).find(|at| uses(*at))
            };
            *on = named.map(|(_, at)| at).or_else(good);
        }
        let mut halves: Vec<Goal> = Vec::new();
        for (on, part) in stock.single.iter().chain(&stock.fresh) {
            let Some(champion) = *on else { continue };
            let is_known = |(item, at): (&String, usize)| at == champion && needs(item, part);
            let early = first.iter().map(|one| (&one.item, one.champion));
            let later = plan.iter().map(|(item, at)| (item, *at));
            let done = halves.iter().map(|one| (&one.item, one.champion));
            if early.chain(later).chain(done).any(is_known) {
                continue;
            }
            let kits = comp.into_iter().flat_map(|comp| &comp.early);
            let kits = kits.filter(|kit| kit.champion == champion);
            let kits = kits.flat_map(|kit| kit.items.iter().cloned());
            let mut all = kits.chain(replacements(names, comp, champion));
            if let Some(item) = all.find(|item| needs(item, part)) {
                let item = names.plain(&item).to_owned();
                halves.push(goal(&mut plan, &item, champion));
            }
        }
        let plan = plan.into_iter().map(|(item, champion)| Goal {
            item,
            champion,
            is_planned: true,
        });
        let mut all: Vec<Goal> = halves.into_iter().chain(first).chain(plan).collect();
        let waits = |goal: &Goal| {
            let mut parts = stock.single.iter().chain(&stock.fresh);
            parts.any(|(on, part)| *on == Some(goal.champion) && needs(&goal.item, part))
        };
        all.sort_by_key(|goal| !waits(goal));
        all
    }

    /// Good items for a champion that do not repeat an effect. Champions of the
    /// comp may have one by themselves; only the guide itself may double that.
    fn choices(&self, comp: Option<&Comp>, champion: usize, effects: &[Effect]) -> Vec<String> {
        let names = self.names;
        let own = self.here().map(|unit| &*unit.id);
        let planned = comp.into_iter().flat_map(|comp| &comp.board);
        let planned = planned.map(|spot| &*names.champions[spot.champion].id);
        let team: Vec<Effect> = own
            .chain(planned)
            .filter_map(|id| names.effect(id))
            .collect();
        let mut found = replacements(names, comp, champion);
        found.retain(|id| {
            let effect = names.effect(id);
            effect.is_none_or(|one| !effects.contains(&one) && !team.contains(&one))
        });
        found
    }

    /// Who should get an item. Several champions are finished one after the
    /// other, so if it is good for more than one, it goes to the one that has the
    /// most already. The carry gets what the guide says.
    fn one_first(
        &self,
        comp: Option<&Comp>,
        id: &str,
        champion: usize,
        room: &Room,
        builds: &[Build],
    ) -> usize {
        let names = self.names;
        let carry = comp.and_then(|comp| comp.carry);
        if carry == Some(champion) {
            return champion;
        }
        let id = names.plain(id);
        let is_here = self.hand.has(champion);
        let left = |at: usize| match room.get(&at) {
            Some(left) => *left,
            None => self.room(comp, at),
        };
        let planned = |at: usize| {
            let mut spots = comp.into_iter().flat_map(|comp| &comp.board);
            comp.is_none() || spots.any(|spot| spot.champion == at && !spot.items.is_empty())
        };
        // What weakens the enemy works with everybody who deals that damage. The
        // guide has a reason to give it to somebody else.
        let weakens = names.effect(id).is_some() && !(comp.is_some() && is_here);
        let likes = |at: usize| {
            self.suits(at, id) || weakens && names.role_fit(at, id).is_some_and(|fit| fit >= 4)
        };
        let has_it = |at: usize| {
            let mut worn = self.here().filter(|unit| names.by_id(&unit.id) == Some(at));
            let worn = worn.any(|unit| unit.items.iter().any(|item| names.plain(item) == id));
            let mut builds = builds.iter();
            worn || builds.any(|one| one.champion == at && names.plain(&one.item) == id)
        };
        let key = |at: usize| (PLACES - left(at).min(PLACES), carry == Some(at));
        let own = self.here().filter_map(|unit| names.by_id(&unit.id));
        let later = carry.filter(|at| self.hand.has(*at) || !is_here);
        let best = own.chain(later).filter(|at| {
            *at != champion && left(*at) > 0 && planned(*at) && likes(*at) && !has_it(*at)
        });
        best.max_by_key(|at| key(*at))
            .filter(|at| key(*at) > key(champion))
            .unwrap_or(champion)
    }

    /// Goes through the items that the comp wants.
    fn draft(&self, comp: Option<&Comp>) -> Draft<'a> {
        let names = self.names;
        let mut stock = self.stock();
        let mut effects: Vec<Effect> = stock
            .worn
            .keys()
            .chain(stock.held.keys())
            .filter_map(|id| names.effect(id))
            .collect();
        let mut found = Items::default();
        let mut missing: Vec<(&[String; 2], usize)> = Vec::new();
        let mut room = Room::new();
        let fill = |room: &mut Room, at: usize, id: &str| {
            let left = room.entry(at).or_insert_with(|| self.room(comp, at));
            *left = left.saturating_sub(places(id));
        };
        for goal in self.to_make(comp, &mut stock) {
            let (item, champion) = (goal.item, goal.champion);
            let counts = usize::from(goal.is_planned);
            let id = names.plain(&item);
            if take(&mut stock.worn, id) {
                found.covered += counts;
                continue;
            }
            // Three items are enough, whatever the guide says.
            let left = room
                .entry(champion)
                .or_insert_with(|| self.room(comp, champion));
            let left = *left;
            if left == 0 {
                continue;
            }
            if count(&stock.held, id) > 0 {
                // It waits for the place, or goes to somebody else.
                if !self.takes(comp, &stock, &room, champion, id) {
                    continue;
                }
                take(&mut stock.held, id);
                found.covered += counts;
                let to = self.one_first(comp, id, champion, &room, &found.builds);
                let is_free = self.takes(comp, &stock, &room, to, id);
                let to = if is_free { to } else { champion };
                fill(&mut room, to, id);
                found.builds.push(Build {
                    item: stock.real(id).to_owned(),
                    champion: to,
                    ready: true,
                    why: Pick::Best,
                    others: Vec::new(),
                });
                continue;
            }
            // Somebody has this effect already, and a second one adds nothing.
            let done = names.effect(id).filter(|one| effects.contains(one));
            let best = done.is_none() && names.recipes.contains_key(id);
            let (why, mut choices) = if best {
                (Pick::Best, vec![id.to_owned()])
            } else {
                let mut choices = self.choices(comp, champion, &effects);
                let twice = |id: &String| {
                    let mut builds = found.builds.iter();
                    builds.any(|one| one.champion == champion && one.item == *id)
                };
                choices.retain(|id| !twice(id));
                (done.map_or(Pick::Parts, Pick::Has), choices)
            };
            // Thief's Gloves need all places.
            choices.retain(|id| places(id) <= left);
            if choices.iter().any(|id| take(&mut stock.worn, id)) {
                found.covered += counts;
                continue;
            }
            let choices = choices.iter();
            let choices: Vec<_> = choices
                .filter_map(|id| names.recipes.get_key_value(id))
                .collect();
            // Finished just now on a champion that had one half of it.
            let new = choices
                .iter()
                .find(|(_, recipe)| stock.take_finished(recipe));
            if let Some((id, _)) = new {
                found.covered += counts;
                effects.extend(names.effect(id));
                continue;
            }
            let ready = choices.iter();
            let ready = ready.filter(|(_, recipe)| stock.can_build(recipe, champion));
            let ready: Vec<_> = ready.copied().collect();
            if let Some((id, recipe)) = ready.first() {
                // What somebody holds already is finished there.
                let to = if stock.has_half(recipe, champion) {
                    champion
                } else {
                    self.one_first(comp, id, champion, &room, &found.builds)
                };
                stock.take_parts(recipe, champion);
                found.covered += counts;
                fill(&mut room, to, id);
                effects.extend(names.effect(id));
                let same = to == champion;
                let others = ready[1..].iter().take(if same { CHOICES } else { 0 });
                found.builds.push(Build {
                    item: (*id).clone(),
                    champion: to,
                    ready: false,
                    why: if same { why } else { Pick::Parts },
                    others: others.map(|(id, _)| (*id).clone()).collect(),
                });
            } else if let Some((_, recipe)) = choices.first() {
                missing.push((*recipe, champion));
            }
        }
        // What can be built comes first, whatever its place in the guide.
        let mut waits = Room::new();
        missing.retain(|(_, champion)| {
            let count = waits.entry(*champion).or_default();
            *count += 1;
            *count <= room[champion]
        });
        Draft {
            found,
            stock,
            missing,
            effects,
            room,
        }
    }

    /// How many finished items a champion can still take, as far as it is known.
    pub fn room(&self, comp: Option<&Comp>, champion: usize) -> usize {
        let same = |unit: &&Unit| self.names.by_id(&unit.id) == Some(champion);
        let worn = self.here().filter(same).map(|unit| {
            let parts = unit.items.iter().filter(|id| is_part(id)).count();
            unit.worn() - parts.min(unit.worn())
        });
        let worn = worn.max().unwrap_or(0);
        // What left the bench since the last fight is where the advice wanted it,
        // or else where it belongs.
        let new = self.placed.finished.iter().filter(|one| {
            if matches!(self.names.kind(&one.item), Some(Kind::Duplicator(_))) {
                return false;
            }
            let usual = || self.use_of(comp?, &one.item)?.champion;
            one.to.or_else(usual) == Some(champion)
        });
        let new: usize = new.map(|one| places(&one.item)).sum();
        // So is the second half of an item.
        let halves = self.here().filter(same).flat_map(|unit| &unit.items);
        let halves = halves.filter(|id| is_part(id)).count();
        let parts = self.placed.parts.iter();
        let parts = parts.filter(|part| part.to == Some(champion)).count();
        PLACES.saturating_sub(worn + new + halves.min(parts))
    }

    /// Whether a champion can put on a finished item right now. `room` knows
    /// more than the board once other items were given away.
    fn takes(
        &self,
        comp: Option<&Comp>,
        stock: &Stock,
        room: &Room,
        champion: usize,
        id: &str,
    ) -> bool {
        let left = room.get(&champion).copied();
        let left = left.unwrap_or_else(|| self.room(comp, champion));
        left >= places(id) + stock.open(champion)
    }

    /// The same before anything was given away.
    pub fn can_take(&self, comp: Option<&Comp>, champion: usize, id: &str) -> bool {
        self.takes(comp, &self.stock(), &Room::new(), champion, id)
    }

    /// How many items of the comp are there.
    pub fn covered(&self, comp: &Comp) -> usize {
        self.draft(Some(comp)).found.covered
    }

    pub fn items(&self, comp: Option<&Comp>) -> Items {
        let mut draft = self.draft(comp);
        if let Some(build) = self.with_tools(comp, &draft) {
            let recipe = &self.names.recipes[&build.item];
            draft.stock.take_parts(recipe, build.champion);
            draft.found.builds.push(build);
        }
        // Nothing of the best fits together: a good one may.
        if draft.found.builds.is_empty() {
            draft.found.builds.extend(self.instead(comp, &draft));
        }
        let Draft {
            mut found,
            stock,
            missing,
            room,
            ..
        } = draft;
        // What only has to be put on takes no thinking. Then one champion after
        // the other.
        let order: Vec<usize> = found.builds.iter().map(|one| one.champion).collect();
        found.builds.sort_by_key(|one| {
            let place = order.iter().position(|at| *at == one.champion);
            (!one.ready, place)
        });
        found.builds.truncate(BUILDS);
        let next = self.to_find(comp, &stock, &missing);
        (found.next, found.next_for) = next.into_iter().unzip();
        found.gives = self.gives(comp, &stock, room);
        found
    }

    /// Components to look for: those that finish an item with one at hand, or
    /// else the one that is of use for most of the items to come.
    fn to_find(
        &self,
        comp: Option<&Comp>,
        stock: &Stock,
        missing: &[(&[String; 2], usize)],
    ) -> Vec<(String, usize)> {
        let mut left = stock.clone();
        let mut has =
            |id: &str, champion: usize| left.take_half(id, champion) || take(&mut left.held, id);
        let mut found: Vec<(String, usize)> = Vec::new();
        for ([first, second], champion) in missing {
            let other = match (has(first, *champion), has(second, *champion)) {
                (true, false) => second,
                (false, true) => first,
                _ => continue,
            };
            if found.len() < COMPONENTS && found.iter().all(|(id, _)| id != other) {
                found.push((other.clone(), *champion));
            }
        }
        if found.is_empty() {
            let best = self.most_useful(comp, missing);
            found.extend(best.and_then(|id| {
                let mut all = missing.iter();
                let (_, champion) = all.find(|(recipe, _)| recipe.contains(&id))?;
                Some((id, *champion))
            }));
        }
        found
    }

    /// The component that most of the missing items need. What else is good for
    /// the champion that comes first counts as well.
    fn most_useful(
        &self,
        comp: Option<&Comp>,
        missing: &[(&[String; 2], usize)],
    ) -> Option<String> {
        let (_, champion) = missing.first()?;
        let good = self.names.champions[*champion].good.iter();
        let good = good.filter_map(|id| self.names.recipes.get(id));
        let good: Vec<&[String; 2]> = good.collect();
        let carousel = comp.map_or(&[][..], |comp| &comp.carousel);
        let worth = |id: &String| {
            let now = missing.iter().filter(|(recipe, _)| recipe.contains(id));
            let later = good.iter().filter(|recipe| recipe.contains(id));
            // The guide has an order of its own.
            let place = carousel.iter().position(|other| other == id);
            let place = place.map_or(0, |at| 3_usize.saturating_sub(at));
            2 * now.count() + later.count() + place
        };
        let next = missing.iter().take(NEXT_ITEMS);
        let next = next.flat_map(|(recipe, _)| recipe.iter());
        next.min_by_key(|id| Reverse(worth(id))).cloned()
    }

    /// What a component would be for: the place of the item among those to come,
    /// its champion and the item, if it can be finished with one at hand, and
    /// everybody who waits for the component, with the place of the item.
    pub fn uses_of_part(&self, comp: Option<&Comp>, part: &str) -> (Option<PartUse>, Waiting) {
        let Draft { stock, missing, .. } = self.draft(comp);
        let recipes = &self.names.recipes;
        let mut left = stock;
        let mut now = None;
        let mut waiting = Vec::new();
        for (place, (recipe, champion)) in missing.iter().enumerate() {
            let [first, second] = *recipe;
            let other = match part {
                _ if part == first => second,
                _ if part == second => first,
                _ => continue,
            };
            waiting.push((*champion, place));
            let has = left.take_half(other, *champion) || take(&mut left.held, other);
            if has && now.is_none() {
                let item = recipes.iter().find(|(_, one)| one == recipe);
                now = item.map(|(id, _)| (place, *champion, id.clone()));
            }
        }
        (now, waiting)
    }

    /// The component on the bench that is worth keeping most, with a champion
    /// at hand that can wear it until its other half comes.
    pub fn to_keep(
        &self,
        comp: Option<&Comp>,
        builds: &[Build],
    ) -> Option<(String, Option<usize>)> {
        let is_used = |part: &String| {
            let mut recipes = builds.iter().filter_map(|one| {
                let recipe = self.names.recipes.get(&one.item)?;
                (!one.ready).then_some(recipe)
            });
            recipes.any(|recipe| recipe.contains(part))
        };
        let held = self.items.into_iter().flat_map(Held::keys);
        let held = held.filter(|id| is_part(id) && !is_used(id));
        let all = held.filter_map(|part| {
            let (_, waiting) = self.uses_of_part(comp, part);
            let first = waiting.iter().map(|(_, place)| *place).min()?;
            let mut owned = waiting.iter().map(|(champion, _)| *champion);
            let owned = owned.find(|champion| self.hand.has(*champion));
            Some(((waiting.len(), Reverse(first)), part, owned))
        });
        let best = all.max_by_key(|(worth, ..)| *worth);
        best.map(|(_, part, champion)| (part.clone(), champion))
    }

    /// Good items that the components at hand make for a champion that still
    /// lacks one.
    fn instead(&self, comp: Option<&Comp>, draft: &Draft) -> Option<Build> {
        let (stock, names) = (&draft.stock, self.names);
        let missing = draft.missing.iter().map(|(_, champion)| (*champion, false));
        // Then whoever holds a component already. Once the plan has all that it
        // needs, everybody else is welcome to the rest.
        let is_done = draft.missing.is_empty();
        let own = self.here().filter_map(|unit| {
            let at = names.by_id(&unit.id)?;
            let holds = unit.items.iter().any(|id| is_part(id));
            let cost = names.champions[at].cost;
            (holds || is_done).then_some((holds, unit.items.len(), unit.stars, cost, at))
        });
        let mut own: Vec<_> = own.collect();
        own.sort_unstable_by_key(|one| Reverse(*one));
        let own = own.into_iter().map(|one| (one.4, !is_done));
        missing.chain(own).find_map(|(champion, only_half)| {
            let known = draft.room.get(&champion).copied();
            if known.unwrap_or_else(|| self.room(comp, champion)) == 0 {
                return None;
            }
            let choices = self.choices(comp, champion, &draft.effects).into_iter();
            let mut choices = choices.filter(|id| {
                let recipe = &names.recipes[id];
                stock.has_half(recipe, champion) || !only_half && stock.has_both(recipe)
            });
            Some(Build {
                item: choices.next()?,
                champion,
                ready: false,
                why: Pick::Parts,
                others: choices.take(CHOICES).collect(),
            })
        })
    }

    /// The best use of a spatula or a pan that the comp does not wait for.
    fn with_tools(&self, comp: Option<&Comp>, draft: &Draft) -> Option<Build> {
        let stock = &draft.stock;
        let is_tool = |id: &String| TOOLS.contains(&&**id);
        let mut missing = draft.missing.iter().flat_map(|(recipe, _)| *recipe);
        if missing.any(is_tool) || TOOLS.iter().all(|id| count(&stock.held, id) == 0) {
            return None;
        }
        let build = |item: &str, champion, why| Build {
            item: item.to_owned(),
            champion,
            ready: false,
            why,
            others: Vec::new(),
        };
        let mut team = self.names.recipes.iter();
        let team = team.find_map(|(id, recipe)| {
            if !id.starts_with(TEAM) {
                return None;
            }
            let champion = match comp {
                Some(comp) => self.idle(comp, id)?,
                None => self.names.by_id(&self.here().next()?.id)?,
            };
            let there = stock.can_build(recipe, champion);
            there.then(|| build(id, champion, Pick::Team))
        });
        if team.is_some() {
            return team;
        }
        let comp = comp?;
        self.good_emblems(comp).into_iter().find_map(|one| {
            let recipe = self.names.recipes.get(&one.item)?;
            let champion = one.champion.or_else(|| self.idle(comp, &one.item))?;
            let there = stock.can_build(recipe, champion);
            there.then(|| build(&one.item, champion, Pick::Emblem(one.cause)))
        })
    }

    /// Who should get the finished things that are left on the bench.
    fn gives(&self, comp: Option<&Comp>, stock: &Stock, mut room: Room) -> Vec<Use> {
        let left = stock.held.iter();
        let left = left.filter(|(id, count)| {
            let is_remover = self.names.kind(id) == Some(Kind::Remover);
            **count > 0 && !is_part(id) && !is_remover
        });
        let mut found: Vec<Use> = left
            .filter_map(|(id, _)| self.give(comp, stock.real(id), stock, &mut room))
            .collect();
        found.sort_by(|a, b| b.worth.total_cmp(&a.worth));
        found.truncate(GIVES);
        found
    }

    fn give(&self, comp: Option<&Comp>, id: &str, stock: &Stock, room: &mut Room) -> Option<Use> {
        let found = |champion, cause, worth| Use {
            item: id.to_owned(),
            champion: Some(champion),
            cause,
            worth,
        };
        if let Some(Kind::Duplicator(limit)) = self.names.kind(id) {
            let (champion, stars, missing) = self.to_copy(comp, limit)?;
            let cost = self.names.champions[champion].cost;
            let there = self.duplicators(cost).map_or(0, |(_, count)| count);
            let now = missing <= there;
            let key = self.key(comp, limit).filter(|_| stars == 2);
            let cause = if let Some((_, opens, _)) = key.filter(|(at, ..)| *at == champion) {
                Cause::Opens {
                    champion: opens,
                    now,
                }
            } else if now {
                Cause::Copies(stars)
            } else {
                Cause::Last(stars)
            };
            return Some(found(champion, cause, 1.0));
        }
        let has_room = |champion: usize| self.takes(comp, stock, room, champion, id);
        let mut planned = comp.and_then(|comp| {
            let mut found = self.use_of(comp, id)?;
            found.champion = found.champion.or_else(|| self.idle(comp, id));
            found.champion.is_some_and(has_room).then_some(found)
        });
        // Emblems and artifacts of the guide are for one champion only.
        let is_usual = self.names.recipes.contains_key(self.names.plain(id));
        if let Some(found) = &mut planned
            && self.names.trait_of(id).is_none()
            && (is_usual || found.cause == Cause::Suits)
            && let Some(champion) = found.champion
        {
            let to = self.one_first(comp, id, champion, room, &[]);
            if to != champion && has_room(to) {
                (found.champion, found.cause) = (Some(to), Cause::Suits);
            }
        }
        // An artifact is made for a few champions and wasted on the others, so
        // it waits for its owner. Anything else is better worn than kept.
        let is_artifact = self.names.trait_of(id).is_none()
            && !self.names.recipes.contains_key(self.names.plain(id));
        let owner = || {
            let best = comp.and_then(|comp| self.use_of(comp, id)?.champion);
            let mut own = self.here();
            best.or_else(|| {
                own.find_map(|unit| {
                    let champion = self.names.by_id(&unit.id)?;
                    self.suits(champion, id).then_some(champion)
                })
            })
        };
        let owner = is_artifact.then(owner).flatten();
        // Nobody in the comp, but somebody who fights now, or who will.
        let one = planned.or_else(|| {
            let board = || comp.into_iter().flat_map(|comp| &comp.board);
            let own = self.here().filter_map(|unit| {
                let champion = self.names.by_id(&unit.id)?;
                Some((champion, unit.stars, unit.items.len()))
            });
            let later = board().map(|spot| (spot.champion, 0, 0));
            let all = own.chain(later).filter_map(|(champion, stars, worn)| {
                let fit = self.fit_of(champion, id);
                let is_planned = board().any(|spot| spot.champion == champion);
                let fits = if owner.is_some() {
                    self.suits(champion, id)
                } else {
                    fit > 0
                };
                (fits && has_room(champion)).then(|| {
                    let cost = self.names.champions[champion].cost;
                    // One champion after the other.
                    let here = (stars > 0, fit, is_planned, worn, stars, cost);
                    (here, champion)
                })
            });
            let Some((_, champion)) = all.max() else {
                return Some(found(owner?, Cause::Full, 0.4));
            };
            let cause = if self.suits(champion, id) {
                Cause::Suits
            } else {
                Cause::Room
            };
            Some(found(champion, cause, 0.5))
        })?;
        if let Some(champion) = one.champion {
            let left = room
                .entry(champion)
                .or_insert_with(|| self.room(comp, champion));
            *left = left.saturating_sub(places(id));
        }
        Some(one)
    }

    /// How well an item suits a champion: the good ones share components with
    /// each other. 0 for an emblem of a trait that the champion has.
    pub fn fit_of(&self, champion: usize, id: &str) -> usize {
        if self.suits(champion, id) {
            return usize::MAX;
        }
        if self.worn(champion, id).is_some_and(Record::is_harmful) {
            return 0;
        }
        let one = &self.names.champions[champion];
        let recipes = &self.names.recipes;
        // Armor is wasted on a carry, however much room there is.
        let role = self.names.role_fit(champion, id);
        if role == Some(0) || self.has_trait_of(one, id) {
            return 0;
        }
        let Some(recipe) = recipes.get(self.names.plain(id)) else {
            return role.map_or(1, usize::from);
        };
        let good = one.good.iter().filter_map(|good| recipes.get(good));
        good.flatten().filter(|part| recipe.contains(part)).count()
    }

    /// Matches know more than the lists of the guides.
    pub fn suits(&self, champion: usize, id: &str) -> bool {
        let worn = self.worn(champion, id);
        let champion = &self.names.champions[champion];
        let is_good = match worn {
            Some(worn) if worn.is_harmful() => false,
            Some(worn) if worn.is_useful() => true,
            _ => champion.good.iter().any(|good| good == id),
        };
        is_good && !self.has_trait_of(champion, id)
    }

    /// How matches went with a special item on this champion.
    fn worn(&self, champion: usize, id: &str) -> Option<Record> {
        self.guide.worn(&self.names.champions[champion].id, id)
    }

    /// The champion of the comp that gains the most from a special item. None
    /// when nobody has gained anything so far.
    fn proven(&self, comp: &Comp, id: &str) -> Option<(usize, Record)> {
        let champions = comp.champions().into_iter();
        let known = champions.filter_map(|at| Some((at, self.worn(at, id)?)));
        known
            .filter(|(_, worn)| worn.is_useful())
            .max_by(|(_, one), (_, other)| one.sure().total_cmp(&other.sure()))
    }

    /// Nobody can wear an emblem of a trait that they have.
    fn has_trait_of(&self, champion: &crate::names::Champion, emblem: &str) -> bool {
        let given = self.names.trait_of(emblem);
        given.is_some_and(|given| champion.traits.iter().any(|one| one == given))
    }

    /// The champion of the comp that uses an item well, the carry before others.
    fn wearer(&self, comp: &Comp, id: &str) -> Option<usize> {
        let others = comp.board.iter().map(|spot| spot.champion);
        let mut all = comp.carry.into_iter().chain(others);
        all.find(|at| self.suits(*at, id))
    }

    /// The champion of the comp that needs the fewest items itself. One that
    /// the player has goes first.
    fn idle(&self, comp: &Comp, id: &str) -> Option<usize> {
        let champions = &self.names.champions;
        let spots = comp.board.iter();
        let spots = spots.filter(|spot| !self.has_trait_of(&champions[spot.champion], id));
        // Nobody can wear two emblems of a trait.
        let given = self.names.trait_of(id);
        let wears = |at: usize| {
            let mut worn = self
                .here()
                .filter(|unit| self.names.by_id(&unit.id) == Some(at));
            let same = |item: &String| self.names.trait_of(item) == given;
            given.is_some() && worn.any(|unit| unit.items.iter().any(same))
        };
        let spots = spots.filter(|spot| !wears(spot.champion));
        let best = spots.min_by_key(|spot| {
            let has = self.hand.has(spot.champion);
            let cost = champions[spot.champion].cost;
            (Reverse(has), spot.items.len(), Reverse(cost))
        });
        best.map(|spot| spot.champion)
    }

    /// Who the guide gives an item to, the carry before others.
    fn holder(comp: &Comp, id: &str) -> Option<usize> {
        let has = |items: &[String]| items.iter().any(|item| item == id);
        let spots = comp.board.iter().filter(|spot| has(&spot.items));
        let kits = comp.other.iter().chain(&comp.early);
        let kits = kits.filter(|kit| has(&kit.items)).map(|kit| kit.champion);
        let holders = spots.map(|spot| spot.champion).chain(kits);
        let holders: Vec<usize> = holders.collect();
        let carry = comp.carry.filter(|carry| holders.contains(carry));
        carry.or(holders.first().copied())
    }

    /// How many on the final board have the trait of an emblem.
    fn with_trait(&self, comp: &Comp, emblem: &str) -> usize {
        let have = comp.champions().into_iter();
        let have = have.filter(|at| self.has_trait_of(&self.names.champions[*at], emblem));
        let worn = comp.board.iter().flat_map(|spot| &spot.items);
        have.count() + worn.filter(|item| *item == emblem).count()
    }

    /// What an artifact, a radiant item, an emblem or any finished item does
    /// for a comp. A build in the guide decides. Without one it is the holder
    /// of the plain version, or a champion that the item suits.
    pub fn use_of(&self, comp: &Comp, id: &str) -> Option<Use> {
        let names = self.names;
        if names.kind(id) == Some(Kind::Remover) {
            return None;
        }
        let found = |champion, cause, worth| {
            Some(Use {
                item: id.to_owned(),
                champion,
                cause,
                worth,
            })
        };
        let of = |champion| {
            if comp.carry == Some(champion) {
                1.5
            } else {
                0.8
            }
        };
        if let Kind::Duplicator(limit) = names.kind(id)? {
            // Rolling finds the cheap ones as well, so the smallest helps less.
            let carry = comp.carry?;
            let cost = names.champions[carry].cost;
            let useful = cost <= limit && (limit <= 3 || cost >= 4);
            let worth = if limit == 1 { 0.5 } else { 1.0 };
            let mut spots = comp.board.iter();
            let three = spots.any(|spot| spot.champion == carry && spot.stars == Some(3));
            let cause = Cause::Last(if three { 3 } else { 2 });
            return found(Some(carry), cause, worth).filter(|_| useful);
        }
        if let Some(holder) = Self::holder(comp, id) {
            return found(Some(holder), Cause::Guide, 2.5);
        }
        let suited = self.wearer(comp, id);
        if comp.core.as_deref() == Some(id) {
            return found(suited, Cause::Guide, 2.5);
        }
        let proven = |(champion, worn): (usize, Record)| {
            let worth = of(champion) + 2.0 * worn.sure();
            found(Some(champion), Cause::Proven(worn), worth.min(2.5))
        };
        if names.kind(id) == Some(Kind::Artifact)
            && let Some(best) = self.proven(comp, id)
        {
            return proven(best);
        }
        if let Some(given) = names.trait_of(id) {
            let count = self.with_trait(comp, id);
            if count > 0
                && let Some(step) = names.next_step(given, count)
            {
                let worth = if step > 2 { 1.5 } else { 0.75 };
                return found(suited, Cause::Step(given.to_owned(), step), worth);
            }
            if count > 1 {
                let worth = if count > 3 { 1.0 } else { 0.5 };
                return found(suited, Cause::Trait(given.to_owned()), worth);
            }
        }
        let plain = names.plain(id);
        let plain = Some(plain).filter(|plain| *plain != id);
        let plain = plain.and_then(|plain| Self::holder(comp, plain));
        match (plain, suited) {
            (Some(one), Some(other)) if of(other) > of(one) => {
                found(Some(other), Cause::Suits, of(other))
            }
            (Some(one), _) => found(Some(one), Cause::Guide, of(one)),
            (None, suited) => match self.proven(comp, id) {
                Some(best) => proven(best),
                None => found(Some(suited?), Cause::Suits, of(suited?)),
            },
        }
    }

    /// Whom a duplicator that is gone has copied, most likely: the champion of
    /// the comp that was closest to its stars. The rest is like `to_copy`.
    pub fn copied(&self, comp: Option<&Comp>, limit: u8) -> Option<(usize, u8, u32)> {
        let spots = comp.into_iter().flat_map(|comp| &comp.board);
        let close = spots.filter_map(|spot| {
            let stars = spot.stars.unwrap_or(2).max(2);
            let missing = copies_for(stars).saturating_sub(self.hand.copies(spot.champion));
            let fits = self.names.champions[spot.champion].cost <= limit;
            (fits && (1..=2).contains(&missing)).then_some((spot.champion, stars, missing))
        });
        let key = self
            .key(comp, limit)
            .map(|(at, _, missing)| (at, 2, missing));
        let key = key.filter(|(.., missing)| *missing <= 2).into_iter();
        let best = key
            .chain(close)
            .min_by_key(|(_, stars, missing)| (*missing, Reverse(*stars)));
        best.or_else(|| self.to_copy(comp, limit))
    }

    /// Somebody whose second star unlocks a champion of the comp, such as Annie
    /// for Tibbers: who it is, whom that brings and the copies that are missing.
    fn key(&self, comp: Option<&Comp>, limit: u8) -> Option<(usize, usize, u32)> {
        let champions = &self.names.champions;
        let comp = comp?;
        let on_board = |at: usize| comp.board.iter().any(|spot| spot.champion == at);
        let missing = |at: usize| copies_for(2).saturating_sub(self.hand.copies(at));
        let mut found: Vec<(usize, usize, u32)> = Vec::new();
        for spot in &comp.board {
            let opens = spot.champion;
            let unlock = champions[opens].unlock.as_ref();
            let Some(Needs::Holder { ids, stars: 2, .. }) =
                unlock.and_then(|unlock| unlock.needs.as_ref())
            else {
                continue;
            };
            let keys: Vec<usize> = ids.iter().filter_map(|id| self.names.by_id(id)).collect();
            // One of them is enough.
            if self.hand.is_unlocked(opens) || keys.iter().any(|at| missing(*at) == 0) {
                continue;
            }
            // One that copies everybody is too good for a cheap champion.
            let fits = |cost: u8| cost <= limit && (limit <= 3 || cost >= 4);
            let keys = keys.into_iter().filter(|at| fits(champions[*at].cost));
            found.extend(keys.map(|at| (at, opens, missing(at))));
        }
        found.into_iter().min_by_key(|(at, opens, missing)| {
            let cost = champions[*opens].cost;
            (*missing, Reverse(cost), !on_board(*at))
        })
    }

    /// Whom a duplicator is meant for, the stars it is about and the copies that
    /// are missing for them.
    ///
    /// A comp that rolls for three stars keeps it for the very last copy. The
    /// others get further with it early, but only through a second star: first
    /// on somebody who unlocks a champion of the comp, then on one that holds
    /// items. One more copy alone is a waste.
    pub fn to_copy(&self, comp: Option<&Comp>, limit: u8) -> Option<(usize, u8, u32)> {
        let champions = &self.names.champions;
        let missing = |at: usize, stars: u8| {
            let missing = copies_for(stars).saturating_sub(self.hand.copies(at));
            (missing > 0 && champions[at].cost <= limit).then_some(missing)
        };
        let planned = |stars: u8, least: u8| {
            let comp = comp?;
            let spots = comp.board.iter().filter(|spot| {
                let three = spot.stars == Some(3);
                three == (stars == 3) && champions[spot.champion].cost >= least
            });
            let spots = spots.filter_map(|spot| {
                let at = spot.champion;
                let missing = missing(at, stars)?;
                let carry = comp.carry == Some(at);
                // Whoever is finished by what lies on the bench goes first.
                let there = self.duplicators(champions[at].cost);
                let ends = there.is_some_and(|(_, count)| missing <= count);
                Some((
                    ends,
                    carry,
                    spot.items.len(),
                    champions[at].cost,
                    at,
                    missing,
                ))
            });
            spots.max().map(|(.., at, missing)| (at, stars, missing))
        };
        let tempo = comp.and_then(|comp| comp.tempo.as_deref());
        if tempo.is_some_and(|tempo| tempo.starts_with("reroll"))
            && let Some(found) = planned(3, 1)
        {
            return Some(found);
        }
        if let Some((at, _, missing)) = self.key(comp, limit) {
            return Some((at, 2, missing));
        }
        // One that copies everybody is too good for a cheap champion.
        if limit > 3
            && let Some(found) = planned(2, 4)
        {
            return Some(found);
        }
        // The smallest one has no better use than a pair that fights right now.
        if limit == 1 {
            let early = || comp.into_iter().flat_map(|comp| &comp.early);
            let pairs = (0..champions.len()).filter(|at| missing(*at, 2) == Some(1));
            let best = pairs.max_by_key(|at| {
                let same = |unit: &&Unit| self.names.by_id(&unit.id) == Some(*at);
                let worn = self.units.iter().filter(same).map(Unit::worn);
                (worn.max(), early().any(|kit| kit.champion == *at))
            });
            return best.map(|at| (at, 2, 1));
        }
        let holders = self.units.iter().filter(|unit| !unit.items.is_empty());
        let holders = holders.filter_map(|unit| {
            let at = self.names.by_id(&unit.id)?;
            let (missing, cost) = (missing(at, 2)?, champions[at].cost);
            // The cheapest ones are easy to find anyway.
            (cost > 1).then_some((Reverse(missing), unit.worn(), cost, at))
        });
        let best = holders.max();
        best.map(|(missing, .., at)| (at, 2, missing.0))
    }

    /// Emblems that are worth having in a comp, the best first.
    pub fn good_emblems(&self, comp: &Comp) -> Vec<Use> {
        let mut found: Vec<(i32, Use)> = self
            .names
            .emblems()
            .filter_map(|id| {
                let general = match self.guide.item_tier(id) {
                    Some("S") => 6,
                    Some("A") => 4,
                    Some("B") => 2,
                    None => 0,
                    _ => -8,
                };
                let count = self.with_trait(comp, id);
                let mut one = self.use_of(comp, id)?;
                one.champion = one.champion.or_else(|| self.wearer(comp, id));
                let worth = match &one.cause {
                    Cause::Guide if comp.core.as_ref() == Some(id) => 200,
                    Cause::Guide => 100,
                    Cause::Step(_, step) if *step > 2 => 8,
                    Cause::Step(..) => 4,
                    // Without a champion that wears it well it is no help.
                    _ if one.champion.is_none() => return None,
                    _ => 0,
                };
                let fit = 8 * i32::from(one.champion.is_some()) + 3 * count.min(4) as i32;
                Some((worth + fit + general, one))
            })
            .collect();
        found.sort_by_key(|(worth, _)| Reverse(*worth));
        found.truncate(EMBLEMS);
        found.into_iter().map(|(_, one)| one).collect()
    }

    /// Where each effect on the enemy comes from: what is there already, or
    /// else what the comp has in mind.
    pub fn against(&self, comp: Option<&Comp>) -> Vec<(Effect, Source)> {
        let names = self.names;
        let stock = self.stock();
        let source = |effect: Effect| {
            let does = |id: &str| names.effect(id) == Some(effect);
            let items = stock.worn.keys().chain(stock.held.keys());
            if let Some(id) = items.copied().find(|id| does(id)) {
                return Source::Item(stock.real(id).to_owned());
            }
            let mut own = self.units.iter().filter(|unit| does(&unit.id));
            if let Some(at) = own.next().and_then(|unit| names.by_id(&unit.id)) {
                return Source::Champion(at);
            }
            for spot in comp.into_iter().flat_map(|comp| &comp.board) {
                if let Some(item) = spot.items.iter().find(|id| does(id)) {
                    return Source::Planned(item.clone(), spot.champion);
                }
            }
            let mut spots = comp.into_iter().flat_map(|comp| &comp.board);
            let later = spots.find(|spot| does(&names.champions[spot.champion].id));
            later.map_or(Source::Nothing, |spot| Source::Later(spot.champion))
        };
        Effect::ALL.map(|effect| (effect, source(effect))).to_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        advice::Hand,
        coach::testing::Game,
        guide::{Kit, Spot},
    };

    const DEATHBLADE: &str = "DA_Deathblade";

    #[test]
    fn components_become_items_of_the_carry() {
        let mut game = Game::new();
        let comp = game.comp("reroll2");
        let carry = comp.carry.unwrap();
        // Nothing held: only what to look for.
        let found = game.facts().items(Some(&comp));
        assert!(found.builds.is_empty() && found.next.len() == 1);

        let [first, second] = game.names.recipes[DEATHBLADE].clone();
        game.hold(&[&first, &second]);
        let build = |item: &str, ready| Build {
            item: item.into(),
            champion: carry,
            ready,
            why: Pick::Best,
            others: Vec::new(),
        };
        let found = game.facts().items(Some(&comp));
        assert_eq!(found.builds, [build(DEATHBLADE, false)]);
        // Finished on the bench, then worn by anybody.
        game.items.clear();
        game.hold(&["DA_DeathbladeRadiant"]);
        let found = game.facts().items(Some(&comp));
        assert_eq!(found.builds, [build("DA_DeathbladeRadiant", true)]);
        game.items.clear();
        game.field(0, 1, &[DEATHBLADE]);
        let found = game.facts().items(Some(&comp));
        assert!(found.builds.is_empty());
        assert_eq!(found.covered, 1);
        // A component that finishes an item is the first to look for.
        let [first, second] = game.names.recipes["DA_HandOfJustice"].clone();
        game.hold(&[&first]);
        assert_eq!(game.facts().items(Some(&comp)).next[0], second);
    }

    /// The case from a match: three good items are worn, but not all of them are
    /// from the guide.
    #[test]
    fn three_items_are_enough() {
        let mut game = Game::new();
        let comp = game.comp("reroll2");
        let carry = comp.carry.unwrap();
        let spot = comp.board.iter().find(|spot| spot.champion == carry);
        let kit = &spot.unwrap().items;
        let parts = game.names.recipes[&kit[0]].clone();
        let others = [
            "DA_Artifact_TitanicHydra",
            "DA_Artifact_WitsEnd",
            "DA_Artifact_GamblersBlade",
        ];
        let builds = |game: &Game| {
            let found = game.facts().items(Some(&comp));
            let own = found.builds.iter().filter(|one| one.champion == carry);
            own.count()
        };
        game.hold(&[&parts[0], &parts[1]]);
        game.field(carry, 2, &others[..2]);
        assert_eq!(builds(&game), 1);
        game.units.clear();
        game.field(carry, 2, &others);
        assert_eq!(builds(&game), 0);
        // What lies on the bench goes to somebody with a free place.
        game.items.clear();
        game.hold(&[&kit[0]]);
        let gives = game.facts().items(Some(&comp)).gives;
        assert!(gives.iter().all(|one| one.champion != Some(carry)));
        let mut others = 0..game.names.champions.len();
        let fits = |at: &usize| *at != carry && game.facts().fit_of(*at, &kit[0]) > 0;
        let other = others.find(fits).unwrap();
        game.field(other, 2, &[]);
        let gives = game.facts().items(Some(&comp)).gives;
        assert_eq!(gives[0].champion, Some(other));
        // Thief's Gloves leave no place at all.
        game.units.clear();
        game.field(carry, 2, &["DA_ThiefsGlovesRadiant"]);
        assert_eq!(game.facts().room(Some(&comp), carry), 0);
    }

    #[test]
    fn a_loose_component_is_in_the_way_of_a_finished_item() {
        let mut game = Game::new();
        let (sword, gloves) = ("DA_Component_BFSword", "DA_ThiefsGloves");
        let edge = "DA_InfinityEdge";
        let ahri = game.names.by_id("DA_19_Ahri").unwrap();
        let takes = |game: &Game, id: &str| game.facts().can_take(None, ahri, id);
        assert!(takes(&game, edge) && takes(&game, gloves));
        game.field(ahri, 2, &[sword]);
        assert!(takes(&game, edge) && !takes(&game, gloves));
        game.units.clear();
        game.field(ahri, 2, &[edge, edge, sword]);
        assert!(!takes(&game, edge));
        // The component can still become an item there.
        assert_eq!(game.facts().room(None, ahri), 1);
        // The gloves were put on since the last fight.
        game.units.clear();
        game.field(ahri, 2, &[]);
        game.placed.finished.push(Worn {
            item: gloves.into(),
            parts: None,
            to: Some(ahri),
            since: Instant::now(),
        });
        assert!(!takes(&game, edge));
    }

    /// From a real match: an artifact for tanks went to Twisted Fate, because
    /// he had room and nobody was known to like it.
    #[test]
    fn an_artifact_goes_to_somebody_with_the_right_stats() {
        let mut game = Game::new();
        let at = |game: &Game, name: &str| {
            let mut all = game.names.champions.iter();
            all.position(|one| one.name == name).unwrap()
        };
        let (fate, zac) = (at(&game, "Twisted Fate"), at(&game, "Zac"));
        let yorick = at(&game, "Yorick");
        let full = ["DA_WarmogsArmor", "DA_BrambleVest", "DA_DragonsClaw"];
        game.field(fate, 2, &[]);
        game.field(yorick, 2, &full);
        game.hold(&["DA_Artifact_AegisOfDawn"]);
        // Better nobody than a carry.
        assert!(game.facts().items(None).gives.is_empty());
        game.field(zac, 1, &[]);
        let gives = game.facts().items(None).gives;
        assert_eq!(gives[0].champion, Some(zac));
        let fit = |one, item| game.names.role_fit(one, item);
        assert_eq!(fit(fate, "DA_Artifact_LichBane"), Some(4));
        assert_eq!(fit(zac, "DA_Artifact_LichBane"), Some(0));
        assert_eq!(fit(zac, "DA_Bloodthirster"), Some(1));
        assert_eq!(fit(zac, "DA_ThiefsGloves"), None);
    }

    /// Matches tell more than lists: who gains from an artifact, and who does
    /// not, whatever the guides say.
    #[test]
    fn an_artifact_goes_to_whom_it_helped_in_matches() {
        let mut game = Game::new();
        let comp = game.comp("reroll2");
        let artifact = "DA_Artifact_Dawncore";
        let two: Vec<usize> = comp.champions().into_iter().take(2).collect();
        let kit = |better: f32| {
            let worn = Record {
                matches: 9000,
                better,
            };
            [(artifact.to_owned(), worn)].into()
        };
        let id = |game: &Game, at: usize| game.names.champions[at].id.clone();
        game.names.champions[two[0]].good.push(artifact.into());
        let first = id(&game, two[0]);
        game.guide.set_worn(first, kit(-0.3));
        assert!(!game.facts().suits(two[0], artifact));
        assert_eq!(game.facts().fit_of(two[0], artifact), 0);
        let second = id(&game, two[1]);
        game.guide.set_worn(second, kit(0.4));
        let found = game.facts().use_of(&comp, artifact).unwrap();
        assert_eq!(found.champion, Some(two[1]));
        assert!(matches!(found.cause, Cause::Proven(worn) if worn.matches == 9000));
        assert!(found.worth > 1.0);
        game.hold(&[artifact]);
        let gives = game.facts().items(Some(&comp)).gives;
        assert_eq!(gives[0].champion, Some(two[1]));
    }

    /// Dawncore is made for Jax. When he is full, it is not for Seraphine.
    #[test]
    fn an_artifact_waits_for_its_owner() {
        let mut game = Game::new();
        let at = |game: &Game, name: &str| {
            let mut all = game.names.champions.iter();
            all.position(|one| one.name == name).unwrap()
        };
        let (jax, seraphine) = (at(&game, "Jax"), at(&game, "Seraphine"));
        game.field(seraphine, 2, &[]);
        game.field(
            jax,
            2,
            &["DA_Deathblade", "DA_Bloodthirster", "DA_LastWhisper"],
        );
        game.hold(&["DA_Artifact_Dawncore"]);
        let gives = game.facts().items(None).gives;
        assert_eq!(gives[0].champion, Some(jax));
        assert_eq!(gives[0].cause, Cause::Full);
        game.units.last_mut().unwrap().items.pop();
        let gives = game.facts().items(None).gives;
        assert_eq!(gives[0].champion, Some(jax));
        assert_eq!(gives[0].cause, Cause::Suits);
        // Without him it is better on her than on the bench.
        game.units.pop();
        let gives = game.facts().items(None).gives;
        assert_eq!(gives[0].champion, Some(seraphine));
        assert_eq!(gives[0].cause, Cause::Room);
    }

    /// The case from the first match: all three items of the carry are built,
    /// but the file with the board comes only when the fight starts.
    #[test]
    fn items_count_as_soon_as_they_leave_the_bench() {
        let mut game = Game::new();
        let comp = game.comp("reroll2");
        let carry = comp.carry.unwrap();
        let kit = comp
            .board
            .iter()
            .find(|spot| spot.champion == carry)
            .unwrap();
        let mut time = Instant::now();
        for item in &kit.items {
            time += 2 * BACK;
            let mut bench = Held::new();
            let parts = &game.names.recipes[game.names.plain(item)];
            for part in parts {
                *bench.entry(part.clone()).or_default() += 1;
            }
            game.placed
                .see(&Held::new(), &bench, &game.names, |_| None, time);
            for part in parts {
                let before = bench.clone();
                *bench.get_mut(part).unwrap() -= 1;
                game.placed
                    .see(&before, &bench, &game.names, |_| None, time);
            }
        }
        let found = game.facts().items(Some(&comp));
        assert_eq!(found.covered, kit.items.len());
        assert!(found.builds.is_empty());
        // Now the others are next, with what they really need.
        let open: Vec<&String> = comp
            .board
            .iter()
            .filter(|spot| spot.champion != carry)
            .flat_map(|spot| &spot.items)
            .filter_map(|item| game.names.recipes.get(game.names.plain(item)))
            .flatten()
            .collect();
        assert!(found.next.iter().all(|id| open.contains(&id)));
    }

    #[test]
    fn an_item_that_comes_back_was_only_moved() {
        let names = Names::embedded();
        let mut placed = Placed::default();
        let mut see = |before: &Held, now: &Held, time| {
            placed.see(before, now, &names, |_| None, time);
            (placed.parts.len(), placed.finished.len())
        };
        let time = Instant::now();
        let [first, second] = names.recipes[DEATHBLADE].clone();
        let held = |parts: &[&String]| {
            let mut held = Held::new();
            for part in parts {
                *held.entry((*part).clone()).or_default() += 1;
            }
            held
        };
        let (both, one, none) = (held(&[&first, &second]), held(&[&second]), Held::new());
        assert_eq!(see(&both, &one, time), (1, 0));
        assert_eq!(see(&one, &none, time), (0, 1));
        // The second one goes back, then the first one as well.
        assert_eq!(see(&none, &one, time), (1, 0));
        assert_eq!(see(&one, &both, time), (0, 0));
        // Much later it is a new component.
        assert_eq!(see(&both, &one, time), (1, 0));
        assert_eq!(see(&one, &both, time + BACK), (1, 0));
        // A finished item is always the same one.
        let whole = held(&[&DEATHBLADE.to_owned()]);
        assert_eq!(see(&whole, &none, time), (1, 1));
        assert_eq!(see(&none, &whole, time + 4 * BACK), (1, 0));
    }

    /// From real matches: one item was for Aurora and the next one for Twisted
    /// Fate, who both use it.
    #[test]
    fn one_champion_is_finished_before_the_next() {
        let mut game = Game::new();
        let at = |game: &Game, name: &str| {
            let mut all = game.names.champions.iter();
            all.position(|one| one.name == name).unwrap()
        };
        let (aurora, fate) = (at(&game, "Aurora"), at(&game, "Twisted Fate"));
        let rod = "DA_Component_NeedlesslyLargeRod";
        game.field(aurora, 1, &["DA_BlueBuff"]);
        game.field(fate, 2, &[]);
        game.hold(&[rod, rod]);
        let found = game.facts().items(None).builds;
        assert_eq!(
            (&*found[0].item, found[0].champion),
            ("DA_RabadonsDeathcap", aurora)
        );
        // The same with one that is finished, and with a comp that has both.
        game.items.clear();
        game.hold(&["DA_RabadonsDeathcap"]);
        assert_eq!(game.facts().items(None).builds[0].champion, aurora);
        let mut comp = game.comp("fast");
        comp.board.truncate(2);
        (comp.carry, comp.core) = (Some(aurora), None);
        for (spot, (champion, item)) in comp.board.iter_mut().zip([
            (aurora, "DA_JeweledGauntlet"),
            (fate, "DA_RabadonsDeathcap"),
        ]) {
            (spot.champion, spot.items) = (champion, vec![item.into()]);
        }
        let to = |game: &Game| game.facts().items(Some(&comp)).builds[0].champion;
        assert_eq!(to(&game), aurora);
        // Aurora is full, or wears one already.
        let three = ["DA_BlueBuff", "DA_NashorsTooth", "DA_JeweledGauntlet"];
        game.units[0].items = three.map(str::to_owned).to_vec();
        assert_eq!(to(&game), fate);
        game.units[0].items = vec!["DA_RabadonsDeathcapRadiant".into()];
        assert_eq!(game.facts().items(None).gives.len(), 1);
    }

    /// A component on Twisted Fate is of no use for Aurora.
    #[test]
    fn half_an_item_stays_with_its_champion() {
        let mut game = Game::new();
        let at = |game: &Game, name: &str| {
            let mut all = game.names.champions.iter();
            all.position(|one| one.name == name).unwrap()
        };
        let (aurora, fate) = (at(&game, "Aurora"), at(&game, "Twisted Fate"));
        let rod = "DA_Component_NeedlesslyLargeRod";
        game.field(aurora, 1, &["DA_BlueBuff"]);
        game.field(fate, 2, &[rod]);
        game.hold(&[rod]);
        let build = |game: &Game| {
            let found = game.facts().items(None).builds;
            found.first().map(|one| (one.item.clone(), one.champion))
        };
        assert_eq!(build(&game), Some(("DA_RabadonsDeathcap".into(), fate)));
        // The same right after it was given to him.
        let part = Part {
            id: rod.into(),
            to: Some(fate),
            since: Instant::now(),
        };
        game.units[1].items.clear();
        game.placed.parts.push(part);
        assert_eq!(build(&game), Some(("DA_RabadonsDeathcap".into(), fate)));
        // The advice knows whom it named.
        let facts = game.facts();
        assert_eq!(facts.items(None).meant(rod, &game.names), Some(fate));
        // Put on there, too: that place is taken.
        game.units[1].items.push(rod.into());
        assert_eq!(game.facts().room(None, fate), PLACES - 1);
    }

    /// Somebody was sold, so the items are back and nobody wears them.
    #[test]
    fn items_of_a_sold_champion_are_free_again() {
        let mut game = Game::new();
        let comp = game.comp("reroll2");
        let carry = comp.carry.unwrap();
        let spot = comp.board.iter().find(|spot| spot.champion == carry);
        let kit: Vec<String> = spot.unwrap().items[..2].to_vec();
        let kit: Vec<&str> = kit.iter().map(|id| &**id).collect();
        let holder = (0..).find(|at| *at != carry).unwrap();
        game.field(holder, 2, &kit);
        game.field(carry, 1, &[]);
        assert!(game.facts().items(Some(&comp)).builds.is_empty());
        let before = game.items.clone();
        game.hold(&kit);
        let mut units = game.units.clone();
        assert_eq!(undress(&mut units, &before, &game.items, false).len(), 2);
        assert!(units[0].items.is_empty());
        game.units = units;
        let ready = |game: &Game| {
            let found = game.facts().items(Some(&comp)).builds;
            let ready = found
                .iter()
                .filter(|one| one.ready && one.champion == carry);
            ready.count()
        };
        assert_eq!(ready(&game), 2);
        // One alone may be new, unless there is another sign of a sale.
        let mut units = vec![game.unit(holder, 1, &kit[..1])];
        let now = Held::from([(kit[0].to_owned(), 1)]);
        assert!(undress(&mut units, &before, &now, false).is_empty());
        assert_eq!(undress(&mut units, &before, &now, true), kit[..1]);
        // Known to be sold, but the bench was not seen in between.
        game.units[0].items = kit.iter().map(|id| (*id).to_owned()).collect();
        game.hand = Hand::default();
        game.hand.copy(carry);
        assert_eq!(ready(&game), 2);
    }

    /// The plan has all that it needs, and two components are left.
    #[test]
    fn spare_components_find_somebody() {
        let mut game = Game::new();
        let yorick = game.names.by_id("DA_Yorick19").unwrap();
        let mut comp = game.comp("reroll2");
        comp.board.truncate(1);
        (comp.board[0].items, comp.core) = (Vec::new(), None);
        game.field(yorick, 2, &["DA_Crownguard"]);
        let [first, second] = game.names.recipes["DA_GargoyleStoneplate"].clone();
        game.hold(&[&first, &second]);
        let found = game.facts().items(Some(&comp)).builds;
        assert_eq!(
            (&*found[0].item, found[0].champion),
            ("DA_GargoyleStoneplate", yorick)
        );
    }

    #[test]
    fn the_same_effect_is_not_built_twice() {
        let mut game = Game::new();
        let ahri = game.names.by_id("DA_19_Ahri").unwrap();
        let mut comp = game.comp("reroll2");
        comp.board.truncate(1);
        comp.board[0].champion = ahri;
        comp.board[0].items = vec!["DA_Morellonomicon".into()];
        comp.carry = Some(ahri);
        let [first, second] = game.names.recipes["DA_Morellonomicon"].clone();
        game.hold(&[&first, &second]);
        let found = game.facts().items(Some(&comp));
        assert_eq!(found.builds[0].item, "DA_Morellonomicon");
        // Somebody burns already.
        game.field(0, 1, &["DA_RedBuff"]);
        let found = game.facts().items(Some(&comp));
        assert!(
            found
                .builds
                .iter()
                .all(|one| one.item != "DA_Morellonomicon")
        );
        let other = replacements(&game.names, Some(&comp), ahri);
        let wound = Some(Effect::Wound);
        let other = other.iter().find(|id| game.names.effect(id) != wound);
        let parts = &game.names.recipes[other.unwrap()];
        if let Some(build) = found.builds.first() {
            assert_eq!(build.why, Pick::Has(Effect::Wound));
        } else {
            assert!(found.next.iter().all(|id| parts.contains(id)));
        }
        // One that is finished is still worth wearing.
        game.items.clear();
        game.hold(&["DA_Morellonomicon"]);
        assert!(game.facts().items(Some(&comp)).builds[0].ready);
    }

    #[test]
    fn a_good_item_fills_in_for_the_best() {
        let mut game = Game::new();
        let comp = game.comp("reroll2");
        let carry = comp.carry.unwrap();
        let others = replacements(&game.names, Some(&comp), carry);
        assert!(!others.is_empty());
        let [first, second] = game.names.recipes[&others[0]].clone();
        game.hold(&[&first, &second]);
        let found = game.facts().items(Some(&comp));
        let [one] = &found.builds[..] else {
            panic!("one item")
        };
        // The same components may make one of the best items as well.
        let best = comp.board.iter().any(|spot| spot.items.contains(&one.item));
        assert!(one.why == Pick::Parts || best);
    }

    #[test]
    fn there_is_a_choice_of_good_items() {
        let mut game = Game::new();
        let mut comp = game.comp("reroll2");
        let carry = comp.carry.unwrap();
        // The best one cannot be built from what is there.
        comp.board.retain(|spot| spot.champion == carry);
        comp.board[0].items = vec!["DA_Artifact_HorizonFocus".into()];
        let others = replacements(&game.names, Some(&comp), carry);
        assert!(others.len() > 3);
        for id in &others[..4] {
            for part in &game.names.recipes[id] {
                game.items.insert(part.clone(), 2);
            }
        }
        let found = game.facts().items(Some(&comp));
        let one = &found.builds[0];
        assert_eq!((one.champion, one.others.len()), (carry, CHOICES));
        assert!(!one.others.contains(&one.item) && others.contains(&one.others[0]));
        // An effect that a champion of the comp has is not on offer.
        let annie = game.names.effect_by_champion(Effect::Wound);
        comp.board.push(Spot {
            champion: annie,
            row: 0,
            col: 0,
            stars: None,
            items: Vec::new(),
        });
        let choices = game.facts().choices(Some(&comp), carry, &[]);
        assert!(!choices.is_empty());
        assert!(
            choices
                .iter()
                .all(|id| game.names.effect(id) != Some(Effect::Wound))
        );
    }

    #[test]
    fn finished_things_find_somebody() {
        let mut game = Game::new();
        let mut comp = game.comp("reroll2");
        let carry = comp.carry.unwrap();
        for spot in &mut comp.board {
            spot.items.clear();
        }
        let artifact = "DA_Artifact_HorizonFocus".to_owned();
        game.names.champions[carry].good.push(artifact.clone());
        game.hold(&[&artifact, "DA_Component_BFSword"]);
        let found = game.facts().items(Some(&comp));
        let [one] = &found.gives[..] else {
            panic!("one item")
        };
        assert_eq!((&one.item, one.champion), (&artifact, Some(carry)));
        assert_eq!(one.cause, Cause::Suits);
        // The guide knows better than the general lists.
        let other = comp.board.iter().find(|spot| spot.champion != carry);
        let other = other.unwrap().champion;
        comp.other = vec![Kit {
            champion: other,
            items: vec![artifact.clone()],
        }];
        let found = game.facts().items(Some(&comp));
        assert_eq!(found.gives[0].cause, Cause::Guide);
        assert_eq!(found.gives[0].champion, Some(other));
    }

    /// One more copy is no reason to use a duplicator, a new star is.
    #[test]
    fn duplicators_finish_a_star() {
        let mut game = Game::new();
        let duplicator = "DA_Consumable_LesserChampionDuplicator";
        game.hold(&[duplicator]);
        let ask = |game: &Game, comp: &Comp| {
            let gives = game.facts().items(Some(comp)).gives;
            let one = gives.into_iter().find(|one| one.item == duplicator);
            one.map(|one| (one.champion.unwrap(), one.cause))
        };
        // A reroll keeps it for three stars from the start.
        let reroll = game.comp("reroll2");
        let carry = reroll.carry.unwrap();
        assert_eq!(ask(&game, &reroll), Some((carry, Cause::Last(3))));
        // Another comp needs somebody who holds items and has two copies.
        let fast = game.comp("fast");
        let holder = game.names.by_id("DA_Draven19").unwrap();
        game.field(holder, 1, &[]);
        assert_eq!(ask(&game, &fast), None);
        game.units[0].items.push("DA_Deathblade".into());
        assert_eq!(ask(&game, &fast), Some((holder, Cause::Last(2))));
        game.hand.copy(holder);
        assert_eq!(ask(&game, &fast), Some((holder, Cause::Copies(2))));
        // With two stars there is nothing left to do for him.
        game.hand.copy(holder);
        assert_eq!(ask(&game, &fast), None);
        // Another champion of the reroll lacks one copy, the carry five.
        let second = game.names.by_id("DA_Evelynn19").unwrap();
        game.field(carry, 2, &[]);
        game.field(second, 2, &[]);
        (0..5).for_each(|_| game.hand.copy(second));
        assert_eq!(ask(&game, &reroll), Some((second, Cause::Copies(3))));
        // It was used, but the last copy was bought unseen.
        game.hand.undo_copy(second);
        game.items.clear();
        let used = game.facts().copied(Some(&reroll), 3);
        assert_eq!(used, Some((second, 3, 2)));
    }

    /// From a real match: a tiny duplicator and two copies of Elise in a comp
    /// that goes to level 8, and no advice.
    #[test]
    fn the_smallest_duplicator_finishes_a_pair() {
        let mut game = Game::new();
        let tiny = "TFT_Consumable_ChampionDuplicator_I";
        let fast = game.comp("fast");
        let cheap: Vec<usize> = (0..game.names.champions.len())
            .filter(|at| game.names.champions[*at].cost == 1)
            .collect();
        let (one, two) = (cheap[0], cheap[1]);
        game.hold(&[tiny]);
        let ask = |game: &Game| {
            let gives = game.facts().items(Some(&fast)).gives;
            gives
                .into_iter()
                .next()
                .map(|one| (one.champion, one.cause))
        };
        game.field(one, 1, &[]);
        assert_eq!(ask(&game), None);
        game.hand.copy(one);
        assert_eq!(ask(&game), Some((Some(one), Cause::Copies(2))));
        // Whoever holds items goes first.
        game.field(two, 1, &["DA_Deathblade"]);
        game.hand.copy(two);
        assert_eq!(ask(&game), Some((Some(two), Cause::Copies(2))));
    }

    /// Annie with two stars brings Tibbers, Yone or Alune bring Aphelios.
    #[test]
    fn duplicators_unlock_champions_of_the_comp() {
        let mut game = Game::new();
        let at = |game: &Game, id: &str| game.names.by_id(id).unwrap();
        let (annie, tibbers) = (at(&game, "DA_Annie19"), at(&game, "DA_Tibbers19"));
        let (yone, aphelios) = (at(&game, "DA_Yone19"), at(&game, "DA_Aphelios19"));
        let ask = |game: &Game, comp: &Comp| {
            let gives = game.facts().items(Some(comp)).gives;
            let one = gives.into_iter().next();
            one.map(|one| (one.champion.unwrap(), one.cause))
        };
        let opens = |champion, now| Cause::Opens { champion, now };
        let mut comp = game.comp("fast");
        comp.board.truncate(3);
        comp.board[0].champion = tibbers;
        game.hold(&["DA_Consumable_LesserChampionDuplicator"]);
        game.hand.copy(annie);
        assert_eq!(ask(&game, &comp), Some((annie, opens(tibbers, false))));
        game.hand.copy(annie);
        assert_eq!(ask(&game, &comp), Some((annie, opens(tibbers, true))));
        // Gone from the bench, so it was her.
        let used = game.facts().copied(Some(&comp), 3);
        assert_eq!(used, Some((annie, 2, 1)));
        // With two stars, or with Tibbers there, it is free for others.
        game.hand.copy(annie);
        assert_ne!(ask(&game, &comp).map(|one| one.0), Some(annie));
        // The big one is for expensive champions.
        comp.board[0].champion = aphelios;
        game.items.clear();
        game.hold(&["DA_Consumable_ChampionDuplicator"]);
        (0..2).for_each(|_| game.hand.copy(yone));
        assert_eq!(ask(&game, &comp), Some((yone, opens(aphelios, true))));
        game.hand.copy(aphelios);
        assert_ne!(ask(&game, &comp), Some((yone, opens(aphelios, true))));
    }

    /// An emblem is good when it switches on a step of a trait that the comp has.
    #[test]
    fn emblems_reach_the_next_step() {
        let mut game = Game::new();
        let comp = game.guide.comps[1].clone();
        let facts = game.facts();
        let good = facts.good_emblems(&comp);
        assert!((1..=EMBLEMS).contains(&good.len()));
        for one in &good {
            let given = game.names.trait_of(&one.item).unwrap();
            let count = facts.with_trait(&comp, &one.item);
            if let Cause::Step(name, step) = &one.cause {
                assert_eq!((&**name, *step), (given, count + 1));
            }
            if let Some(at) = one.champion {
                let own = &game.names.champions[at].traits;
                assert!(one.cause == Cause::Guide || !own.iter().any(|name| name == given));
            }
        }
        // One that can be built from a spatula or a pan is offered.
        let built = good.iter().find(|one| {
            let known = comp.board.iter().any(|spot| spot.items.contains(&one.item));
            !known && game.names.recipes.contains_key(&one.item)
        });
        if let Some(one) = built {
            let item = one.item.clone();
            let [first, second] = game.names.recipes[&item].clone();
            let mut comp = comp.clone();
            comp.core = None;
            for spot in &mut comp.board {
                spot.items.clear();
            }
            game.hold(&[&first, &second]);
            let found = game.facts().items(Some(&comp));
            assert_eq!(found.builds[0].item, item);
            assert!(matches!(found.builds[0].why, Pick::Emblem(_)));
        }
        // Two spatulas make room for a champion.
        game.items.clear();
        game.items.insert(TOOLS[0].into(), 2);
        let found = game.facts().items(Some(&comp));
        assert!(found.builds.iter().any(|one| one.why == Pick::Team));
    }

    #[test]
    fn the_core_item_comes_first() {
        let mut game = Game::new();
        let mut comp = game.comp("reroll2");
        let core = "DA_KDA19_Emblem".to_owned();
        comp.core = Some(core.clone());
        let parts = game.names.recipes[&core].clone();
        game.hold(&[&parts[0]]);
        assert_eq!(game.facts().items(Some(&comp)).next[0], parts[1]);
        game.hold(&[&parts[1]]);
        let found = game.facts().items(Some(&comp));
        assert_eq!(
            (&found.builds[0].item, &found.builds[0].why),
            (&core, &Pick::Best)
        );
    }

    #[test]
    fn effects_have_a_source() {
        let mut game = Game::new();
        let facts = game.facts();
        let nothing = facts.against(None);
        assert!(nothing.iter().all(|(_, source)| *source == Source::Nothing));
        let mut comp = game.comp("reroll2");
        comp.board.truncate(1);
        comp.board[0].items = vec!["DA_LastWhisper".into()];
        let first = comp.board[0].champion;
        let shred = game.names.effect_by_champion(Effect::Shred);
        comp.board.push(Spot {
            champion: shred,
            row: 0,
            col: 0,
            stars: None,
            items: Vec::new(),
        });
        let sources = |game: &Game| {
            let found = game.facts().against(Some(&comp));
            found
                .into_iter()
                .map(|(_, source)| source)
                .collect::<Vec<_>>()
        };
        let planned = Source::Planned("DA_LastWhisper".into(), first);
        assert_eq!(
            sources(&game),
            [Source::Nothing, planned, Source::Later(shred)]
        );
        game.hold(&["DA_SunfireCape_Radiant"]);
        game.field(shred, 1, &["DA_LastWhisper"]);
        let sunder = Source::Item("DA_LastWhisper".into());
        let wound = Source::Item("DA_SunfireCape_Radiant".into());
        assert_eq!(sources(&game), [wound, sunder, Source::Champion(shred)]);
    }

    #[test]
    fn without_a_comp_items_go_to_the_strongest_champion() {
        let mut game = Game::new();
        let ahri = game.names.by_id("DA_19_Ahri").unwrap();
        game.field(ahri, 2, &[]);
        let item = game.names.champions[ahri].good[0].clone();
        let [first, second] = game.names.recipes[&item].clone();
        game.hold(&[&first, &second]);
        let found = game.facts().items(None);
        assert_eq!(
            (&found.builds[0].item, found.builds[0].champion),
            (&item, ahri)
        );
        assert_eq!(Game::new().facts().items(None), Items::default());
    }

    /// From a real match: Gargoyle Stoneplate was still missing, and with a
    /// cloak on the bench the advice was a vest and one more cloak.
    #[test]
    fn a_component_at_hand_is_not_looked_for() {
        let (vest, cloak) = ("DA_Component_ChainVest", "DA_Component_NegatronCloak");
        let mut game = Game::new();
        let olaf = game.names.by_id("DA_Olaf19").unwrap();
        game.field(olaf, 2, &[]);
        // Two of the three good items need a belt.
        assert_eq!(game.facts().items(None).next, ["DA_Component_GiantsBelt"]);
        game.hold(&[cloak]);
        assert_eq!(game.facts().items(None).next, [vest]);
    }

    /// From a real match: the components at hand make no Void Staff, but a Blue
    /// Buff, and that is said without a fight in between.
    #[test]
    fn components_at_hand_make_the_next_best_item() {
        let mut game = Game::new();
        let mel = game.names.by_id("DA_Mel19").unwrap();
        let mut comp = game.comp("reroll2");
        comp.board.truncate(1);
        comp.board[0].champion = mel;
        comp.board[0].items = vec!["DA_VoidStaff".into()];
        (comp.carry, comp.core) = (Some(mel), None);
        let tear = "DA_Component_TearOfTheGoddess";
        game.hold(&[
            "DA_Component_BFSword",
            tear,
            tear,
            "DA_Component_GiantsBelt",
        ]);
        let found = game.facts().items(Some(&comp));
        let builds: Vec<_> = found.builds.iter().map(|one| &*one.item).collect();
        assert_eq!(builds, ["DA_BlueBuff"]);
    }

    /// Armor makes more items for a tank than anything else.
    #[test]
    fn the_most_useful_component_is_looked_for() {
        let mut game = Game::new();
        let yorick = game.names.by_id("DA_Yorick19").unwrap();
        let mut comp = game.comp("reroll2");
        comp.board.truncate(1);
        comp.board[0].champion = yorick;
        let items = ["DA_Crownguard", "DA_WarmogsArmor", "DA_GargoyleStoneplate"];
        comp.board[0].items = items.map(str::to_owned).to_vec();
        (comp.carry, comp.core) = (Some(yorick), None);
        comp.carousel.clear();
        game.field(yorick, 1, &["DA_Crownguard"]);
        let next = game.facts().items(Some(&comp)).next;
        assert_eq!(next, ["DA_Component_ChainVest"]);
    }

    /// From a real match: a rod was put on Yunara, who holds out until Gwen
    /// comes. The advice was a rod and a vest for the others, not the bow that
    /// makes her Guinsoo's Rageblade.
    #[test]
    fn a_component_is_finished_where_it_is() {
        let mut game = Game::new();
        let at = |id: &str| game.names.by_id(id).unwrap();
        let (gwen, annie) = (at("DA_Gwen19"), at("DA_Annie19"));
        let yunara = at("DA_Yunara19");
        let rod = "DA_Component_NeedlesslyLargeRod";
        let bow = "DA_Component_RecurveBow";
        let mut comp = game.comp("fast");
        comp.board.truncate(2);
        for (spot, (champion, items)) in comp.board.iter_mut().zip([
            (gwen, ["DA_JeweledGauntlet", "DA_HandOfJustice"]),
            (annie, ["DA_Crownguard", "DA_WarmogsArmor"]),
        ]) {
            (spot.champion, spot.items) = (champion, items.map(str::to_owned).to_vec());
        }
        (comp.carry, comp.core) = (Some(gwen), None);
        comp.early = Vec::new();
        game.level = 4;
        game.field(annie, 1, &[]);
        game.field(yunara, 1, &[rod]);
        let ask = |game: &Game, comp: &Comp| game.facts().items(Some(comp));
        // Known from the last fight, also when the guide says nothing about her.
        let found = ask(&game, &comp);
        assert_eq!(
            (found.next, found.next_for),
            (vec![bow.to_owned()], vec![yunara])
        );
        // With the bow she gets it, and nothing of the plan is covered by that.
        game.hold(&[bow]);
        let found = ask(&game, &comp);
        let build = &found.builds[0];
        assert_eq!(
            (&*build.item, build.champion),
            ("DA_GuinsoosRageblade", yunara)
        );
        assert_eq!(found.covered, 0);
        // Right after it was put on, the guide of the early game tells.
        game.items.clear();
        game.units[1].items.clear();
        game.placed.parts.push(Part {
            id: rod.into(),
            to: None,
            since: Instant::now(),
        });
        comp.early = vec![Kit {
            champion: yunara,
            items: vec!["DA_GuinsoosRageblade".into()],
        }];
        assert_eq!(ask(&game, &comp).next, [bow]);
        // Later the plan goes first again.
        game.placed.parts.clear();
        assert!(
            ask(&game, &comp)
                .next
                .iter()
                .all(|id| *id == rod || id == bow)
        );
        game.level = 8;
        assert!(!ask(&game, &comp).next.contains(&bow.to_owned()));
    }
}
