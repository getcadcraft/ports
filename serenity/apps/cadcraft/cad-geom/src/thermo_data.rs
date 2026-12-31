//! process/data.js (CadCraft 0.17.0): components with cited public data for the property package ([`crate::thermo::Thermo`]): critical constants,
//! acentric factor, normal boiling point, heat of vaporisation at Tb, Antoine constants, ideal-gas heat-capacity constants and formation values
//! (J. M. Smith, H. C. Van Ness, M. M. Abbott, "Introduction to Chemical Engineering Thermodynamics", 7th ed., Tables B.1, B.2, C.1, C.4).
//! The values are the JavaScript's, typed from the same book table; they are "to be checked by an engineer against the book" before design use.
//! Units are the book's in [`ROWS`] (Tc K, Pc bar, Antoine in degrees C with ln P in kPa); [`normalise`] turns a component into the SI form
//! the engine uses. `defineComponent` (a person's own component) is a [`Component`] built by the caller and given to `Thermo::new`.
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing, clippy::needless_range_loop)]

/// J/(mol K), CODATA 2018
pub const R: f64 = 8.314_462_618;
/// K, the thermochemical reference temperature
pub const T0: f64 = 298.15;
/// Pa, the entropy reference pressure (1 bar)
pub const P0: f64 = 1e5;
/// Pa
pub const P_ATM: f64 = 101_325.0;

/// A component (book units from [`ROWS`], or SI after [`normalise`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Component {
    pub id: String,
    pub name: String,
    pub formula: String,
    /// g/mol
    pub mw: f64,
    pub tc: f64,
    /// bar (book) or Pa (SI)
    pub pc: f64,
    pub omega: f64,
    pub tb: Option<f64>,
    pub dhvap_tb: Option<f64>,
    /// `[A, B, C]`: ln P(kPa) = A - B/(T[C] + C)
    pub antoine: Option<[f64; 3]>,
    /// `[A, B, C]`: ln P(Pa) = A - B/(T[K] + C), made by [`normalise`]
    pub antoine_si: Option<[f64; 3]>,
    /// Cp/R = A + B T + C T^2 + D/T^2
    pub cp: [f64; 4],
    pub hf: f64,
    pub gf: Option<f64>,
    /// kg/mol, made by [`normalise`]
    pub mw_kg: f64,
    pub hf_liquid: Option<f64>,
}

/// id, name, formula, MW, Tc, Pc(bar), omega, Tb, dHvapTb, antoine, cp, hf, gf
type Row = (&'static str, &'static str, &'static str, f64, f64, f64, f64, f64, Option<f64>, Option<[f64; 3]>, [f64; 4], f64, Option<f64>);

/// The table, in the JavaScript's order.
pub const ROWS: [Row; 21] = [
    (
        "methane",
        "Methane",
        "CH4",
        16.043,
        190.6,
        45.99,
        0.012,
        111.4,
        Some(8206.0),
        None,
        [1.702, 9.081e-3, -2.164e-6, 0.0],
        -74520.0,
        Some(-50460.0),
    ),
    (
        "ethane",
        "Ethane",
        "C2H6",
        30.070,
        305.3,
        48.72,
        0.100,
        184.6,
        Some(14700.0),
        None,
        [1.131, 19.225e-3, -5.561e-6, 0.0],
        -83820.0,
        Some(-31855.0),
    ),
    (
        "propane",
        "Propane",
        "C3H8",
        44.097,
        369.8,
        42.48,
        0.152,
        231.1,
        Some(18770.0),
        None,
        [1.213, 28.785e-3, -8.824e-6, 0.0],
        -104680.0,
        Some(-24290.0),
    ),
    (
        "nbutane",
        "n-Butane",
        "C4H10",
        58.123,
        425.1,
        37.96,
        0.200,
        272.7,
        Some(22440.0),
        Some([13.6608, 2154.70, 238.789]),
        [1.935, 36.915e-3, -11.402e-6, 0.0],
        -125790.0,
        Some(-16570.0),
    ),
    (
        "npentane",
        "n-Pentane",
        "C5H12",
        72.150,
        469.7,
        33.70,
        0.252,
        309.2,
        Some(25790.0),
        Some([13.7667, 2451.88, 232.014]),
        [2.464, 45.351e-3, -14.111e-6, 0.0],
        -146760.0,
        None,
    ),
    (
        "nhexane",
        "n-Hexane",
        "C6H14",
        86.177,
        507.6,
        30.25,
        0.301,
        341.9,
        Some(28850.0),
        Some([13.8193, 2696.04, 224.317]),
        [3.025, 53.722e-3, -16.791e-6, 0.0],
        -167190.0,
        None,
    ),
    (
        "ethylene",
        "Ethylene",
        "C2H4",
        28.054,
        282.3,
        50.40,
        0.087,
        169.4,
        Some(13530.0),
        None,
        [1.424, 14.394e-3, -4.392e-6, 0.0],
        52510.0,
        Some(68460.0),
    ),
    (
        "propylene",
        "Propylene",
        "C3H6",
        42.081,
        365.6,
        46.65,
        0.140,
        225.5,
        Some(18420.0),
        None,
        [1.637, 22.706e-3, -6.915e-6, 0.0],
        19710.0,
        Some(62205.0),
    ),
    (
        "benzene",
        "Benzene",
        "C6H6",
        78.114,
        562.2,
        48.98,
        0.210,
        353.2,
        Some(30720.0),
        Some([13.7819, 2726.81, 217.572]),
        [-0.206, 39.064e-3, -13.301e-6, 0.0],
        82930.0,
        None,
    ),
    (
        "toluene",
        "Toluene",
        "C7H8",
        92.141,
        591.8,
        41.06,
        0.262,
        383.8,
        Some(33180.0),
        Some([13.9320, 3056.96, 217.625]),
        [0.290, 47.052e-3, -15.716e-6, 0.0],
        50170.0,
        None,
    ),
    (
        "water",
        "Water",
        "H2O",
        18.015,
        647.1,
        220.55,
        0.345,
        373.15,
        Some(40656.0),
        Some([16.3872, 3885.70, 230.170]),
        [3.470, 1.450e-3, 0.0, 0.121e5],
        -241818.0,
        Some(-228572.0),
    ),
    (
        "methanol",
        "Methanol",
        "CH4O",
        32.042,
        512.6,
        80.97,
        0.564,
        337.9,
        Some(35210.0),
        Some([16.5785, 3638.27, 239.500]),
        [2.211, 12.216e-3, -3.450e-6, 0.0],
        -200660.0,
        Some(-162000.0),
    ),
    (
        "ethanol",
        "Ethanol",
        "C2H6O",
        46.069,
        513.9,
        61.48,
        0.645,
        351.4,
        Some(38560.0),
        Some([16.8958, 3795.17, 230.918]),
        [3.518, 20.001e-3, -6.002e-6, 0.0],
        -235100.0,
        Some(-168490.0),
    ),
    (
        "acetone",
        "Acetone",
        "C3H6O",
        58.080,
        508.2,
        47.01,
        0.307,
        329.4,
        Some(29100.0),
        Some([14.3145, 2756.22, 228.060]),
        [6.301, 26.786e-3, -8.882e-6, 0.0],
        -217150.0,
        None,
    ),
    (
        "ammonia",
        "Ammonia",
        "NH3",
        17.031,
        405.7,
        112.80,
        0.253,
        239.7,
        Some(23350.0),
        None,
        [3.578, 3.020e-3, 0.0, -0.186e5],
        -46110.0,
        Some(-16450.0),
    ),
    ("nitrogen", "Nitrogen", "N2", 28.014, 126.2, 34.00, 0.038, 77.3, Some(5577.0), None, [3.280, 0.593e-3, 0.0, 0.040e5], 0.0, Some(0.0)),
    ("oxygen", "Oxygen", "O2", 31.999, 154.6, 50.43, 0.022, 90.2, Some(6820.0), None, [3.639, 0.506e-3, 0.0, -0.227e5], 0.0, Some(0.0)),
    ("hydrogen", "Hydrogen", "H2", 2.016, 33.19, 13.13, -0.216, 20.4, Some(904.0), None, [3.249, 0.422e-3, 0.0, 0.083e5], 0.0, Some(0.0)),
    (
        "co",
        "Carbon monoxide",
        "CO",
        28.010,
        132.9,
        34.99,
        0.048,
        81.7,
        Some(6042.0),
        None,
        [3.376, 0.557e-3, 0.0, -0.031e5],
        -110525.0,
        Some(-137169.0),
    ),
    (
        "co2",
        "Carbon dioxide",
        "CO2",
        44.010,
        304.2,
        73.83,
        0.224,
        194.7,
        None,
        None,
        [5.457, 1.045e-3, 0.0, -1.157e5],
        -393509.0,
        Some(-394359.0),
    ),
    (
        "h2s",
        "Hydrogen sulfide",
        "H2S",
        34.082,
        373.5,
        89.63,
        0.094,
        212.8,
        Some(18670.0),
        None,
        [3.931, 1.490e-3, 0.0, -0.232e5],
        -20630.0,
        Some(-33560.0),
    ),
];

/// `COMPONENTS[id]` (book units).
pub fn component(id: &str) -> Option<Component> {
    ROWS.iter().find(|r| r.0 == id).map(|r| Component {
        id: r.0.into(),
        name: r.1.into(),
        formula: r.2.into(),
        mw: r.3,
        tc: r.4,
        pc: r.5,
        omega: r.6,
        tb: Some(r.7),
        dhvap_tb: r.8,
        antoine: r.9,
        antoine_si: None,
        cp: r.10,
        hf: r.11,
        gf: r.12,
        mw_kg: r.3 / 1000.0,
        // liquid water at 298.15 K, the one liquid formation value the combustion examples need (SVN7 Table C.4)
        hf_liquid: if r.0 == "water" { Some(-285_830.0) } else { None },
    })
}
/// The ids of [`ROWS`].
pub fn ids() -> Vec<&'static str> {
    ROWS.iter().map(|r| r.0).collect()
}

/// `normalise(c)`: SI units: Pc Pa, MW kg/mol, Antoine as ln P(Pa) = A' - B/(T[K] + C').
pub fn normalise(c: &Component) -> Component {
    let mut o = c.clone();
    o.pc = c.pc * 1e5;
    o.mw_kg = c.mw / 1000.0;
    if let Some([a, b, cc]) = c.antoine {
        o.antoine_si = Some([a + 1000.0_f64.ln(), b, cc - 273.15]);
    }
    o
}

/// `atoms(formula)`: "C2H6O" -> C 2, H 6, O 1 (in order of first sight).
pub fn atoms(formula: &str) -> Vec<(String, f64)> {
    let mut out: Vec<(String, f64)> = Vec::new();
    let cs: Vec<char> = formula.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        if !cs[i].is_ascii_uppercase() {
            i += 1;
            continue;
        }
        let mut sym = String::from(cs[i]);
        i += 1;
        if i < cs.len() && cs[i].is_ascii_lowercase() {
            sym.push(cs[i]);
            i += 1;
        }
        let mut num = String::new();
        while i < cs.len() && cs[i].is_ascii_digit() {
            num.push(cs[i]);
            i += 1;
        }
        let n = if num.is_empty() { 1.0 } else { num.parse::<f64>().unwrap_or(1.0) };
        match out.iter_mut().find(|(s, _)| *s == sym) {
            Some((_, k)) => *k += n,
            None => out.push((sym, n)),
        }
    }
    out
}
