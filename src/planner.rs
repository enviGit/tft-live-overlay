//! Codes that the game's own Team Planner can paste, and the clipboard they
//! travel through.

use std::{ptr, thread, time::Duration};

use windows::Win32::{
    Foundation::{GlobalFree, HANDLE, HWND},
    System::{
        DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData},
        Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
    },
};

use crate::{guide::Comp, names::Names};

/// As many champions as a code has room for.
const SLOTS: usize = 10;
const CF_UNICODETEXT: u32 = 13;

/// The champions of a comp as a code: no places, stars or items. None when a
/// number is not known, as the code would leave that champion out.
pub fn code(comp: &Comp, set: u64, names: &Names) -> Option<String> {
    let mut numbers = Vec::new();
    for spot in &comp.board {
        let number = names.champions[spot.champion].planner?;
        if !numbers.contains(&number) {
            numbers.push(number);
        }
    }
    if numbers.is_empty() {
        return None;
    }
    numbers.resize(SLOTS, 0);
    let digits: String = numbers.iter().map(|n| format!("{n:03x}")).collect();
    Some(format!("02{digits}TFTSet{set}"))
}

/// Puts text into the clipboard. Tells whether it worked.
pub fn copy(window: HWND, text: &str) -> bool {
    // Another program may be using it for a moment.
    (0..5).any(|time| {
        if time > 0 {
            thread::sleep(Duration::from_millis(10));
        }
        try_copy(window, text).is_ok()
    })
}

fn try_copy(window: HWND, text: &str) -> windows::core::Result<()> {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: the block is as large as `wide` and is filled before Windows takes
    // it over. If Windows does not, it is freed here. An opened clipboard is
    // closed on all paths.
    unsafe {
        OpenClipboard(Some(window))?;
        let result = (|| {
            EmptyClipboard()?;
            let block = GlobalAlloc(GMEM_MOVEABLE, size_of_val(wide.as_slice()))?;
            let target = GlobalLock(block).cast::<u16>();
            if !target.is_null() {
                ptr::copy_nonoverlapping(wide.as_ptr(), target, wide.len());
                let _ = GlobalUnlock(block);
            }
            SetClipboardData(CF_UNICODETEXT, Some(HANDLE(block.0)))
                .map(drop)
                .inspect_err(|_| {
                    let _ = GlobalFree(Some(block));
                })
        })();
        let _ = CloseClipboard();
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guide::Guide;

    #[test]
    fn a_comp_becomes_the_code_the_game_reads() {
        let names = Names::embedded();
        let guide = Guide::embedded(&names);
        let find = |name: &str| guide.comps.iter().find(|comp| comp.name == name).unwrap();
        // Qiyana, Gragas, K'Sante, Ekko, Evelynn, Kennen, Graves, Aurora.
        assert_eq!(
            code(find("Qiyana Evelynn Reroll"), 19, &names).unwrap(),
            "024214034113fc3fe40f4493f3000000TFTSet19"
        );
        for comp in &guide.comps {
            assert_eq!(code(comp, guide.set, &names).unwrap().len(), 40);
        }
        assert_eq!(code(&Comp::default(), 19, &names), None);
    }
}
