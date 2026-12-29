//! cadui-cmdline.js `spaceSends` (CadCraft 0.17.0): does the Space bar send the command line (like Enter)? It does, unless the
//! prompt takes text (then Space is a letter, unless the prompt says a space ends it) or a LISP form is being typed. The rest of
//! the file mounts the command line in the page (DOM): the `ui` track.

/// `spaceSends({ expects, spaceEnds, lisp })`: `expects` is what the prompt waits for (`None` = no prompt kind).
pub fn space_sends(expects: Option<&str>, space_ends: bool, lisp: bool) -> bool {
    (expects != Some("string") || space_ends) && !lisp
}
