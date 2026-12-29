//! `live-session.js` (0.17.0): the open model against its live session. No UI.

/// What `leaveSession` needs of the session's client: whether it is over, whether this window is the host, and the two ways out.
pub trait LiveClient {
    /// `client.final`: the session is over for this window.
    fn is_final(&self) -> bool;
    /// `client.role === 'host'`.
    fn is_host(&self) -> bool;
    /// `client.end()`: the host ends the session for everyone (an error when it is not connected).
    fn end(&mut self) -> Result<(), String>;
    /// `client.leave()`.
    fn leave(&mut self);
}

/// `leaveSession(client)`: this window's part in a live session is over: the host ends it for everyone, anyone else leaves. False when none runs.
pub fn leave_session(client: Option<&mut dyn LiveClient>) -> bool {
    let Some(c) = client else { return false };
    if c.is_final() {
        return false;
    }
    if c.is_host() {
        // not connected: the session is left all the same
        let _ = c.end();
    }
    c.leave();
    true
}
