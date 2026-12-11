//! LAYTRANS (laytrans-cmd.js, CadCraft 0.14.0 MW.371): pair the layers of a drawing with the layers of a standard and
//! translate them. The rules are `cc_cad::laytrans`; translating is one undo step.
//!
//! In the reference the command is a window, and where there is no window it prints its help line and ends. Here the
//! window is the host's ([`crate::Host::lay_trans`]); without one, and as `-LAYTRANS`, the same work is asked for on the
//! command line, so a script or an agent reaches it. The prompts are the window's own buttons and lists, word for word:
//!
//! ```text
//! Translate layers [Pair / Pair equal names (E) / Unpair / Standard from a drawing… / Use this drawing's layers (D) /
//!                   Load map… / Save map… (M) / Translate / ? / Close]
//!   Pair      a layer of this drawing, then a layer of the standard (or a name the standard does not have)
//!   E         every layer whose name the standard has in any capitals
//!   Unpair    a layer of this drawing
//!   S, L, M   as the window's buttons, where the host can open and hand over files
//!   ?         the standard in use, the layers not yet paired with their object counts, and the pairs
//! ```

use cc_cad::layertools::MergeError;
use cc_cad::laytrans::{Failure, Pair, StdLayer, TranslateError, auto_pair, clean_map, count_by_layer, map_file, standard_of};
use cc_cad::laytrans::{standard_of_layers, translate};
use serde_json::Value;

use crate::engine::{Ctx, Opts, Pick, R, Reply};
use crate::prompt::Kind;

/// What the window keeps while it is open: the pairs, and the standard (None = this drawing's own layers).
struct Work {
    pairs: Vec<Pair>,
    /// each pair's drawing layer in lower case, in step with `pairs` (a map file may bring 5000 pairs: a layer's pair
    /// is found without lowering every name again)
    keys: Vec<String>,
    standard: Option<Vec<StdLayer>>,
    std_name: String,
}

fn low(s: &str) -> String {
    s.to_lowercase()
}
fn is_fixed(n: &str) -> bool {
    n == "0" || low(n) == "defpoints"
}
/// A pair as the window's list shows it.
fn row(p: &Pair) -> String {
    format!("  {}  \u{2192}  {}", p.from, p.to)
}

impl Work {
    /// `addPair(from, to)`: a layer has one pair; a new one takes the old one's place at the end.
    fn add(&mut self, from: &str, to: &str) {
        self.remove(from);
        self.pairs.push(Pair { from: from.to_string(), to: to.to_string() });
        self.keys.push(low(from));
    }
    /// Take away the pair of a layer (its name in any capitals).
    fn remove(&mut self, from: &str) {
        let key = low(from);
        if let Some(i) = self.keys.iter().position(|k| *k == key) {
            self.keys.remove(i);
            if i < self.pairs.len() {
                self.pairs.remove(i);
            }
        }
    }
    fn has(&self, from: &str) -> bool {
        self.keys.contains(&low(from))
    }
    /// The standard's layer names (`standardNames()`).
    fn names(&self, c: &Ctx) -> Vec<String> {
        match &self.standard {
            Some(s) => s.iter().map(|l| l.name.clone()).collect(),
            None => c.doc().layers.keys().cloned().collect(),
        }
    }
    /// The standard translate is given: the loaded one, or this drawing's layers.
    fn std(&self, c: &Ctx) -> Vec<StdLayer> {
        match &self.standard {
            Some(s) => s.clone(),
            None => standard_of_layers(c.doc().layers.values()),
        }
    }
}

fn text(r: &Reply) -> String {
    match r {
        Reply::Str(s) => cc_cad::js::trim(s).to_string(),
        _ => String::new(),
    }
}

/// `?`: what the window shows.
fn list(c: &Ctx, w: &Work) {
    c.print(&c.tv("laytrans.std.source", &[("name", w.std_name.clone())]));
    c.print(&c.t("laytrans.from"));
    {
        let d = c.doc();
        let counts = count_by_layer(&d);
        for n in d.layers.keys() {
            if is_fixed(n) || w.has(n) {
                continue;
            }
            let k = counts.get(n.as_str()).copied().unwrap_or(0);
            c.print(&format!("  {n}  ({})", c.tv("laytrans.objects", &[("n", k.to_string())])));
        }
    }
    c.print(&c.t("laytrans.to"));
    for n in w.names(c) {
        c.print(&format!("  {n}"));
    }
    c.print(&c.t("laytrans.pairs"));
    if w.pairs.is_empty() {
        c.print(&c.t("laytrans.pairs.empty"));
    }
    for p in &w.pairs {
        c.print(&row(p));
    }
}

/// A layer of this drawing by its name in any capitals (asked with the window's "Layers in this drawing").
async fn ask_layer(c: &Ctx) -> R<Option<String>> {
    let typed = text(&c.string(c.t("laytrans.from"), Opts { none: true, ..Opts::default() }).await?);
    if typed.is_empty() {
        return Ok(None);
    }
    let hit = c.doc().layers.keys().find(|n| low(n) == low(&typed)).cloned();
    if hit.is_none() {
        c.print(&c.tv("cmd.layer.none", &[("layer", typed)]));
    }
    Ok(hit)
}

async fn pair(c: &Ctx, w: &mut Work) -> R {
    let Some(from) = ask_layer(c).await? else { return Ok(()) };
    let to = text(&c.string(c.t("laytrans.to"), Opts { none: true, ..Opts::default() }).await?);
    if to.is_empty() {
        return Ok(());
    }
    w.add(&from, &to);
    if let Some(p) = w.pairs.last() {
        c.print(&row(p));
    }
    Ok(())
}

fn pair_equal(c: &Ctx, w: &mut Work) {
    let from: Vec<String> = c.doc().layers.keys().cloned().collect();
    let taken: Vec<String> = w.pairs.iter().map(|p| p.from.clone()).collect();
    let got = auto_pair(&from, &w.names(c), &taken);
    for p in &got {
        w.add(&p.from, &p.to);
        c.print(&row(p));
    }
    if w.pairs.is_empty() {
        c.print(&c.t("laytrans.pairs.empty"));
    }
}

async fn unpair(c: &Ctx, w: &mut Work) -> R {
    let typed = text(&c.string(c.t("laytrans.from"), Opts { none: true, ..Opts::default() }).await?);
    if !typed.is_empty() {
        w.remove(&typed);
    }
    Ok(())
}

/// "Standard from a drawing…": the layers of a drawing or template the person picks, without 0 and Defpoints.
async fn std_from_drawing(c: &Ctx, w: &mut Work) -> R {
    let Some(Some(got)) = c.pick_drawing(c.t("laytrans.std.load")).await? else { return Ok(()) };
    let list: Vec<StdLayer> = standard_of(&Value::Array(got.drawing.layers)).into_iter().filter(|l| !is_fixed(&l.name)).collect();
    if list.is_empty() {
        c.print(&c.t("laytrans.std.none"));
        return Ok(());
    }
    c.print(&c.tv("laytrans.std.loaded", &[("file", got.file_name.clone()), ("n", list.len().to_string())]));
    w.standard = Some(list);
    w.std_name = got.file_name;
    Ok(())
}

/// "Load map…": a map file's pairs for the layers this drawing has, and its standard when it brings one.
async fn load_map(c: &Ctx, w: &mut Work) -> R {
    let title = c.t("laytrans.map.load");
    let p = c.sh().host.borrow_mut().pick_text_file(&title, ".json");
    let file = match p {
        Pick::Unsupported => return Ok(()),
        Pick::Now(f) => f,
        Pick::Later => match c.ask(Kind::File, title, Opts::default()).await? {
            Reply::Files(f) => f.into_iter().next(),
            _ => None,
        },
    };
    let Some(f) = file else { return Ok(()) };
    apply_map(c, w, &f.name, &f.bytes);
    Ok(())
}

/// A map file's bytes (untrusted) put to work: what the window does when one was chosen.
fn apply_map(c: &Ctx, w: &mut Work, name: &str, bytes: &[u8]) {
    let text = String::from_utf8_lossy(bytes);
    let parsed: Option<Value> = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok();
    let Some(m) = parsed.as_ref().and_then(clean_map) else {
        c.print(&c.t("laytrans.map.bad"));
        return;
    };
    // the drawing's own spelling of each layer, by its name in lower case (the first of two that differ in capitals
    // only, as the reference's `find` takes it)
    let mut have: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for n in c.doc().layers.keys() {
        have.entry(low(n)).or_insert_with(|| n.clone());
    }
    let mut skipped = 0usize;
    for p in &m.pairs {
        match have.get(&low(&p.from)) {
            Some(n) => w.add(n, &p.to),
            None => skipped = skipped.saturating_add(1),
        }
    }
    let n = m.pairs.len().saturating_sub(skipped);
    if !m.standard.is_empty() {
        w.standard = Some(m.standard);
        w.std_name = name.to_string();
    }
    c.print(&c.tv("laytrans.map.loaded", &[("n", n.to_string()), ("skipped", skipped.to_string())]));
}

/// "Save map…": the pairs and the standard as a map file handed to the person.
fn save_map(c: &Ctx, w: &Work) {
    if w.pairs.is_empty() {
        return;
    }
    let text = map_file(&w.pairs, &w.std(c));
    c.sh().host.borrow_mut().save_blob("layer-map.laymap.json", text.as_bytes(), "application/json");
    c.print(&c.tv("laytrans.map.saved", &[("n", w.pairs.len().to_string())]));
}

/// "Translate": one undo step, or the reason nothing changed.
fn run(c: &Ctx, w: &mut Work) {
    let std = w.std(c);
    let r = translate(&mut c.sh().doc.borrow_mut(), &w.pairs, &std);
    c.flush_notes();
    match r {
        Err(TranslateError::Chain { layer }) => c.print(&c.tv("laytrans.err.chain", &[("layer", layer)])),
        Err(TranslateError::Nothing { .. }) => c.print(&c.t("laytrans.err.nothing")),
        Err(TranslateError::Failed(why)) => {
            // mergeLayers' own lines (layertools.js), or what the drawing said
            let message = match why {
                Failure::Merge(MergeError::Same) => c.t("cmd.laymrg.same"),
                Failure::Merge(MergeError::NoLayer(layer)) => c.tv("cmd.layer.none", &[("layer", layer)]),
                Failure::Merge(MergeError::Zero) => c.t("cmd.laymrg.zero"),
                Failure::Doc(e) => e.to_string(),
            };
            c.print(&c.tv("laytrans.err.failed", &[("message", message)]));
        }
        Ok(done) => {
            w.pairs.clear();
            w.keys.clear();
            let mut line = c.tv(
                "laytrans.done",
                &[("layers", done.layers.to_string()), ("moved", done.moved.to_string()), ("created", done.created.to_string())],
            );
            if !done.skipped.is_empty() {
                line.push(' ');
                line.push_str(&c.tv("laytrans.skipped", &[("n", done.skipped.len().to_string())]));
            }
            c.print(&line);
        }
    }
}

/// The command line's form of the window: asked until Close (or Enter).
async fn prompts(c: &Ctx) -> R {
    let mut w = Work { pairs: Vec::new(), keys: Vec::new(), standard: None, std_name: c.t("laytrans.std.thisname") };
    loop {
        let (files, text_files, blobs) = {
            let h = c.sh().host.borrow();
            (h.can_pick_files(), h.has_getfiled(), h.can_save_blob())
        };
        let mut options =
            vec![c.opt("P", &c.t("laytrans.pair")), c.opt("E", &c.t("laytrans.autopair")), c.opt("U", &c.t("laytrans.unpair"))];
        if files {
            options.push(c.opt("S", &c.t("laytrans.std.load")));
        }
        options.push(c.opt("D", &c.t("laytrans.std.this")));
        if text_files {
            options.push(c.opt("L", &c.t("laytrans.map.load")));
        }
        if blobs {
            options.push(c.opt("M", &c.t("laytrans.map.save")));
        }
        options.push(c.opt("T", &c.t("laytrans.translate")));
        options.push(c.opt("?", "?"));
        options.push(c.opt("C", &c.t("laytrans.close")));
        let k = match c.keyword(c.t("laytrans.title"), Opts { options, none: true, ..Opts::default() }).await? {
            Reply::Opt(k) => k,
            _ => return Ok(()),
        };
        match k.as_str() {
            "P" => pair(c, &mut w).await?,
            "E" => pair_equal(c, &mut w),
            "U" => unpair(c, &mut w).await?,
            "S" => std_from_drawing(c, &mut w).await?,
            "D" => {
                w.standard = None;
                w.std_name = c.t("laytrans.std.thisname");
                c.print(&c.tv("laytrans.std.source", &[("name", w.std_name.clone())]));
            }
            "L" => load_map(c, &mut w).await?,
            "M" => save_map(c, &w),
            "T" => run(c, &mut w),
            "?" => list(c, &w),
            _ => return Ok(()),
        }
    }
}

/// LAYTRANS: the host's window, or (after the reference's help line) the prompts.
pub async fn laytrans(c: Ctx) -> R {
    if c.sh().host.borrow_mut().lay_trans() {
        return Ok(());
    }
    c.print(&c.t("laytrans.help"));
    prompts(&c).await
}

/// -LAYTRANS: the prompts, window or not.
pub async fn laytrans_line(c: Ctx) -> R {
    prompts(&c).await
}
