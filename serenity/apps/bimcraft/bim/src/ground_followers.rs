//! ground-followers.js (MW.516, the JavaScript 0.17.0 `app/ground-followers.js`): what stands on the site's ground (fences, columns,
//! wall bases) registers a function here, and res-terrain.js runs them all after the ground or a pad changed, in the same undo step.
//! MW.1182: what must also be set again when a level moves has a second list. The JavaScript keeps the two lists at module level; here
//! a [`Followers<W>`] holds one list of functions over the model `W` the caller works on (`fn(&mut W) -> f64`, the count of what
//! the follower changed).

/// A list of followers: each is run with the model and says how many things it changed.
pub struct Followers<W> {
    list: Vec<fn(&mut W) -> f64>,
}
impl<W> Default for Followers<W> {
    fn default() -> Self {
        Followers { list: Vec::new() }
    }
}
impl<W> Followers<W> {
    pub fn new() -> Self {
        Self::default()
    }
    /// `addGroundFollower(fn)` / `addLevelFollower(fn)`: the same function is kept once
    pub fn add(&mut self, f: fn(&mut W) -> f64) {
        if !self.list.iter().any(|g| std::ptr::fn_addr_eq(*g, f)) {
            self.list.push(f);
        }
    }
    /// `runGroundFollowers(w)` / `runLevelFollowers(w)`: the sum of what the followers return (a result that is not a number counts 0)
    pub fn run(&self, w: &mut W) -> f64 {
        let mut n = 0.0;
        for f in &self.list {
            let r = f(w);
            n += if r.is_nan() { 0.0 } else { r };
        }
        n
    }
}
/// The two lists of ground-followers.js: `ground` (`addGroundFollower`, `runGroundFollowers`) and `level` (`addLevelFollower`,
/// `runLevelFollowers`).
pub struct GroundFollowers<W> {
    pub ground: Followers<W>,
    pub level: Followers<W>,
}
impl<W> Default for GroundFollowers<W> {
    fn default() -> Self {
        GroundFollowers { ground: Followers::new(), level: Followers::new() }
    }
}
impl<W> GroundFollowers<W> {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn add_ground_follower(&mut self, f: fn(&mut W) -> f64) {
        self.ground.add(f);
    }
    pub fn run_ground_followers(&self, w: &mut W) -> f64 {
        self.ground.run(w)
    }
    pub fn add_level_follower(&mut self, f: fn(&mut W) -> f64) {
        self.level.add(f);
    }
    pub fn run_level_followers(&self, w: &mut W) -> f64 {
        self.level.run(w)
    }
}
