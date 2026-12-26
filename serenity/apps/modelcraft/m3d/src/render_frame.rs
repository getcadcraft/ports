//! render-frame-mc.js: the render frame guide (0.13 ORS4.44): a frame in the 3D view showing what the picture will
//! contain. The renderer keeps the view's height and takes the picture's aspect for the width. `drawFrame` paints on a
//! canvas and is not ported; `frame_rect` is the maths.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// the picture is wider than the view (the frame is then the whole view)
    pub wider: bool,
}

/// The picture's frame in a view of W × H pixels: full height, width H × aspect, centred.
pub fn frame_rect(w_view: f64, h_view: f64, aspect: f64) -> FrameRect {
    let a = if aspect > 0.0 && aspect.is_finite() { aspect } else { w_view / h_view };
    let w = h_view * a;
    if w >= w_view {
        return FrameRect { x: 0.0, y: 0.0, w: w_view, h: h_view, wider: w > w_view * (1.0 + 1e-9) };
    }
    FrameRect { x: (w_view - w) / 2.0, y: 0.0, w, h: h_view, wider: false }
}
