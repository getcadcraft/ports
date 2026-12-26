//! speed-meter.js: the numbers behind the Speed meter in the 3D view (0.13 MW.117). No DOM, no clock: the page hands in
//! the millisecond times.
//!
//! Frames belong to one run when their starts are less than [`RUN_GAP`] (250 ms) apart. `fps` is the rate over the last
//! second of the run (frames − 1 over the time they span); a run of one frame has no rate. When the last frame ended more
//! than [`REST_AFTER`] (500 ms) ago the state is "resting" and `fps` and `frame_ms` are None. `worst_ms` = the longest
//! of the last 5 s; `graph` = the gaps of the last 10 s, at most 300. `memory_estimate` counts what the model's buffers
//! and textures hold. `bytesText` formats with the browser's `Intl.NumberFormat` and the language file, so it is not here.

pub const RUN_GAP: f64 = 250.0;
pub const REST_AFTER: f64 = 500.0;
pub const WORST_SPAN: f64 = 5000.0;
pub const GRAPH_SPAN: f64 = 10000.0;
pub const GRAPH_MAX: usize = 300;

#[derive(Clone, Copy, Debug)]
struct Frame {
    s: f64,
    e: f64,
    /// ms since the previous start inside the same run
    gap: Option<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct Meter {
    frames: Vec<Frame>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    /// "drawing" | "resting"
    pub state: &'static str,
    pub fps: Option<f64>,
    pub frame_ms: Option<f64>,
    pub worst_ms: f64,
    pub graph: Vec<f64>,
}

/// `Meter()`
pub fn meter() -> Meter {
    Meter::default()
}

impl Meter {
    pub fn new() -> Meter {
        Meter::default()
    }

    fn prune(&mut self, now: f64) {
        let cut = now - GRAPH_SPAN - 1000.0;
        if self.frames.first().is_some_and(|f| f.e < cut) {
            self.frames.retain(|f| f.e >= cut);
        }
    }

    /// Once per drawn frame (milliseconds): a start or end that is not a finite number is ignored.
    pub fn frame(&mut self, t_start: f64, t_end: f64) {
        if !t_start.is_finite() || !t_end.is_finite() {
            return;
        }
        let gap = match self.frames.last() {
            Some(l) if t_start - l.s >= 0.0 && t_start - l.s < RUN_GAP => Some(t_start - l.s),
            _ => None,
        };
        self.frames.push(Frame { s: t_start, e: crate::js::max(t_end, t_start), gap });
        self.prune(t_end);
    }

    pub fn reset(&mut self) {
        self.frames.clear();
    }

    pub fn read(&self, now: f64) -> Reading {
        let mut out = Reading { state: "resting", fps: None, frame_ms: None, worst_ms: 0.0, graph: Vec::new() };
        let mut worst = 0.0f64;
        let mut graph = Vec::new();
        for f in &self.frames {
            if f.e > now {
                continue;
            }
            if now - f.e <= WORST_SPAN {
                worst = crate::js::max(crate::js::max(worst, f.e - f.s), f.gap.unwrap_or(0.0));
            }
            if let Some(g) = f.gap {
                if now - f.e <= GRAPH_SPAN {
                    graph.push(g);
                }
            }
        }
        out.worst_ms = worst;
        out.graph = if graph.len() > GRAPH_MAX { graph[graph.len() - GRAPH_MAX..].to_vec() } else { graph };
        let mut i = self.frames.len() as isize - 1;
        while i >= 0 && self.frames[i as usize].e > now {
            i -= 1;
        }
        if i < 0 || now - self.frames[i as usize].e > REST_AFTER {
            return out;
        }
        let last_f = self.frames[i as usize];
        let Some(last_gap) = last_f.gap else { return out };
        let (mut n, mut first, mut j) = (1.0f64, last_f, i as usize);
        while j > 0 && self.frames[j].gap.is_some() && last_f.s - self.frames[j - 1].s < 1000.0 {
            j -= 1;
            n += 1.0;
            first = self.frames[j];
        }
        let span = last_f.s - first.s;
        out.state = "drawing";
        out.fps = if span > 0.0 { Some(crate::js::round((n - 1.0) / span * 10000.0) / 10.0) } else { None };
        out.frame_ms = Some(last_gap);
        out
    }
}

/// One attribute of a geometry: `count × itemSize × bytesPerElement`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Attribute {
    pub count: f64,
    pub item_size: f64,
    pub bytes_per_element: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Geometry {
    pub attributes: Vec<Attribute>,
    pub index_count: f64,
    pub index_bytes: f64,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Texture {
    pub width: f64,
    pub height: f64,
    pub bytes_per_pixel: f64,
    pub mipmaps: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Memory {
    pub geometry_bytes: f64,
    pub texture_bytes: f64,
    pub total: f64,
}

/// A figure that is bad or missing counts as 0.
fn num(x: f64) -> f64 {
    if x.is_finite() && x > 0.0 {
        x
    } else {
        0.0
    }
}

pub fn memory_estimate(geometries: &[Geometry], textures: &[Texture]) -> Memory {
    let (mut geometry_bytes, mut texture_bytes) = (0.0, 0.0);
    for g in geometries {
        for a in &g.attributes {
            geometry_bytes += num(a.count) * num(a.item_size) * num(a.bytes_per_element);
        }
        geometry_bytes += num(g.index_count) * num(g.index_bytes);
    }
    for x in textures {
        let b = num(x.width) * num(x.height) * num(x.bytes_per_pixel);
        texture_bytes += if x.mipmaps { b * 4.0 / 3.0 } else { b };
    }
    texture_bytes = crate::js::round(texture_bytes);
    Memory { geometry_bytes, texture_bytes, total: geometry_bytes + texture_bytes }
}
