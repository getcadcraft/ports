//! lisp/reactors.js (MW.789): the interpreter's side of reactors — `vlr-command-reactor`, `vlr-acdb-reactor`,
//! `vlr-object-reactor` and `vlr-add` / `-remove` / `-remove-all` / `-reactors` / `-added-p` / `-data`.
//!
//! Reactors live in this interpreter only: never saved in a drawing. The drawing side is told how many of each kind are added
//! ([`crate::host::Host::reactors_changed`]) and, after a command, sends the events; [`Lisp::react`] calls the callbacks.

#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

use std::cell::Cell;
use std::rc::Rc;

use crate::builtins::{arg, arity};
use crate::interp::{Bf, Lisp, Outcome};
use crate::value::{EId, LErr, V, VKey, VlaH, from_vec, to_vec};

/// Which kind of reactor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RKind {
    Command,
    Acdb,
    Object,
}

impl RKind {
    fn name(self) -> &'static str {
        match self {
            RKind::Command => "VLR-Command-Reactor",
            RKind::Acdb => "VLR-AcDb-Reactor",
            RKind::Object => "VLR-Object-Reactor",
        }
    }
    fn key(self) -> &'static str {
        match self {
            RKind::Command => ":VLR-COMMAND-REACTOR",
            RKind::Acdb => ":VLR-ACDB-REACTOR",
            RKind::Object => ":VLR-OBJECT-REACTOR",
        }
    }
    fn events(self) -> &'static [&'static str] {
        match self {
            RKind::Command => &["COMMANDWILLSTART", "COMMANDENDED", "COMMANDCANCELLED", "COMMANDFAILED"],
            RKind::Acdb => &["OBJECTAPPENDED", "OBJECTMODIFIED", "OBJECTERASED"],
            RKind::Object => &["MODIFIED", "ERASED"],
        }
    }
}
const KINDS: [RKind; 3] = [RKind::Command, RKind::Acdb, RKind::Object];

/// A reactor (`Reactor`): its kind, its data, the callbacks by event name (upper case, without `:VLR-`), the objects an object
/// reactor watches and the drawing it was made in.
#[derive(Debug)]
pub struct Reactor {
    pub kind: RKind,
    pub data: V,
    pub callbacks: Vec<(String, V)>,
    pub owners: Vec<u64>,
    pub dwg: Option<u64>,
    pub added: Cell<bool>,
}

impl Reactor {
    /// `show()`: `#<VLR-Command-Reactor>`.
    pub fn show(&self) -> String {
        format!("#<{}>", self.kind.name())
    }
    /// `lispType`: what `(type r)` says.
    pub fn lisp_type(&self) -> &'static str {
        match self.kind {
            RKind::Command => "VLR-COMMAND-REACTOR",
            RKind::Acdb => "VLR-ACDB-REACTOR",
            RKind::Object => "VLR-OBJECT-REACTOR",
        }
    }
    fn callback(&self, event: &str) -> Option<&V> {
        // `Map.set`: a later pair for the same event wins
        self.callbacks.iter().rev().find(|(e, _)| e == event).map(|(_, f)| f)
    }
}

/// What the drawing side sends after a command (`L.react(events)`).
#[derive(Clone, Debug, PartialEq)]
pub enum ReactEvent {
    /// `{ kind: 'cmd', event: 'commandWillStart' | 'commandEnded' | 'commandCancelled' | 'commandFailed', name }`
    Cmd { event: String, name: String },
    /// `{ kind: 'db', event: 'appended' | 'modified' | 'erased', id, dwg }`
    Db { event: String, id: u64, dwg: Option<u64> },
}

fn as_reactor(l: &Lisp, x: &V) -> Result<Rc<Reactor>, LErr> {
    match x {
        V::Reactor(r) => Ok(Rc::clone(r)),
        _ => Err(l.bad("VLR-Reactor", x)),
    }
}

/// `changed()`: the drawing side hears how many of each kind are added.
fn changed(l: &Lisp) {
    let mut n = [0usize; 3];
    for r in &l.reactors {
        let i = match r.kind {
            RKind::Command => 0,
            RKind::Acdb => 1,
            RKind::Object => 2,
        };
        if let Some(c) = n.get_mut(i) {
            *c = c.saturating_add(1);
        }
    }
    if let Some(h) = &l.host {
        let [c, d, o] = n;
        h.reactors_changed(c, d, o);
    }
}

fn add(l: &mut Lisp, r: Rc<Reactor>) -> V {
    if !r.added.get() {
        r.added.set(true);
        l.reactors.push(Rc::clone(&r));
        changed(l);
    }
    V::Reactor(r)
}

fn drop_reactor(l: &mut Lisp, r: &Rc<Reactor>) {
    r.added.set(false);
    l.reactors.retain(|x| !Rc::ptr_eq(x, r));
}

fn callbacks_of(l: &mut Lisp, kind: RKind, v: &V) -> Result<Vec<(String, V)>, LErr> {
    if !v.is_nil() && !matches!(v, V::Cons(_)) {
        return Err(l.bad("listp", v));
    }
    let mut out: Vec<(String, V)> = Vec::new();
    for pair in to_vec(v) {
        let V::Cons(c) = &pair else { return Err(l.bad("consp", &pair)) };
        let V::Sym(s) = &c.car else { return Err(l.bad("consp", &pair)) };
        if c.cdr.is_nil() {
            return Err(l.bad("consp", &pair));
        }
        let name = l.name(*s).to_string();
        let event = name.strip_prefix(":VLR-").unwrap_or(&name).to_string();
        if !kind.events().contains(&event.as_str()) {
            let note = (l.react_note)(&name.to_lowercase());
            l.print(&format!("{note}\n"));
        }
        out.push((event, c.cdr.clone()));
    }
    Ok(out)
}

fn f_command(l: &mut Lisp, a: &[V]) -> Result<V, LErr> {
    arity(a, 2, 2)?;
    let cb = callbacks_of(l, RKind::Command, &arg(a, 1))?;
    let r = Rc::new(Reactor { kind: RKind::Command, data: arg(a, 0), callbacks: cb, owners: vec![], dwg: None, added: Cell::new(false) });
    Ok(add(l, r))
}
fn f_acdb(l: &mut Lisp, a: &[V]) -> Result<V, LErr> {
    arity(a, 2, 2)?;
    let cb = callbacks_of(l, RKind::Acdb, &arg(a, 1))?;
    let r = Rc::new(Reactor { kind: RKind::Acdb, data: arg(a, 0), callbacks: cb, owners: vec![], dwg: None, added: Cell::new(false) });
    Ok(add(l, r))
}
fn f_object(l: &mut Lisp, a: &[V]) -> Result<V, LErr> {
    arity(a, 3, 3)?;
    if !arg(a, 0).is_nil() && !matches!(arg(a, 0), V::Cons(_)) {
        return Err(l.bad("listp", &arg(a, 0)));
    }
    let mut owners = Vec::new();
    for o in to_vec(&arg(a, 0)) {
        let id = match &o {
            V::Ename(e) => match e.as_ref() {
                EId::N(n) => Some(*n),
                EId::S(_) => None,
            },
            V::Vla(h) if h.kind == "Ent" => match &h.key {
                Some(VKey::Num(n)) if *n >= 0.0 && n.fract() == 0.0 => Some(*n as u64),
                _ => None,
            },
            _ => None,
        };
        match id {
            Some(id) => owners.push(id),
            None => return Err(LErr::new(format!("bad argument type: VLA-OBJECT {}", l.show(&o, true)))),
        }
    }
    let dwg = match l.host.clone() {
        Some(h) => h.drawing_key().ok().flatten(),
        None => None,
    };
    let cb = callbacks_of(l, RKind::Object, &arg(a, 2))?;
    let r = Rc::new(Reactor { kind: RKind::Object, data: arg(a, 1), callbacks: cb, owners, dwg, added: Cell::new(false) });
    Ok(add(l, r))
}
fn f_add(l: &mut Lisp, a: &[V]) -> Result<V, LErr> {
    arity(a, 1, 1)?;
    let r = as_reactor(l, &arg(a, 0))?;
    Ok(add(l, r))
}
fn f_remove(l: &mut Lisp, a: &[V]) -> Result<V, LErr> {
    arity(a, 1, 1)?;
    let r = as_reactor(l, &arg(a, 0))?;
    if !r.added.get() {
        return Ok(V::Nil);
    }
    drop_reactor(l, &r);
    changed(l);
    Ok(V::Reactor(r))
}
fn f_added_p(l: &mut Lisp, a: &[V]) -> Result<V, LErr> {
    arity(a, 1, 1)?;
    let r = as_reactor(l, &arg(a, 0))?;
    Ok(if r.added.get() { V::Sym(crate::syms::S_T) } else { V::Nil })
}
fn f_data(l: &mut Lisp, a: &[V]) -> Result<V, LErr> {
    arity(a, 1, 1)?;
    Ok(as_reactor(l, &arg(a, 0))?.data.clone())
}

/// The added reactors of the asked types (all with none) as `((type reactor…) …)`.
fn groups(l: &mut Lisp, types: &[V]) -> Vec<(V, Vec<Rc<Reactor>>)> {
    let mut out = Vec::new();
    for k in KINDS {
        let s = l.fsym(k.key());
        if !types.is_empty() && !types.iter().any(|t| matches!(t, V::Sym(x) if *x == s)) {
            continue;
        }
        let rs: Vec<Rc<Reactor>> = l.reactors.iter().filter(|r| r.kind == k).cloned().collect();
        if !rs.is_empty() {
            out.push((V::Sym(s), rs));
        }
    }
    out
}
fn group_value(g: &(V, Vec<Rc<Reactor>>)) -> V {
    let mut items = vec![g.0.clone()];
    items.extend(g.1.iter().map(|r| V::Reactor(Rc::clone(r))));
    from_vec(items, V::Nil)
}
fn f_reactors(l: &mut Lisp, a: &[V]) -> Result<V, LErr> {
    let g = groups(l, a);
    Ok(from_vec(g.iter().map(group_value).collect(), V::Nil))
}
fn f_remove_all(l: &mut Lisp, a: &[V]) -> Result<V, LErr> {
    let gone = groups(l, a);
    if gone.is_empty() {
        return Ok(V::Nil);
    }
    for g in &gone {
        for r in &g.1 {
            drop_reactor(l, r);
        }
    }
    changed(l);
    Ok(from_vec(gone.iter().map(group_value).collect(), V::Nil))
}

/// Install, in reactors.js's order.
pub fn install(l: &mut Lisp) {
    use Bf::Sync as S;
    l.reactors = Vec::new();
    // the event and type keywords stand for themselves, quoted or not
    let mut names: Vec<String> = KINDS.iter().map(|k| k.key().to_string()).collect();
    for k in KINDS {
        names.extend(k.events().iter().map(|e| format!(":VLR-{e}")));
    }
    for n in names {
        let s = l.fsym(&n);
        l.set(s, V::Sym(s));
    }
    l.def("VLR-COMMAND-REACTOR", S(f_command));
    l.def("VLR-ACDB-REACTOR", S(f_acdb));
    l.def("VLR-OBJECT-REACTOR", S(f_object));
    l.def("VLR-ADD", S(f_add));
    l.def("VLR-REMOVE", S(f_remove));
    l.def("VLR-ADDED-P", S(f_added_p));
    l.def("VLR-DATA", S(f_data));
    l.def("VLR-REACTORS", S(f_reactors));
    l.def("VLR-REMOVE-ALL", S(f_remove_all));
}

fn quoted(l: &mut Lisp, v: V) -> V {
    let q = l.fsym("QUOTE");
    from_vec(vec![V::Sym(q), v], V::Nil)
}

impl Lisp {
    /// `L.clearReactors()`: drop every reactor (Stop, a new worker).
    pub fn clear_reactors(&mut self) {
        for r in &self.reactors {
            r.added.set(false);
        }
        self.reactors.clear();
        changed(self);
    }

    /// `L.react(events)`: the callbacks of the reactors added, for what the drawing side saw. A callback's own errors are printed
    /// (or go to *error*) and nothing else stops; only Esc / Stop ends the batch.
    pub async fn react(&mut self, events: &[ReactEvent]) -> Outcome {
        for ev in events {
            let live: Vec<Rc<Reactor>> = self.reactors.clone();
            for r in live {
                if !r.added.get() {
                    continue;
                }
                if self.stopped.get() {
                    return Outcome { ok: false, value: V::Nil, error: None, cancel: true };
                }
                let call: Option<(V, Vec<V>)> = match ev {
                    ReactEvent::Cmd { event, name } => {
                        if r.kind == RKind::Command {
                            r.callback(&event.to_uppercase())
                                .map(|f| (f.clone(), vec![V::Reactor(Rc::clone(&r)), from_vec(vec![V::str(name)], V::Nil)]))
                        } else {
                            None
                        }
                    }
                    ReactEvent::Db { event, id, dwg } => {
                        if r.kind == RKind::Acdb {
                            r.callback(&format!("OBJECT{}", event.to_uppercase())).map(|f| {
                                (f.clone(), vec![V::Reactor(Rc::clone(&r)), from_vec(vec![V::Ename(Rc::new(EId::N(*id)))], V::Nil)])
                            })
                        } else if r.kind == RKind::Object && event != "appended" && r.dwg == *dwg && r.owners.contains(id) {
                            r.callback(&event.to_uppercase()).map(|f| {
                                let h = V::Vla(Rc::new(VlaH { kind: "Ent".into(), key: Some(VKey::Num(*id as f64)), tag: None }));
                                (f.clone(), vec![h, V::Reactor(Rc::clone(&r)), V::Nil])
                            })
                        } else {
                            None
                        }
                    }
                };
                let Some((f, args)) = call else { continue };
                // the Acdb callback is `(r (ename))`; the Object callback `(vla r nil)`; the Command callback `(r (name))`
                // a symbol is called by name (an unbound one is the error `*error*` hears); a function value is quoted
                let head = if matches!(f, V::Sym(_)) { f } else { quoted(self, f) };
                let mut form = vec![head];
                for a in args {
                    form.push(quoted(self, a));
                }
                let o = self.top(vec![from_vec(form, V::Nil)]).await;
                if o.cancel {
                    return Outcome { ok: false, value: V::Nil, error: o.error, cancel: true };
                }
            }
        }
        Outcome { ok: true, value: V::Nil, error: None, cancel: false }
    }
}
