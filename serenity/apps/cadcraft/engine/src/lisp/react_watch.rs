//! lisp/react-watch.js (MW.789): the page's side of reactors — what happened in the drawing, told to the interpreter after a
//! command has finished. It is active only while the session has a reactor added, so with none the engine runs exactly as before.
//!
//! Changed objects come from the undo steps not seen before, one event per object per step. Steps already seen (made by a
//! callback) are never reported; Undo adds no step, so it reports nothing. What callbacks change joins the undo step of the command
//! that caused it (the engine delivers them before it folds the command's steps).
//!
//! Where it differs from the JavaScript: a step is "seen" by its place in the history, not by its identity, so a Redo is reported
//! as a new change; the events of a command a routine ran with `(command …)` (`nested`) and a change made with no command running
//! (`outside`) are not delivered.

use cc_cad::doc::{Doc, MODEL, Op, SpaceId};
use cc_lisp::reactors::ReactEvent;

/// `HISTORY`: commands that report nothing.
fn history(name: &str) -> bool {
    matches!(name, "UNDO" | "REDO" | "MREDO")
}

/// How a command ended (`END`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    Ended,
    Cancelled,
    Failed,
}

impl Ended {
    fn word(self) -> &'static str {
        match self {
            Ended::Ended => "commandEnded",
            Ended::Cancelled => "commandCancelled",
            Ended::Failed => "commandFailed",
        }
    }
}

/// One undo step as the watch needs it: what each object of it was and is.
#[derive(Clone, Debug, PartialEq)]
pub struct StepSeen {
    pub objects: Vec<(u64, bool, bool)>,
}

/// The watch (`ReactorWatch`).
#[derive(Debug, Default)]
pub struct ReactorWatch {
    /// how many reactors of each kind are added (command, acdb, object)
    pub state: [usize; 3],
    /// the history position up to which steps were looked at (`doc.mark()`)
    seen: usize,
    /// reactors added by the running command: its own changes are not reported
    pub fresh: bool,
    /// callbacks are running
    pub delivering: bool,
    active: bool,
}

impl ReactorWatch {
    /// Is it the engine's reaction hook (some reactor is added)?
    pub fn active(&self) -> bool {
        self.active
    }

    /// `set(state)`: the drawing side was told how many reactors of each kind are added. `busy`: a command is running.
    pub fn set(&mut self, doc: &Doc, state: [usize; 3], busy: bool) {
        self.state = state;
        let on = state.iter().sum::<usize>() > 0;
        if on && !self.active {
            self.mark_all(doc);
            self.fresh = busy && !self.delivering;
            self.active = true;
        } else if !on && self.active {
            self.active = false;
        }
    }

    /// `markAll()`: every step so far has been seen.
    pub fn mark_all(&mut self, doc: &Doc) {
        self.seen = doc.mark();
    }

    /// `take()`: the steps added since the last look, with what each did to its objects.
    pub fn take(&mut self, doc: &Doc) -> Vec<StepSeen> {
        let now = doc.mark();
        // an undo took steps back: what is there now has been seen
        if now < self.seen {
            self.seen = now;
        }
        let from = self.seen;
        self.seen = now;
        doc.steps_from(from).iter().map(|s| step_seen(doc, &s.ops)).collect()
    }

    /// `objectEvents(steps)`: one event per object per step, when a database or object reactor is added.
    pub fn object_events(&self, steps: &[StepSeen], dwg: Option<u64>) -> Vec<ReactEvent> {
        let [_, db, obj] = self.state;
        if db == 0 && obj == 0 {
            return Vec::new();
        }
        let mut out = Vec::new();
        for s in steps {
            for (id, was, is) in &s.objects {
                if !was && !is {
                    continue;
                }
                let event = if !was {
                    "appended"
                } else if !is {
                    "erased"
                } else {
                    "modified"
                };
                out.push(ReactEvent::Db { event: event.into(), id: *id, dwg });
            }
        }
        out
    }

    /// `after(cmd, outcome, mark)`: the events for a command that just ended (empty: nothing to deliver).
    pub fn after(&mut self, doc: &Doc, name: &str, lisp: bool, ended: Ended, dwg: Option<u64>) -> Vec<ReactEvent> {
        if self.fresh {
            self.fresh = false;
            self.take(doc);
            return Vec::new();
        }
        let steps = self.take(doc);
        if history(name) {
            return Vec::new();
        }
        let own = !name.starts_with('_') && !lisp && self.state[0] > 0;
        let cmd = |event: &str| ReactEvent::Cmd { event: event.into(), name: name.into() };
        let mut out = Vec::new();
        if own {
            out.push(cmd("commandWillStart"));
        }
        out.extend(self.object_events(&steps, dwg));
        if own {
            out.push(cmd(ended.word()));
        }
        out
    }
}

fn step_seen(doc: &Doc, ops: &[Op]) -> StepSeen {
    // per object: whether it existed before the step's first op, and whether it exists after the last
    let mut seen: Vec<(SpaceId, u64, bool, bool)> = Vec::new();
    for op in ops {
        let Op::Ent { space, id, before, .. } = op else { continue };
        if !in_spaces(doc, *space) {
            continue;
        }
        let is = doc.get_in(*space, *id).is_some();
        match seen.iter_mut().find(|(s, i, _, _)| s == space && i == id) {
            Some(o) => o.3 = is,
            None => seen.push((*space, *id, before.is_some(), is)),
        }
    }
    StepSeen { objects: seen.into_iter().map(|(_, id, was, is)| (id, was, is)).collect() }
}

fn in_spaces(doc: &Doc, s: SpaceId) -> bool {
    s == MODEL || doc.layouts.iter().any(|l| l.space == s)
}
