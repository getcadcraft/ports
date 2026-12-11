//! What an update check answered and what the start screen says about updates, as language keys: Studio 0.14.0's
//! `hub/updates.js`, function for function (`updateOutcome`, `lastKey`, `updatesView`, `progressView`, `bytesText`,
//! `errorDetail`). No window toolkit here.
//!
//! This build has no updater and no network client, so the one state it shows is [`this_build`]: no feed, nothing to
//! check, the installed version. The rest is the reference's rule for a shell that has an updater; it is ported with the
//! reference's answers so that state has one source when a shell gains one. `engineLabel` (the web engine's name from
//! its user-agent text) is left out: there is no web engine here.

use cc_cad::js;

/// `cc_updates_status`: what the shell says about this copy's updates.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub available: bool,
    pub auto: bool,
    pub auto_allowed: bool,
    /// `feed` | `notify` | `package`
    pub source: String,
    /// `store` | `appinstaller` | `sideloaded` (packages only)
    pub route: String,
    pub edition: String,
    pub version: String,
    pub platform: String,
    pub busy: bool,
    pub last: Option<Last>,
    pub flatpak: bool,
    pub progress: Option<Progress>,
}

/// The last check.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Last {
    /// milliseconds since 1970 (0 = never)
    pub at: f64,
    pub outcome: String,
    pub latest: String,
    pub notes: String,
    pub detail: Option<String>,
}

/// The shell's download progress.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Progress {
    pub phase: String,
    pub got: f64,
    pub total: f64,
    pub percent: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LastView {
    pub at: f64,
    pub key: String,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Latest {
    pub same: bool,
    pub version: String,
    pub notes: String,
}

/// The words for a download in progress: the key, its `{got}` / `{total}` / `{percent}` fills, the bar's value.
#[derive(Clone, Debug, PartialEq)]
pub struct ProgressView {
    pub key: &'static str,
    pub vars: Vec<(&'static str, String)>,
    pub percent: Option<u8>,
    pub installing: bool,
}

/// What Settings › Updates and the start screen's Updates part show (keys and values).
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub edition: &'static str,
    pub version: String,
    pub platform: Option<&'static str>,
    pub needs: Option<&'static str>,
    pub from: Option<&'static str>,
    pub last: Option<LastView>,
    pub progress: Option<ProgressView>,
    pub latest: Option<Latest>,
    pub check_disabled: bool,
    pub check_why: Option<&'static str>,
    pub install: Option<&'static str>,
    pub auto_shown: bool,
    pub auto_on: bool,
    pub auto_hint: &'static str,
    pub auto_note: Option<&'static str>,
}

/// Is a check's answer good news or a failure?
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Info,
    Error,
}

/// The failure codes the shell names (`BAD`) as their keys.
fn bad_key(code: &str) -> Option<&'static str> {
    Some(match code {
        "no_build" => "updates.err.no_build",
        "network" => "updates.err.network",
        "feed" => "updates.err.feed",
        "signature" => "updates.err.signature",
        "install" => "updates.err.install",
        "not_store" => "updates.err.not_store",
        _ => return None,
    })
}

/// The first `n` UTF-16 units of a text (`String.prototype.slice(0, n)`).
fn slice16(s: &str, n: usize) -> String {
    let units: Vec<u16> = s.encode_utf16().take(n).collect();
    String::from_utf16_lossy(&units)
}

/// `errorDetail(error)`: what the shell said after the code in "code: text", white space made single, cut at 200; ''
/// when there is none.
pub fn error_detail(message: &str) -> String {
    let code_len = message.bytes().take_while(|b| b.is_ascii_lowercase() || *b == b'_').count();
    let rest = message.get(code_len..).unwrap_or("");
    let Some(text) = rest.strip_prefix(": ") else { return String::new() };
    if code_len == 0 || text.is_empty() {
        return String::new();
    }
    let joined = text.split(js::is_ws).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    slice16(&joined, 200)
}

/// `bytesText(n)`: "412.3 MB" (decimal, as the download page says sizes).
pub fn bytes_text(n: f64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let raw = if n.is_nan() || n == 0.0 { 0.0 } else { n };
    let mut v = raw;
    let mut i = 0usize;
    while v >= 1000.0 && i < UNITS.len().saturating_sub(1) {
        v /= 1000.0;
        i = i.saturating_add(1);
    }
    if i == 0 {
        return format!("{} B", js::num_to_string(raw));
    }
    format!("{} {}", js::to_fixed(v, 1), UNITS.get(i).copied().unwrap_or("TB"))
}

/// `progressView(p)`: None when nothing is downloading.
pub fn progress_view(p: Option<&Progress>) -> Option<ProgressView> {
    let p = p?;
    // `p.percent | 0`, kept between 0 and 100: a whole number of that range
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let whole = js::int32(p.percent).clamp(0.0, 100.0) as u8;
    match p.phase.as_str() {
        "installing" => {
            Some(ProgressView { key: "updates.installing", vars: Vec::new(), percent: (p.total > 0.0).then_some(100), installing: true })
        }
        "downloading" if p.total > 0.0 => Some(ProgressView {
            key: "updates.progress",
            vars: vec![("got", bytes_text(p.got)), ("total", bytes_text(p.total)), ("percent", whole.to_string())],
            percent: Some(whole),
            installing: false,
        }),
        "downloading" => {
            Some(ProgressView { key: "updates.progress.unknown", vars: vec![("got", bytes_text(p.got))], percent: None, installing: false })
        }
        _ => None,
    }
}

/// `updateOutcome(result, error)`: the key, whether it is a failure, and the shell's own words when it failed. `error`
/// = (the code, the whole message).
pub fn update_outcome(result: Option<&str>, error: Option<(&str, &str)>) -> (String, Kind, String) {
    if let Some((code, message)) = error {
        let detail = error_detail(message);
        return match bad_key(code) {
            Some(k) => (k.to_string(), if code == "no_build" { Kind::Info } else { Kind::Error }, detail),
            None => ("updates.failed".to_string(), Kind::Error, detail),
        };
    }
    let key = match result {
        Some("current") => "updates.current",
        Some("declined") => "updates.declined",
        Some("busy") => "updates.busy",
        Some("off") => "updates.none",
        Some("download") => "updates.download",
        Some("installing") => "updates.installing",
        _ => "updates.done",
    };
    (key.to_string(), Kind::Info, String::new())
}

/// `lastKey(outcome)`: the words for a last check's outcome.
pub fn last_key(outcome: &str) -> &'static str {
    match outcome {
        "current" => "updates.last.current",
        "available" => "updates.last.available",
        "declined" => "updates.last.declined",
        "download" => "updates.last.download",
        "installing" => "updates.last.installing",
        "installed" => "updates.last.installed",
        other => bad_key(other).unwrap_or("updates.failed"),
    }
}

/// `updatesView(status)`.
pub fn updates_view(st: &Status) -> View {
    let from = if st.flatpak {
        Some("updates.from.flatpak")
    } else if st.source == "package" {
        Some(match st.route.as_str() {
            "store" => "updates.from.store",
            "appinstaller" => "updates.from.appinstaller",
            _ => "updates.from.sideloaded",
        })
    } else {
        match st.source.as_str() {
            "feed" => Some("updates.from.site"),
            "notify" => Some("updates.from.notify"),
            _ => None,
        }
    };
    let last = st.last.as_ref().filter(|l| l.at != 0.0 && !l.at.is_nan());
    let latest = last.and_then(|l| {
        if l.outcome == "current" || l.outcome == "installed" || (!l.latest.is_empty() && l.latest == st.version) {
            Some(Latest { same: true, version: st.version.clone(), notes: String::new() })
        } else if !l.latest.is_empty() {
            Some(Latest { same: false, version: l.latest.clone(), notes: l.notes.clone() })
        } else {
            None
        }
    });
    let offer = latest.as_ref().is_some_and(|x| !x.same)
        && last.is_some_and(|l| matches!(l.outcome.as_str(), "available" | "declined" | "install" | "network"));
    let install_key = if st.source == "notify" {
        "updates.install.download"
    } else if st.route == "store" {
        "updates.install.store"
    } else {
        "updates.install"
    };
    View {
        edition: match st.edition.as_str() {
            "installer" => "updates.edition.installer",
            "portable" => "updates.edition.portable",
            "msix-web" => "updates.edition.msix-web",
            "msix-store" => "updates.edition.msix-store",
            "deb" => "updates.edition.deb",
            "appimage" => "updates.edition.appimage",
            "dmg" => "updates.edition.dmg",
            "flatpak" => "updates.edition.flatpak",
            _ => "updates.edition.unknown",
        },
        version: st.version.clone(),
        platform: match st.platform.as_str() {
            "windows" => Some("updates.platform.windows"),
            "linux" => Some("updates.platform.linux"),
            "macos" => Some("updates.platform.macos"),
            _ => None,
        },
        needs: match st.platform.as_str() {
            "windows" => Some("updates.needs.windows"),
            "macos" => Some("updates.needs.macos"),
            "linux" => Some("updates.needs.linux"),
            _ => None,
        },
        from,
        last: last.map(|l| LastView {
            at: l.at,
            key: last_key(&l.outcome).to_string(),
            detail: if bad_key(&l.outcome).is_some() {
                l.detail.as_deref().map(|d| slice16(d, 200)).unwrap_or_default()
            } else {
                String::new()
            },
        }),
        progress: progress_view(st.progress.as_ref()),
        latest,
        check_disabled: !st.available || st.busy,
        check_why: if !st.available {
            Some(if st.flatpak { "updates.why.flatpak" } else { "updates.why.none" })
        } else if st.busy {
            Some("updates.why.busy")
        } else {
            None
        },
        install: (offer && st.available && !st.busy).then_some(install_key),
        auto_shown: st.auto_allowed,
        auto_on: st.auto,
        auto_hint: "updates.auto.daily",
        auto_note: (st.available && !st.auto_allowed && st.source == "package" && st.route == "store").then_some("updates.auto.windows"),
    }
}

/// This build's status: no updater, no feed, never checked; the version is the workspace's.
pub fn this_build() -> Status {
    Status { version: env!("CARGO_PKG_VERSION").to_string(), ..Status::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every expected value below is what Studio 0.14.0's `hub/updates.js` answered under node for the same input.
    #[test]
    fn the_view_is_the_reference_s() {
        // a build with no updater (this one): nothing to check, and why
        let none = updates_view(&Status {
            edition: "serenity".into(),
            version: "0.14.0".into(),
            platform: "serenityos".into(),
            ..Status::default()
        });
        assert_eq!(
            (none.edition, none.version.as_str(), none.platform, none.needs, none.from, none.check_disabled, none.check_why),
            ("updates.edition.unknown", "0.14.0", None, None, None, true, Some("updates.why.none"))
        );
        assert!(none.last.is_none() && none.progress.is_none() && none.latest.is_none() && none.install.is_none());
        assert_eq!((none.auto_shown, none.auto_on, none.auto_hint, none.auto_note), (false, false, "updates.auto.daily", None));
        let own = updates_view(&this_build());
        assert_eq!((own.check_disabled, own.check_why, own.version.as_str()), (true, Some("updates.why.none"), env!("CARGO_PKG_VERSION")));

        // a Linux .deb with a feed: an update was found
        let feed = updates_view(&Status {
            available: true,
            auto: true,
            auto_allowed: true,
            source: "feed".into(),
            edition: "deb".into(),
            version: "0.13.0".into(),
            platform: "linux".into(),
            last: Some(Last {
                at: 1_765_400_000_000.0,
                outcome: "available".into(),
                latest: "0.14.0".into(),
                notes: "New tools".into(),
                detail: None,
            }),
            ..Status::default()
        });
        assert_eq!(
            (feed.edition, feed.platform, feed.needs, feed.from),
            ("updates.edition.deb", Some("updates.platform.linux"), Some("updates.needs.linux"), Some("updates.from.site"))
        );
        assert_eq!(feed.last, Some(LastView { at: 1_765_400_000_000.0, key: "updates.last.available".into(), detail: String::new() }));
        assert_eq!(feed.latest, Some(Latest { same: false, version: "0.14.0".into(), notes: "New tools".into() }));
        assert_eq!((feed.check_disabled, feed.check_why, feed.install), (false, None, Some("updates.install")));
        assert_eq!((feed.auto_shown, feed.auto_on, feed.auto_note), (true, true, None));

        // a Store package, busy, downloading
        let store = updates_view(&Status {
            available: true,
            source: "package".into(),
            route: "store".into(),
            edition: "msix-store".into(),
            version: "0.14.0".into(),
            platform: "windows".into(),
            busy: true,
            last: Some(Last { at: 5.0, outcome: "current".into(), ..Last::default() }),
            progress: Some(Progress { phase: "downloading".into(), got: 41_230_000.0, total: 412_300_000.0, percent: 10.0 }),
            ..Status::default()
        });
        assert_eq!((store.edition, store.from), ("updates.edition.msix-store", Some("updates.from.store")));
        assert_eq!(store.latest, Some(Latest { same: true, version: "0.14.0".into(), notes: String::new() }));
        assert_eq!((store.check_disabled, store.check_why, store.install), (true, Some("updates.why.busy"), None));
        assert_eq!(store.auto_note, Some("updates.auto.windows"));
        assert_eq!(
            store.progress,
            Some(ProgressView {
                key: "updates.progress",
                vars: vec![("got", "41.2 MB".into()), ("total", "412.3 MB".into()), ("percent", "10".into())],
                percent: Some(10),
                installing: false
            })
        );

        // a Flatpak: Flatpak updates it; a failed last check keeps 200 characters of what the shell said
        let flat = updates_view(&Status {
            flatpak: true,
            edition: "flatpak".into(),
            version: "0.14.0".into(),
            platform: "linux".into(),
            last: Some(Last {
                at: 7.0,
                outcome: "network".into(),
                latest: "0.15.0".into(),
                notes: String::new(),
                detail: Some("x".repeat(300)),
            }),
            ..Status::default()
        });
        assert_eq!(
            (flat.edition, flat.from, flat.check_why),
            ("updates.edition.flatpak", Some("updates.from.flatpak"), Some("updates.why.flatpak"))
        );
        assert_eq!(flat.last, Some(LastView { at: 7.0, key: "updates.err.network".into(), detail: "x".repeat(200) }));
        assert_eq!(flat.latest, Some(Latest { same: false, version: "0.15.0".into(), notes: String::new() }));
        assert_eq!(flat.install, None, "nothing can be installed where no check is available");
    }

    #[test]
    fn outcomes_sizes_and_progress_are_the_reference_s() {
        for (result, key) in [
            ("current", "updates.current"),
            ("declined", "updates.declined"),
            ("busy", "updates.busy"),
            ("off", "updates.none"),
            ("download", "updates.download"),
            ("installing", "updates.installing"),
            ("weird", "updates.done"),
        ] {
            assert_eq!(update_outcome(Some(result), None), (key.to_string(), Kind::Info, String::new()), "{result}");
        }
        assert_eq!(update_outcome(None, None).0, "updates.done");
        for (code, message, key, kind, detail) in [
            ("no_build", "no_build: nothing for this system", "updates.err.no_build", Kind::Info, "nothing for this system"),
            ("network", "network", "updates.err.network", Kind::Error, ""),
            ("feed", "feed: HTTP 400   bad_edition", "updates.err.feed", Kind::Error, "HTTP 400 bad_edition"),
            ("strange", "strange: what", "updates.failed", Kind::Error, "what"),
            ("", "", "updates.failed", Kind::Error, ""),
        ] {
            assert_eq!(update_outcome(None, Some((code, message))), (key.to_string(), kind, detail.to_string()), "{code}");
        }
        for (outcome, key) in [
            ("current", "updates.last.current"),
            ("available", "updates.last.available"),
            ("declined", "updates.last.declined"),
            ("download", "updates.last.download"),
            ("installing", "updates.last.installing"),
            ("installed", "updates.last.installed"),
            ("network", "updates.err.network"),
            ("nonsense", "updates.failed"),
        ] {
            assert_eq!(last_key(outcome), key);
        }
        for (n, text) in [
            (0.0, "0 B"),
            (999.0, "999 B"),
            (1000.0, "1.0 KB"),
            (1500.0, "1.5 KB"),
            (412_300_000.0, "412.3 MB"),
            (1e12, "1.0 TB"),
            (5e15, "5000.0 TB"),
            (-5.0, "-5 B"),
            (f64::NAN, "0 B"),
        ] {
            assert_eq!(bytes_text(n), text, "{n}");
        }
        let p = |phase: &str, got: f64, total: f64, percent: f64| Progress { phase: phase.into(), got, total, percent };
        assert_eq!(progress_view(None), None);
        assert_eq!(progress_view(Some(&p("idle", 0.0, 0.0, 0.0))), None);
        assert_eq!(
            progress_view(Some(&p("installing", 0.0, 0.0, 0.0))),
            Some(ProgressView { key: "updates.installing", vars: Vec::new(), percent: None, installing: true })
        );
        assert_eq!(progress_view(Some(&p("installing", 0.0, 9.0, 0.0))).and_then(|v| v.percent), Some(100));
        assert_eq!(
            progress_view(Some(&p("downloading", 5.0, 0.0, 0.0))),
            Some(ProgressView { key: "updates.progress.unknown", vars: vec![("got", "5 B".into())], percent: None, installing: false })
        );
        for (percent, whole) in [(25.9, 25u8), (250.0, 100), (-3.0, 0), (f64::NAN, 0)] {
            let v = progress_view(Some(&p("downloading", 50.0, 200.0, percent))).expect("downloading");
            assert_eq!((v.key, v.percent), ("updates.progress", Some(whole)), "{percent}");
            assert_eq!(v.vars, vec![("got", "50 B".to_string()), ("total", "200 B".to_string()), ("percent", whole.to_string())]);
        }
    }

    /// The keys this module can answer are in the hub's words (0.5's file or 0.14.0's additions).
    #[test]
    fn every_key_has_words() {
        let has = |k: &str| crate::lang::STUDIO.en().contains_key(k) || crate::lang::STUDIO_0140.en().contains_key(k);
        for k in [
            "updates.none",
            "updates.done",
            "updates.failed",
            "updates.current",
            "updates.declined",
            "updates.busy",
            "updates.download",
            "updates.installing",
            "updates.err.no_build",
            "updates.err.network",
            "updates.err.feed",
            "updates.err.signature",
            "updates.err.install",
            "updates.err.not_store",
            "updates.edition.unknown",
            "updates.edition.deb",
            "updates.edition.flatpak",
            "updates.platform.linux",
            "updates.needs.linux",
            "updates.from.site",
            "updates.from.notify",
            "updates.from.store",
            "updates.from.appinstaller",
            "updates.from.sideloaded",
            "updates.from.flatpak",
            "updates.last.current",
            "updates.last.installed",
            "updates.install",
            "updates.install.download",
            "updates.install.store",
            "updates.why.busy",
            "updates.why.none",
            "updates.why.flatpak",
            "updates.auto.daily",
            "updates.auto.windows",
            "updates.progress",
            "updates.progress.unknown",
        ] {
            assert!(has(k), "{k}");
        }
    }
}
