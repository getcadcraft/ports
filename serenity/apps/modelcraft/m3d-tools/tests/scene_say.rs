//! JS-oracle tests for `cc_m3d_tools::scene_say` (scene-say.js at modelcraft-v0.16.0, Node): `dayTimes` and
//! `hourFor` on seven suns (midnight sun, polar night, southern, equinox) for every named time and hostile hours,
//! `seasonOf`, `seasonDate`, `weatherLook`, `lookFor` on seventeen choices (every refusal text), `variantsFor` and
//! `habitOf` for every kind and season, `spread` (rect, line, avoid, keep, hostile seeds), the seeded `rng`,
//! `placement` and `cleanSay` on hostile saved values.
//! Oracle: `node say.mjs > data/scene_say_oracle.json` (run in the sandbox).

mod m4common;
use cc_m3d_tools::scene_say::*;
use cc_m3d_tools::sun::When;
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/scene_say_oracle.json");

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn n(v: &Value) -> Option<f64> {
    v.as_f64()
}
fn when(v: &Value) -> When {
    let d = When::default();
    When {
        month: n(&v["month"]).unwrap_or(d.month),
        day: n(&v["day"]).unwrap_or(d.day),
        hour: n(&v["hour"]).unwrap_or(d.hour),
        lat: n(&v["lat"]).unwrap_or(d.lat),
        lon: n(&v["lon"]).unwrap_or(d.lon),
        tz: n(&v["tz"]).unwrap_or(d.tz),
        year: d.year,
    }
}
fn sun_in(v: &Value) -> SunIn {
    SunIn {
        month: n(&v["month"]),
        day: n(&v["day"]),
        hour: n(&v["hour"]),
        lat: n(&v["lat"]),
        lon: n(&v["lon"]),
        tz: n(&v["tz"]),
        year: n(&v["year"]),
    }
}
fn opt(x: Option<f64>) -> Value {
    x.map_or(Value::Null, |v| json!(v))
}
fn res(r: Result<Value, String>) -> Value {
    match r {
        Ok(v) => json!({"v": v}),
        Err(e) => json!({"err": e, "name": "RangeError"}),
    }
}

/// The oracle's day suns are partial; the JS fills `month 6, day 21, hour 12 ...` (a 12 o'clock default).
fn full(v: &Value) -> When {
    let mut w = when(v);
    if v["hour"].is_null() {
        w.hour = 12.0;
    }
    w
}

#[test]
fn the_day() {
    let o = oracle(ORACLE);
    for r in list(&o["day"]) {
        let d = day_times(&full(&r[0]));
        same(&json!({"rise": opt(d.rise), "set": opt(d.set), "noon": d.noon, "maxAlt": d.max_alt}), &r[1], &format!("day {}", r[0]));
    }
    for r in list(&o["hour"]) {
        let t = match &r[1] {
            Value::String(s) => TimeArg::Name(s.clone()),
            v => TimeArg::Hour(v.as_f64().unwrap_or(f64::NAN)),
        };
        let got = hour_for(&t, &full(&r[0]))
            .map(|h| json!({"hour": h.hour, "sky": h.sky, "exposure": h.exposure, "night": h.night, "notes": h.notes}));
        same(&res(got), &r[2], &format!("hour {} {}", r[0], r[1]));
    }
}

#[test]
fn seasons_and_weather() {
    let o = oracle(ORACLE);
    for r in list(&o["season"]) {
        if let Some(m) = r[0].as_f64() {
            assert_eq!(json!(season_of(m, r[1].as_f64().unwrap_or(40.0))), r[2], "{r:?}");
        } else {
            let got = season_date(r[0].as_str().unwrap_or(""), r[1].as_f64().unwrap_or(40.0)).map(|(m, d)| json!({"month": m, "day": d}));
            same(&res(got), &r[2], &format!("{r:?}"));
        }
    }
    for r in list(&o["weather"]) {
        let w = r[0].as_str().unwrap_or("undefined");
        same(&res(weather_look(w)), &r[1], w);
    }
}

#[test]
fn looks() {
    let o = oracle(ORACLE);
    for r in list(&o["look"]) {
        let l = &r[0];
        let time = match &l["time"] {
            Value::String(s) => Some(TimeArg::Name(s.clone())),
            Value::Number(x) => x.as_f64().map(TimeArg::Hour),
            _ => None,
        };
        let date = if l["date"].is_object() {
            Some((n(&l["date"]["month"]).unwrap_or(f64::NAN), n(&l["date"]["day"]).unwrap_or(f64::NAN)))
        } else {
            None
        };
        let inp = LookIn {
            time,
            date,
            season: l["season"].as_str().map(str::to_string),
            weather: l["weather"].as_str().map(str::to_string),
            sun: sun_in(&l["sun"]),
            engine: l["engine"].as_str().unwrap_or("").to_string(),
        };
        same(&res(look_for(&inp)), &r[1], &format!("look {l}"));
    }
}

#[test]
fn trees() {
    for r in list(&oracle(ORACLE)["variants"]) {
        let (slug, season) = (r[0].as_str().unwrap_or(""), r[1].as_str().unwrap_or(""));
        same(&res(variants_for(slug, season)), &r[2], &format!("{slug} {season}"));
        assert_eq!(opt_str(habit_of(slug)), r[3], "{slug}");
    }
}
fn opt_str(s: Option<&str>) -> Value {
    s.map_or(Value::Null, |x| json!(x))
}

#[test]
fn spreading_and_random() {
    let o = oracle(ORACLE);
    for r in list(&o["spread"]) {
        let reg = &r[0];
        let opts = &r[2];
        let sp = SpreadOpts {
            min_dist: n(&opts["minDist"]).unwrap_or(1.0),
            seed: n(&opts["seed"]).unwrap_or(1.0),
            avoid: list(&opts["avoid"])
                .iter()
                .map(|b| {
                    [b[0].as_f64().unwrap_or(0.0), b[1].as_f64().unwrap_or(0.0), b[2].as_f64().unwrap_or(0.0), b[3].as_f64().unwrap_or(0.0)]
                })
                .collect(),
            keep: if opts["keep"].is_array() { vec![[5.0, 5.0]] } else { vec![] },
            margin: n(&opts["margin"]).unwrap_or(0.3),
            jitter: n(&opts["jitter"]).unwrap_or(0.3),
        };
        let left = |f: &Value| -> f64 { f.as_f64().unwrap_or(0.0) };
        let inside = |x: f64, _y: f64| x < 10.0;
        let region = if reg["line"].is_array() {
            let l = &reg["line"];
            Region::Line([[left(&l[0][0]), left(&l[0][1])], [left(&l[1][0]), left(&l[1][1])]])
        } else {
            let b = &reg["rect"];
            let f: Option<&dyn Fn(f64, f64) -> bool> = if reg["inside"].is_string() { Some(&inside) } else { None };
            Region::Rect([left(&b[0]), left(&b[1]), left(&b[2]), left(&b[3])], f)
        };
        let (pts, short) = spread(&region, r[1].as_f64().unwrap_or(0.0), &sp);
        let want = &r[3];
        let got = json!({"points": pts.iter().map(|p| json!({"x": p[0], "y": p[1]})).collect::<Vec<_>>(), "short": short});
        same(&got, want, &format!("spread {reg} {opts}"));
    }
    for r in list(&o["rng"]) {
        let mut g = rng(r[0].as_f64().unwrap_or(0.0));
        let got: Vec<f64> = (0..6).map(|_| g.next()).collect();
        same(&json!(got), &r[1], &format!("rng {}", r[0]));
    }
    for r in list(&o["placement"]) {
        let a: Vec<f64> = list(&r[0]).iter().map(|v| v.as_f64().unwrap_or(0.0)).collect();
        let g = |i: usize, d: f64| a.get(i).copied().unwrap_or(d);
        same(&json!(placement(g(0, 0.0), g(1, 0.0), g(2, 0.0), g(3, 0.0), g(4, 1.0)).to_vec()), &r[1], "placement");
    }
}

#[test]
fn saved_words() {
    for r in list(&oracle(ORACLE)["clean"]) {
        same(&clean_say(&r[0]).unwrap_or(Value::Null), &r[1], &format!("clean {}", r[0]));
    }
}
