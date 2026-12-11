//! space-toggle.js (CadCraft 0.14.0): the MODEL / PAPER switch of the status bar, as a rule without a page. The
//! reference builds a button; what the button reads and what a click does are here, for a window to show and carry
//! out.
//!
//! It is there on a sheet only. It reads MODEL while a viewport is entered (the model edited through it) and PAPER on
//! the sheet itself; a click goes to the other one. From the sheet it enters the viewport entered last on that sheet
//! (remembered by the sheet's name, for the session), else it runs MSPACE (which takes the only viewport, or asks
//! which).
//!
//! ```text
//! let mut sp = SpaceToggle::new();
//! sp.update(&doc, host.viewport_entered())   after the space or the entered viewport changes → what to show
//! sp.click(&doc, host.viewport_entered(), host.has_viewports(), engine.busy())   → what a click does
//! ```
//!
//! The memory is the reference's map (sheet name → viewport id) with one bound of this tree's own: [`MAX_SHEETS`]
//! names, the oldest forgotten first.

use std::string::String;
use std::vec::Vec;

use serde_json::Value;

use crate::doc::{Doc, Layout, SpaceId};
use crate::entity::Entity;

/// The most sheet names the switch remembers a viewport for.
pub const MAX_SHEETS: usize = 4096;

/// What the switch reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Space {
    /// a viewport is entered: the model is open through it
    Model,
    /// on the sheet itself
    Paper,
}
impl Space {
    /// The catalog key of the button's text (`status.space.model` / `status.space.paper`).
    pub fn label_key(self) -> &'static str {
        match self {
            Space::Model => "status.space.model",
            Space::Paper => "status.space.paper",
        }
    }
    /// The catalog key of its tooltip.
    pub fn title_key(self) -> &'static str {
        match self {
            Space::Model => "status.space.model.title",
            Space::Paper => "status.space.paper.title",
        }
    }
}

/// What a click on the switch does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// not on a sheet, or a command is running and there is no viewport to go back into
    Nothing,
    /// `host.leaveViewport()`: back to the sheet
    Leave,
    /// `host.enterViewport(vp)`: the viewport entered last on this sheet
    Enter { space: SpaceId, id: u64 },
    /// `engine.run('MSPACE')`
    Mspace,
}

/// The switch's memory: for each sheet, the viewport entered last on it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpaceToggle {
    last: Vec<(String, u64)>,
}

/// `view.enteredViewport()`: the entered viewport as the drawing has it now, and its sheet (None when either is gone).
fn entered_viewport(doc: &Doc, entered: Option<(SpaceId, u64)>) -> Option<(&Layout, &Entity)> {
    let (space, id) = entered?;
    let lay = doc.layouts.iter().find(|l| l.space == space)?;
    let vp = doc.space_map(space)?.get(&id).filter(|e| e.typ() == "viewport")?;
    Some((lay, vp))
}

impl SpaceToggle {
    pub fn new() -> Self {
        Self::default()
    }

    /// `update()`, after the space or the entered viewport changes: what the switch shows, None when it is hidden (the
    /// model is open and no viewport is entered). `entered` is what the host says is entered (its sheet's space and
    /// the viewport's id). An entered viewport is remembered for its sheet.
    pub fn update(&mut self, doc: &Doc, entered: Option<(SpaceId, u64)>) -> Option<Space> {
        match entered_viewport(doc, entered) {
            Some((lay, vp)) => {
                if let Some(id) = vp.id {
                    self.remember(&lay.name, id);
                }
                Some(Space::Model)
            }
            None => doc.layout().map(|_| Space::Paper),
        }
    }

    fn remember(&mut self, sheet: &str, id: u64) {
        match self.last.iter_mut().find(|(n, _)| n == sheet) {
            Some(slot) => slot.1 = id,
            None => {
                if self.last.len() >= MAX_SHEETS {
                    self.last.remove(0);
                }
                self.last.push((sheet.to_string(), id));
            }
        }
    }

    /// A click: leave the entered viewport; else, on a sheet, enter the viewport entered last on it when it is still
    /// a viewport that is on and the host can enter one (`can_enter`), else run MSPACE unless a command is running
    /// (`busy`).
    pub fn click(&self, doc: &Doc, entered: Option<(SpaceId, u64)>, can_enter: bool, busy: bool) -> Click {
        if entered_viewport(doc, entered).is_some() {
            return Click::Leave;
        }
        let Some(lay) = doc.layout() else { return Click::Nothing };
        let last = self.last.iter().find(|(n, _)| *n == lay.name).map(|(_, id)| *id);
        let on_viewport = |e: &&Entity| e.typ() == "viewport" && e.extra.get("on") != Some(&Value::Bool(false));
        if let Some(id) = last.filter(|id| can_enter && doc.get(*id).filter(on_viewport).is_some()) {
            return Click::Enter { space: lay.space, id };
        }
        if busy { Click::Nothing } else { Click::Mspace }
    }
}

#[cfg(test)]
mod tests {
    //! Expected values: 0.14.0's `space-toggle.js` run under node with a stub page (a bar, a button), a `Doc` with the
    //! same two sheets, and a host that enters and leaves as view.js does (the model open while a viewport is
    //! entered); the steps below are that run's, in its order.
    use super::*;
    use crate::doc::MODEL;
    use serde_json::json;

    /// The window's part: what is entered, and the space the drawing is on.
    struct Win {
        doc: Doc,
        entered: Option<(SpaceId, u64)>,
        sp: SpaceToggle,
    }
    impl Win {
        fn enter(&mut self, id: u64) {
            self.entered = Some((self.doc.space, id));
            self.doc.set_space_id(MODEL);
        }
        fn leave(&mut self) {
            if let Some((space, _)) = self.entered.take() {
                let back = if self.doc.layouts.iter().any(|l| l.space == space) { space } else { MODEL };
                self.doc.set_space_id(back);
            }
        }
        fn update(&mut self) -> Option<Space> {
            self.sp.update(&self.doc, self.entered)
        }
        /// A click carried out as the window would → what it did.
        fn click(&mut self, can_enter: bool, busy: bool) -> Click {
            let c = self.sp.click(&self.doc, self.entered, can_enter, busy);
            match c {
                Click::Leave => self.leave(),
                Click::Enter { id, .. } => self.enter(id),
                Click::Mspace | Click::Nothing => {}
            }
            c
        }
    }

    #[test]
    fn it_reads_model_or_paper_and_a_click_goes_to_the_other() {
        let vp = || json!({"type": "viewport", "x": 100, "y": 150, "w": 150, "h": 150, "cx": 5, "cy": 2, "s": 5});
        let paper = json!({"w": 420, "h": 297, "unit": "mm", "x0": 0, "y0": 0});
        let mut doc = Doc::new();
        doc.load(&json!({"layouts": [
            {"name": "S1", "paper": paper, "entities": [vp(), vp(), {"type": "line", "x1": 0, "y1": 0, "x2": 1, "y2": 1}]},
            {"name": "S2", "paper": paper, "entities": [vp()]}
        ]}));
        let (s1, s2) = (doc.layouts[0].space, doc.layouts[1].space);
        let ids = |d: &Doc, s: SpaceId| d.space_entities(s).filter_map(|e| e.id).collect::<Vec<_>>();
        let (a, b, c2) = (ids(&doc, s1)[0], ids(&doc, s1)[1], ids(&doc, s2)[0]);
        let mut w = Win { doc, entered: None, sp: SpaceToggle::new() };

        // in the model: hidden, and a click does nothing
        assert_eq!(w.update(), None);
        assert_eq!((w.click(true, false), w.update()), (Click::Nothing, None));
        // on a sheet with nothing entered before: PAPER; a click runs MSPACE, unless a command is running
        w.doc.set_space_id(s1);
        assert_eq!(w.update(), Some(Space::Paper));
        assert_eq!((w.click(true, false), w.update()), (Click::Mspace, Some(Space::Paper)));
        assert_eq!(w.click(true, true), Click::Nothing);
        // a viewport entered: MODEL; a click leaves; the next click goes back into that viewport
        w.enter(b);
        assert_eq!((w.update(), w.doc.in_model()), (Some(Space::Model), true));
        assert_eq!((w.click(true, false), w.update(), w.doc.space), (Click::Leave, Some(Space::Paper), s1));
        assert_eq!((w.click(true, false), w.update()), (Click::Enter { space: s1, id: b }, Some(Space::Model)));
        assert_eq!((w.click(true, false), w.update()), (Click::Leave, Some(Space::Paper)));
        // turned off, it is not entered again: MSPACE asks; erased, the same
        let mut off = w.doc.get(b).cloned().expect("the viewport");
        off.extra.insert("on".into(), json!(false));
        w.doc.change("off", |d| d.update(b, off)).expect("off");
        assert_eq!(w.click(true, false), Click::Mspace);
        w.doc.change("rm", |d| d.remove(b)).expect("erased");
        assert_eq!(w.click(true, false), Click::Mspace);
        // each sheet has its own memory
        w.doc.set_space_id(s2);
        assert_eq!(w.click(true, false), Click::Mspace);
        w.enter(c2);
        w.update();
        w.leave();
        w.doc.set_space_id(s1);
        assert_eq!(w.click(true, false), Click::Mspace, "S1 has no viewport to go back into");
        w.doc.set_space_id(s2);
        assert_eq!((w.click(true, false), w.update()), (Click::Enter { space: s2, id: c2 }, Some(Space::Model)));
        // a window that cannot enter a viewport itself: MSPACE says so
        w.leave();
        assert_eq!((w.click(false, false), w.update()), (Click::Mspace, Some(Space::Paper)));
        // the memory is by the sheet's name: a renamed sheet starts again
        let mut list = w.doc.layouts.clone();
        list[1].name = "S2b".into();
        w.doc.change("ren", |d| d.set_layouts(list)).expect("renamed");
        w.doc.set_space_id(s2);
        assert_eq!(w.click(true, false), Click::Mspace);
        // the entered viewport erased while inside: hidden (the model is open), and a click does nothing
        w.doc.set_space_id(s1);
        w.enter(a);
        assert_eq!(w.update(), Some(Space::Model));
        w.doc.change("rm", |d| d.remove_in(a, s1)).expect("erased");
        assert_eq!((w.update(), w.click(true, false)), (None, Click::Nothing));
    }

    #[test]
    fn the_words_are_the_catalogs_and_the_memory_is_bounded() {
        assert_eq!((Space::Model.label_key(), Space::Model.title_key()), ("status.space.model", "status.space.model.title"));
        assert_eq!((Space::Paper.label_key(), Space::Paper.title_key()), ("status.space.paper", "status.space.paper.title"));
        let mut sp = SpaceToggle::new();
        for i in 0..MAX_SHEETS.saturating_add(10) {
            sp.remember(&format!("S{i}"), 1);
        }
        assert_eq!(sp.last.len(), MAX_SHEETS);
        assert_eq!(sp.last.first().map(|(n, _)| n.as_str()), Some("S10"), "the oldest are forgotten first");
        sp.remember("S10", 7);
        assert_eq!((sp.last.len(), sp.last.first().cloned()), (MAX_SHEETS, Some(("S10".to_string(), 7))));
    }
}
