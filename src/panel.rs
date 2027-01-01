//! What the panel looks like at a moment: the open screen, how far it is
//! scrolled, what lies under the mouse and what is still moving. Knows nothing
//! about windows, so all of it can be tested.

use std::time::{Duration, Instant};

use crate::{
    client::Phase,
    live::Engine,
    motion::{Key, Motions},
    pages::Pages,
    paint::{Layer, Op, Rect},
    settings::Settings,
    ui::{Action, PANEL, PILL, Scene, Screen, Tab, WHITE, Zone, bubble},
};

const PAGE_TIME: Duration = Duration::from_millis(240);
const LIGHT_TIME: Duration = Duration::from_millis(140);
const KNOB_TIME: Duration = Duration::from_millis(180);
const SCROLL_TIME: Duration = Duration::from_millis(180);
/// How far a screen glides while another one takes its place.
const GLIDE: f32 = 30.0;
const RADIUS: f32 = 18.0;
/// The panel never gets higher than this, even on a large monitor.
const HIGHEST: f32 = 900.0;
/// Room above and below on a small monitor.
const AROUND: f32 = 8.0;

/// Drawings of one moment that are moved, faded and cut together.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    ops: Vec<Op>,
    clip: Option<Rect>,
    shift: [f32; 2],
    alpha: f32,
}

impl Sheet {
    pub fn layer(&self) -> Layer<'_> {
        Layer {
            ops: &self.ops,
            clip: self.clip,
            shift: self.shift,
            alpha: self.alpha,
        }
    }
}

/// One screen without anything behind it. As long as it stays the same, its
/// picture is only moved and faded, which is far cheaper than drawing it.
#[derive(Debug, PartialEq)]
pub struct Content {
    pub size: [f32; 2],
    pub sheets: Vec<Sheet>,
    pub shift: f32,
    pub alpha: f32,
}

/// Everything there is to paint.
#[derive(Debug, PartialEq)]
pub struct Frame {
    pub size: [f32; 2],
    /// What lies below the screens.
    pub under: Vec<Sheet>,
    /// The one that leaves and the one that is open.
    pub contents: Vec<Content>,
}

/// The screen that is on its way out.
struct Leaving {
    scene: Scene,
    scroll: f32,
    /// 1 when it leaves to the left, -1 to the right, 0 when it only fades.
    way: f32,
}

pub struct Panel {
    pub screen: Screen,
    /// Where the back button leads.
    path: Vec<Screen>,
    tab: Option<Tab>,
    /// The sheet that was open last.
    sheet: usize,
    scene: Scene,
    leaving: Option<Leaving>,
    scroll: f32,
    motions: Motions,
    hover: Option<Action>,
    pressed: Option<Action>,
    /// Whether the last picture was the narrow bar.
    small: Option<bool>,
    phase: Option<Phase>,
    /// Another program may already use the key that hides everything.
    pub has_key: bool,
    /// Windows shows the panel in screenshots although it should not.
    pub is_seen: bool,
    /// Height of the monitor in the units of the panel.
    pub room: f32,
}

impl Panel {
    pub fn new(has_key: bool) -> Self {
        Self {
            screen: Screen::Main,
            path: Vec::new(),
            tab: None,
            sheet: 0,
            scene: Scene::default(),
            leaving: None,
            scroll: 0.0,
            motions: Motions::default(),
            hover: None,
            pressed: None,
            small: None,
            phase: None,
            has_key,
            is_seen: false,
            room: 1080.0,
        }
    }

    /// Builds the open screen from what is known now.
    pub fn build(&mut self, engine: &Engine, now: Instant) {
        let small = engine.is_small();
        let turned = self
            .small
            .replace(small)
            .is_some_and(|before| before != small);
        if turned && self.screen == Screen::Main {
            self.leave(0.0, &engine.settings, now);
        }
        // A new round begins with the next step, unless the player is reading.
        let phase = engine.live.phase;
        let begins = std::mem::replace(&mut self.phase, phase) != phase;
        let is_idle = self.screen == Screen::Main && self.hover.is_none();
        if begins && phase == Some(Phase::Planning) && is_idle {
            self.motions.stop(Key::Scroll);
            self.scroll = 0.0;
        }
        // The lists stay where they are while the player reads.
        if self.screen == Screen::Comps && self.tab.is_none() {
            let fits = !engine.view.fits.is_empty();
            self.tab = Some(if fits { Tab::Fits } else { Tab::All });
        }
        let knob = |which, on| {
            let rest = f32::from(u8::from(on));
            self.motions.value(Key::Knob(which), rest, now)
        };
        let pages = Pages {
            engine,
            screen: self.screen,
            tab: self.tab,
            sheet: self.sheet,
            has_key: self.has_key,
            is_seen: self.is_seen,
            knob: &knob,
        };
        self.scene = pages.build();
        self.scroll = self.scroll.clamp(0.0, self.longest_scroll());
    }

    fn height_of(&self, scene: &Scene) -> f32 {
        let most = (self.room - 2.0 * AROUND).min(HIGHEST);
        (scene.head.height + scene.body.height).min(most.max(PILL))
    }

    /// Size once everything has come to rest.
    pub fn size(&self) -> [f32; 2] {
        [self.scene.width, self.height_of(&self.scene)]
    }

    fn longest_scroll(&self) -> f32 {
        let whole = self.scene.head.height + self.scene.body.height;
        (whole - self.height_of(&self.scene)).max(0.0)
    }

    pub fn can_scroll(&self) -> bool {
        self.longest_scroll() > 0.0
    }

    /// How far the open screen is scrolled once it has come to rest.
    pub fn scroll(&self) -> f32 {
        self.scroll
    }

    /// Whether a point is on the upper part, which never scrolls.
    pub fn is_head(&self, [_, y]: [f32; 2]) -> bool {
        y < self.scene.head.height
    }

    fn scrolled(&self, now: Instant) -> f32 {
        self.motions.value(Key::Scroll, self.scroll, now)
    }

    /// Scrolls by this much, down when it is positive.
    pub fn scroll_by(&mut self, by: f32, settings: &Settings, smooth: bool, now: Instant) {
        let from = self.scrolled(now);
        let base = if smooth { self.scroll } else { from };
        self.scroll = (base + by).clamp(0.0, self.longest_scroll());
        let time = if smooth && settings.animations {
            SCROLL_TIME
        } else {
            Duration::ZERO
        };
        self.motions.stop(Key::Scroll);
        self.motions
            .start(Key::Scroll, from, self.scroll, time, now);
    }

    // ------------------------------------------------------------- the mouse

    /// The actions at a point of the panel, the one on top first.
    fn actions_at(&self, [x, y]: [f32; 2], now: Instant) -> impl Iterator<Item = Action> {
        let head = self.scene.head.height;
        let (zones, y) = if y < head {
            (&self.scene.head.zones, y)
        } else {
            (&self.scene.body.zones, y - head + self.scrolled(now))
        };
        let zones = zones.iter().rev();
        zones
            .filter(move |zone| zone.at.contains(x, y))
            .map(|zone| zone.action)
    }

    /// What lights up at a point.
    pub fn action_at(&self, point: [f32; 2], now: Instant) -> Option<Action> {
        self.actions_at(point, now).next()
    }

    /// What a click at a point does. The sign of a tip only shows something, so
    /// the click goes to the row below it.
    pub fn click_at(&self, point: [f32; 2], now: Instant) -> Option<Action> {
        let mut actions = self.actions_at(point, now);
        actions.find(|action| !matches!(action, Action::Explain(_)))
    }

    /// Lights up what is under the mouse. None when the mouse went away.
    pub fn point(&mut self, point: Option<[f32; 2]>, settings: &Settings, now: Instant) {
        let hover = point.and_then(|point| self.action_at(point, now));
        if hover == self.hover {
            return;
        }
        let time = if settings.animations {
            LIGHT_TIME
        } else {
            Duration::ZERO
        };
        if let Some(old) = self.hover {
            self.motions.start(Key::Hover(old), 1.0, 0.0, time, now);
        }
        if let Some(new) = hover {
            self.motions.start(Key::Hover(new), 0.0, 1.0, time, now);
        }
        self.hover = hover;
    }

    pub fn press(&mut self, action: Option<Action>) {
        self.pressed = action;
    }

    // ------------------------------------------------------------- the screens

    /// Remembers the present screen, so that it can glide away. `way` is 1 on
    /// the way deeper into the menus, -1 on the way back.
    fn leave(&mut self, way: f32, settings: &Settings, now: Instant) {
        let scroll = self.scrolled(now);
        self.motions.stop(Key::Page);
        self.motions.stop(Key::Scroll);
        self.leaving = None;
        if settings.transitions {
            self.leaving = Some(Leaving {
                scene: std::mem::take(&mut self.scene),
                scroll,
                way,
            });
            self.motions.start(Key::Page, 0.0, 1.0, PAGE_TIME, now);
        }
        self.scroll = 0.0;
    }

    pub fn open(&mut self, screen: Screen, settings: &Settings, now: Instant) {
        self.leave(1.0, settings, now);
        self.path.push(self.screen);
        self.screen = screen;
        self.tab = None;
    }

    pub fn back(&mut self, settings: &Settings, now: Instant) {
        self.leave(-1.0, settings, now);
        self.screen = self.path.pop().unwrap_or(Screen::Main);
        self.tab = None;
    }

    pub fn home(&mut self, settings: &Settings, now: Instant) {
        if self.screen != Screen::Main {
            self.path.clear();
            self.back(settings, now);
        }
    }

    pub fn choose_tab(&mut self, tab: Tab) {
        self.motions.stop(Key::Scroll);
        (self.tab, self.scroll) = (Some(tab), 0.0);
    }

    pub fn choose_sheet(&mut self, sheet: usize) {
        self.motions.stop(Key::Scroll);
        (self.sheet, self.scroll) = (sheet, 0.0);
    }

    pub fn turn(
        &mut self,
        which: crate::settings::Switch,
        on: bool,
        settings: &Settings,
        now: Instant,
    ) {
        if settings.animations {
            let to = f32::from(u8::from(on));
            self.motions
                .start(Key::Knob(which), 1.0 - to, to, KNOB_TIME, now);
        }
    }

    /// Whether the screen itself changes with every picture.
    pub fn has_knob(&self) -> bool {
        self.motions.has_knob()
    }

    /// Forgets what has arrived. Tells whether anything still moves.
    pub fn moving(&mut self, now: Instant) -> bool {
        let moving = self.motions.moving(now);
        if self.motions.value(Key::Page, 1.0, now) >= 1.0 {
            self.leaving = None;
        }
        moving
    }

    // --------------------------------------------------------------- drawings

    pub fn frame(&self, settings: &Settings, now: Instant) -> Frame {
        let part = self.motions.value(Key::Page, 1.0, now);
        let [mut width, mut height] = self.size();
        let leaving = self.leaving.as_ref().filter(|_| part < 1.0);
        if let Some(old) = leaving {
            width = old.scene.width + (width - old.scene.width) * part;
            let before = self.height_of(&old.scene);
            height = before + (height - before) * part;
        }
        let whole = Rect::new(0.0, 0.0, width, height);
        let radius = RADIUS.min(height / 2.0);
        let back = if settings.transparency { 0.86 } else { 1.0 };
        let mut under = vec![Sheet {
            ops: vec![
                Op::Box {
                    at: whole,
                    radius,
                    color: PANEL.fade(back),
                },
                Op::Frame {
                    at: whole,
                    radius,
                    color: WHITE.fade(0.13),
                    line: 1.0,
                },
            ],
            clip: None,
            shift: [0.0; 2],
            alpha: 1.0,
        }];
        let mut contents = Vec::new();
        let mut way = 0.0;
        if let Some(old) = leaving {
            way = old.way;
            let alpha = (1.0 - 1.4 * part).max(0.0);
            contents.push(self.content(&old.scene, old.scroll, -way * GLIDE * part, alpha));
        }
        let scroll = self.scrolled(now);
        let shift = way * GLIDE * (1.0 - part);
        let mut open = self.content(&self.scene, scroll, shift, part);
        open.sheets.extend(self.tip(scroll));
        contents.push(open);
        self.lights(&mut under, scroll, [width, height], [shift, part], now);
        self.bar(&mut under, scroll, height, part);
        Frame {
            size: [width, height],
            under,
            contents,
        }
    }

    /// One screen: the head stays, the body scrolls under it.
    fn content(&self, scene: &Scene, scroll: f32, shift: f32, alpha: f32) -> Content {
        let (width, height) = (scene.width, self.height_of(scene));
        let head = scene.head.height;
        let whole = Rect::new(0.0, 0.0, width, height);
        let below = Rect::new(0.0, head, width, (height - head).max(0.0));
        let parts = [
            (&scene.body, below, head - scroll),
            (&scene.head, whole, 0.0),
        ];
        let sheets = parts
            .into_iter()
            .filter(|(part, ..)| !part.ops.is_empty())
            .map(|(part, clip, y)| Sheet {
                ops: part.ops.clone(),
                clip: Some(clip),
                shift: [0.0, y],
                alpha: 1.0,
            });
        Content {
            size: [width, height],
            sheets: sheets.collect(),
            shift,
            alpha,
        }
    }

    /// What the sign under the mouse explains.
    fn tip(&self, scroll: f32) -> Option<Sheet> {
        let Some(Action::Explain(at)) = self.hover else {
            return None;
        };
        let body = &self.scene.body;
        let mut zones = body.zones.iter();
        let sign = zones.find(|zone| zone.action == Action::Explain(at))?.at;
        let sign = sign.moved(0.0, self.scene.head.height - scroll);
        let height = self.height_of(&self.scene);
        Some(Sheet {
            ops: bubble(body.tips.get(at)?, sign, height),
            clip: None,
            shift: [0.0; 2],
            alpha: 1.0,
        })
    }

    /// The light under the mouse, below everything that it lights up.
    fn lights(
        &self,
        sheets: &mut Vec<Sheet>,
        scroll: f32,
        [width, height]: [f32; 2],
        [shift, alpha]: [f32; 2],
        now: Instant,
    ) {
        let head = self.scene.head.height;
        let lit = |zones: &[Zone]| -> Vec<Op> {
            let lights = zones.iter().filter_map(|zone| {
                let rest = f32::from(u8::from(self.hover == Some(zone.action)));
                let light = self.motions.value(Key::Hover(zone.action), rest, now);
                let press = if self.pressed == Some(zone.action) && rest > 0.0 {
                    0.09
                } else {
                    0.0
                };
                (light > 0.0).then(|| Op::Box {
                    at: zone.light,
                    radius: zone.radius,
                    color: WHITE.fade(0.08 * light + press),
                })
            });
            lights.collect()
        };
        for (zones, clip, y) in [
            (&self.scene.head.zones, None, 0.0),
            (
                &self.scene.body.zones,
                Some(Rect::new(0.0, head, width, (height - head).max(0.0))),
                head - scroll,
            ),
        ] {
            let ops = lit(zones);
            if !ops.is_empty() {
                sheets.push(Sheet {
                    ops,
                    clip,
                    shift: [shift, y],
                    alpha,
                });
            }
        }
    }

    /// Tells how much more there is.
    fn bar(&self, sheets: &mut Vec<Sheet>, scroll: f32, height: f32, alpha: f32) {
        let (head, longest) = (self.scene.head.height, self.longest_scroll());
        if longest <= 0.0 {
            return;
        }
        let track = height - head - 14.0;
        let seen = height - head;
        let long = (track * seen / (seen + longest)).max(28.0);
        let y = head + 3.0 + (track - long) * scroll / longest;
        let mut ops = vec![Op::Box {
            at: Rect::new(self.scene.width - 6.5, y, 3.0, long),
            radius: 1.5,
            color: WHITE.fade(0.30),
        }];
        if scroll > 0.5 {
            ops.push(Op::Box {
                at: Rect::new(1.0, head - 1.0, self.scene.width - 2.0, 1.0),
                radius: 0.0,
                color: WHITE.fade(0.10),
            });
        }
        sheets.push(Sheet {
            ops,
            clip: None,
            shift: [0.0; 2],
            alpha,
        });
    }

    /// Every place to click with its middle, for tests.
    pub fn places(&self) -> Vec<(Action, [f32; 2])> {
        let middle = |zone: &Zone, y: f32| {
            let at = zone.at;
            (zone.action, [at.x + at.w / 2.0, at.y + at.h / 2.0 + y])
        };
        let head = self.scene.head.zones.iter().map(|zone| middle(zone, 0.0));
        let y = self.scene.head.height - self.scroll;
        let body = self.scene.body.zones.iter().map(|zone| middle(zone, y));
        head.chain(body).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::WIDTH;
    use crate::{
        settings::Switch,
        ui::{Part, Row},
    };

    fn scene(rows: usize) -> Scene {
        let mut scene = Scene {
            width: WIDTH,
            ..Scene::default()
        };
        scene.head.bar("Test");
        let rows: Vec<Row> = (0..rows)
            .map(|at| Row::new("Row").action(Action::Ask(at)))
            .collect();
        scene.body.card(&rows);
        scene
    }

    fn panel(rows: usize) -> Panel {
        let mut panel = Panel::new(true);
        panel.scene = scene(rows);
        panel
    }

    const SETTINGS: fn() -> Settings = Settings::default;

    #[test]
    fn a_long_screen_scrolls_and_clicks_follow() {
        let now = Instant::now();
        let mut panel = panel(40);
        panel.room = 500.0;
        assert_eq!(panel.size(), [WIDTH, 484.0]);
        let point = [100.0, 60.0];
        assert_eq!(panel.action_at(point, now), Some(Action::Ask(0)));
        // The bar of the head is not covered by what scrolls below it.
        panel.scroll_by(38.0 * 3.0, &SETTINGS(), false, now);
        assert_eq!(panel.action_at(point, now), Some(Action::Ask(3)));
        assert_eq!(panel.action_at([26.0, 26.0], now), Some(Action::Back));
        assert!(panel.is_head([26.0, 26.0]) && !panel.is_head(point));
        panel.scroll_by(1e6, &SETTINGS(), false, now);
        let last = panel.action_at([100.0, 465.0], now);
        assert_eq!(last, Some(Action::Ask(39)));
        // A short one stays where it is.
        panel.scene = scene(2);
        panel.scroll = 0.0;
        panel.scroll_by(50.0, &SETTINGS(), true, now);
        assert_eq!((panel.scroll, panel.can_scroll()), (0.0, false));
    }

    #[test]
    fn a_smooth_scroll_arrives() {
        let now = Instant::now();
        let mut panel = panel(40);
        panel.scroll_by(120.0, &SETTINGS(), true, now);
        assert_eq!(panel.scrolled(now), 0.0);
        let half = panel.scrolled(now + SCROLL_TIME / 2);
        assert!(half > 0.0 && half < 120.0);
        // Another turn of the wheel counts from the goal, without a jump.
        panel.scroll_by(120.0, &SETTINGS(), true, now + SCROLL_TIME / 2);
        assert_eq!(panel.scrolled(now + SCROLL_TIME / 2), half);
        assert_eq!(panel.scrolled(now + SCROLL_TIME * 2), 240.0);
    }

    #[test]
    fn screens_change_at_once_or_glide() {
        let now = Instant::now();
        let mut settings = SETTINGS();
        let mut panel = panel(3);
        panel.open(Screen::Settings, &settings, now);
        panel.scene = scene(10);
        let [_, start] = panel.frame(&settings, now).size;
        let [_, middle] = panel.frame(&settings, now + PAGE_TIME / 3).size;
        let end = panel.frame(&settings, now + PAGE_TIME);
        assert!(start < middle && middle < end.size[1]);
        assert_eq!(end.size, panel.size());
        // Both of them, and at the end only the new one.
        let both = panel.frame(&settings, now + PAGE_TIME / 4).contents;
        assert!(both.len() == 2 && both[0].alpha > 0.0 && both[0].shift < 0.0);
        assert_eq!((end.contents.len(), end.contents[0].shift), (1, 0.0));
        // The pictures stay the same all the time.
        assert_eq!(both[1].sheets, end.contents[0].sheets);
        assert!(!panel.moving(now + PAGE_TIME) && panel.leaving.is_none());

        settings.transitions = false;
        panel.back(&settings, now);
        assert!(panel.screen == Screen::Main && panel.leaving.is_none());
        assert!(!panel.moving(now));
    }

    #[test]
    fn lights_and_knobs_can_be_switched_off() {
        let now = Instant::now();
        let mut settings = SETTINGS();
        let mut panel = panel(3);
        panel.point(Some([100.0, 60.0]), &settings, now);
        panel.turn(Switch::Plan, true, &settings, now);
        assert!(panel.moving(now));
        let lit = panel.frame(&settings, now + LIGHT_TIME);
        assert_eq!(lit.under.len(), 2);

        settings.animations = false;
        let mut still = self::panel(3);
        still.point(Some([100.0, 60.0]), &settings, now);
        still.turn(Switch::Plan, true, &settings, now);
        assert!(!still.moving(now));
        // The light is there all the same.
        assert_eq!(still.frame(&settings, now), lit);
        still.point(None, &settings, now);
        assert_eq!(still.frame(&settings, now).under.len(), 1);
    }

    #[test]
    fn a_tip_shows_up_with_the_mouse_on_its_sign() {
        let (now, settings) = (Instant::now(), SETTINGS());
        let mut panel = panel(3);
        let body = &mut panel.scene.body;
        body.heading_with("Heading", "First".into());
        body.card(&[Row::new("Row").tip("Second").action(Action::Fold)]);
        body.gap(60.0);
        let places = panel.places();
        let place = |action| places.iter().find(|one| one.0 == action).unwrap().1;
        let shown = |panel: &Panel| {
            let frame = panel.frame(&settings, now);
            let sheets = &frame.contents[0].sheets;
            let tip = (sheets.len() == 3).then(|| sheets[2].ops.clone())?;
            tip.into_iter().find_map(|op| match op {
                Op::Text { text, at, .. } => Some((text, at.y)),
                _ => None,
            })
        };
        assert_eq!(shown(&panel), None);
        panel.point(Some([200.0, place(Action::Fold)[1]]), &settings, now);
        assert_eq!(shown(&panel), None);
        for (at, words) in ["First", "Second"].into_iter().enumerate() {
            let sign = place(Action::Explain(at));
            panel.point(Some(sign), &settings, now);
            let (text, y) = shown(&panel).unwrap();
            assert!(text == words && y > sign[1]);
        }
        // A click on the sign is one on its row. A heading does nothing.
        let click = |at| panel.click_at(place(Action::Explain(at)), now);
        assert_eq!([click(0), click(1)], [None, Some(Action::Fold)]);
        // At the lower edge there is room only above.
        panel.scene.body.height -= 60.0;
        let sign = place(Action::Explain(1));
        assert!(shown(&panel).unwrap().1 < sign[1]);
        panel.point(None, &settings, now);
        assert_eq!(shown(&panel), None);
    }

    #[test]
    fn the_bar_has_round_ends() {
        let mut panel = Panel::new(true);
        let mut head = Part::default();
        head.height = PILL;
        panel.scene = Scene {
            width: 150.0,
            head,
            body: Part::default(),
        };
        let frame = panel.frame(&SETTINGS(), Instant::now());
        assert_eq!(frame.size, [150.0, PILL]);
        assert_eq!((frame.under.len(), frame.contents.len()), (1, 1));
    }
}
