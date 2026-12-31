//! `cleanBcfGuid` of model.js and `bcfMovedOn` of slip.js (0.17.0, LR.17): the BCF issue a markup was imported as goes on with it when the markup is carried to a new
//! revision of the sheet. The markup type here keeps no `bcfGuid` field yet, so both take what they read as arguments.

use crate::model::Reply;

/// `cleanBcfGuid(v)`: the GUID of the BCF topic a markup was imported as (8-4-4-4-12 hex, lowercased), or None. Untrusted.
pub fn clean_bcf_guid(v: &str) -> Option<String> {
    let groups: Vec<&str> = v.split('-').collect();
    let sizes = [8_usize, 4, 4, 4, 12];
    let ok = groups.len() == sizes.len() && groups.iter().zip(sizes).all(|(g, n)| g.len() == n && g.bytes().all(|b| b.is_ascii_hexdigit()));
    ok.then(|| v.to_ascii_lowercase())
}

/// What a markup imported from BCF changes to once it is carried: no topic of its own any more, and the replies that came with the topic (`bcf-…` ids) given ids of
/// their own so the copy and the one left behind do not share them.
#[derive(Clone, Debug, PartialEq)]
pub struct MovedOn {
    pub replies: Vec<Reply>,
}

/// `bcfMovedOn(m)`: what the markup left behind changes to (its `bcfGuid` becomes null), or None when it was not imported from BCF. `new_id` makes a fresh id.
pub fn bcf_moved_on(bcf_guid: Option<&str>, replies: &[Reply], new_id: &mut dyn FnMut() -> String) -> Option<MovedOn> {
    bcf_guid.filter(|g| !g.is_empty())?;
    let replies = replies.iter().map(|r| if r.id.starts_with("bcf-") { Reply { id: new_id(), ..r.clone() } } else { r.clone() }).collect();
    Some(MovedOn { replies })
}
