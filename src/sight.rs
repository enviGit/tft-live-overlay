//! Looks at the game on a thread of its own. A look waits for Windows several
//! times, and the text recognition takes longer than a movement may stutter, so
//! the thread of the window only says what to look for and hears what was seen.

use std::{
    sync::{
        Arc,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::Duration,
};

use windows::Win32::{
    Foundation::{HWND, RECT},
    System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL, THREAD_PRIORITY_NORMAL,
    },
};

use crate::{
    anvils::Anvils,
    augments::{Augments, Cards},
    bench::Bench,
    encounters::Encounters,
    lens::grabs,
    names::Names,
    screen::{Extras, Eyes, Seen, pointed_card},
};

/// The names that can stand on the screen.
pub struct Texts {
    pub names: Arc<Names>,
    pub augments: Augments,
    pub anvils: Anvils,
    pub encounters: Arc<Encounters>,
}

/// What to look for besides the round, the level, the gold and the shop.
#[derive(Clone, Copy)]
pub struct Wants {
    /// There may be a choice of augments.
    pub offer: bool,
    /// The cards of the choice that is open. The place of the mouse is read
    /// only for them.
    pub cards: Option<Cards>,
    pub anvils: bool,
    pub bench: bool,
    /// Nobody knows yet which augment was taken.
    pub taken: bool,
    pub encounters: bool,
    pub tockers: bool,
    /// The player is waiting for it.
    pub hurry: bool,
}

#[derive(Clone, Copy)]
pub enum What {
    /// The shop and the gold.
    Shop,
    All(Wants),
}

/// What an icon stands for.
#[derive(Clone, Copy)]
pub enum Art {
    /// It can lie on the bench.
    Item,
    /// It was on offer in this match.
    Augment,
}

struct Order {
    /// The match that it is for.
    number: u32,
    /// A window handle, which is only a number in every thread.
    game: isize,
    own: Option<RECT>,
    what: What,
}

enum Ask {
    Look(Order),
    /// Another match.
    Forget,
    Learn(Art, String, usize, Vec<u8>),
    Texts(Box<Texts>),
}

/// What the eyes know about themselves after a look.
#[derive(Clone, Copy, Default)]
pub struct State {
    pub is_busy: bool,
    pub is_lost: bool,
    /// The next look had better be at everything.
    pub is_curious: bool,
    /// Text recognitions and copies of the screen so far, for tests.
    pub texts: u32,
    pub grabs: u32,
    pub is_quick: bool,
}

/// Without an order for so long, nobody is playing.
const PAUSE: Duration = Duration::from_secs(6);

pub struct Report {
    pub number: u32,
    pub seen: Result<Vec<Seen>, String>,
    /// The card of an augment under the pointer, and whether none of the cards
    /// has moved.
    pub pointed: Option<(Cards, usize, bool)>,
    pub is_whole: bool,
    state: State,
}

/// The side of the window's thread.
pub struct Sight {
    asks: Sender<Ask>,
    reports: Receiver<Report>,
    /// Looks that were asked for and have not come back.
    shops: u32,
    wholes: u32,
    pub state: State,
}

impl Sight {
    /// `wake` is called in the other thread whenever there is a report.
    pub fn new(eyes: Eyes, texts: Texts, wake: impl Fn() + Send + 'static) -> Self {
        let (asks, orders) = mpsc::channel();
        let (answers, reports) = mpsc::channel();
        thread::spawn(move || watch(eyes, texts, &orders, &answers, &wake));
        Self {
            asks,
            reports,
            shops: 0,
            wholes: 0,
            state: State::default(),
        }
    }

    /// Asks for a look, unless the eyes are still busy with the last ones. What
    /// they see then would be old.
    pub fn look(&mut self, number: u32, game: HWND, own: Option<&RECT>, what: What) {
        let (waiting, others) = match what {
            What::Shop => (&mut self.shops, self.wholes),
            What::All(_) => (&mut self.wholes, 0),
        };
        if *waiting + others > 0 {
            return;
        }
        *waiting += 1;
        let _ = self.asks.send(Ask::Look(Order {
            number,
            game: game.0 as isize,
            own: own.copied(),
            what,
        }));
    }

    pub fn forget(&self) {
        let _ = self.asks.send(Ask::Forget);
    }

    /// `rgba` is a square icon with straight alpha.
    pub fn learn(&self, art: Art, id: &str, side: usize, rgba: &[u8]) {
        let _ = self
            .asks
            .send(Ask::Learn(art, id.to_owned(), side, rgba.to_vec()));
    }

    pub fn read(&self, texts: Texts) {
        let _ = self.asks.send(Ask::Texts(Box::new(texts)));
    }

    /// What was seen since the last time.
    pub fn hear(&mut self) -> Option<Report> {
        let report = self.reports.try_recv().ok()?;
        let waiting = if report.is_whole {
            &mut self.wholes
        } else {
            &mut self.shops
        };
        *waiting = waiting.saturating_sub(1);
        self.state = report.state;
        Some(report)
    }
}

fn watch(
    mut eyes: Eyes,
    mut texts: Texts,
    orders: &Receiver<Ask>,
    answers: &Sender<Report>,
    wake: &impl Fn(),
) {
    let (mut bench, mut row) = (Bench::default(), Bench::default());
    let mut hurry = true;
    loop {
        let ask = match orders.recv_timeout(PAUSE) {
            Ok(ask) => ask,
            Err(RecvTimeoutError::Timeout) => {
                eyes.rest();
                match orders.recv() {
                    Ok(ask) => ask,
                    Err(_) => return,
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        match ask {
            Ask::Look(order) => {
                // The game goes first as long as nobody waits for the program.
                let hurries = matches!(order.what, What::All(wants) if wants.hurry);
                if hurries != hurry && matches!(order.what, What::All(_)) {
                    hurry = hurries;
                    let priority = if hurry {
                        THREAD_PRIORITY_NORMAL
                    } else {
                        THREAD_PRIORITY_BELOW_NORMAL
                    };
                    // SAFETY: a plain call for this thread.
                    let _ = unsafe { SetThreadPriority(GetCurrentThread(), priority) };
                }
                if answers
                    .send(look(&mut eyes, &texts, &mut bench, &row, &order))
                    .is_err()
                {
                    return;
                }
                wake();
            }
            Ask::Forget => {
                eyes.forget();
                row = Bench::default();
            }
            Ask::Learn(Art::Item, id, side, rgba) => bench.learn(&id, side, &rgba),
            Ask::Learn(Art::Augment, id, side, rgba) => row.learn(&id, side, &rgba),
            Ask::Texts(new) => texts = *new,
        }
    }
}

fn look(eyes: &mut Eyes, texts: &Texts, bench: &mut Bench, row: &Bench, order: &Order) -> Report {
    let game = HWND(order.game as *mut _);
    let own = order.own.as_ref();
    let (seen, pointed, is_whole) = match order.what {
        What::Shop => (eyes.quick_look(game, own, &texts.names), None, false),
        What::All(wants) => {
            let extras = Extras {
                encounters: wants.encounters.then_some(&*texts.encounters),
                offer: wants.offer.then_some(&texts.augments),
                anvils: wants.anvils.then_some(&texts.anvils),
                bench: wants.bench.then_some(bench),
                taken: wants.taken.then_some(row),
                tockers: wants.tockers,
            };
            let pointed = wants
                .cards
                .and_then(|cards| Some((cards, pointed_card(game)?)));
            let seen = eyes.look(game, own, &texts.names, extras);
            let pointed = pointed.map(|(cards, slot)| (cards, slot, eyes.is_offer_still()));
            (seen, pointed, true)
        }
    };
    Report {
        number: order.number,
        seen,
        pointed,
        is_whole,
        state: State {
            is_busy: eyes.is_busy(),
            is_lost: eyes.is_lost(),
            is_curious: eyes.is_curious(),
            texts: eyes.texts,
            grabs: grabs(),
            is_quick: eyes.is_quick(),
        },
    }
}
