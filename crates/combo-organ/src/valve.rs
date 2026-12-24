//! Valves: what current they pass, where they come to rest in their circuits, and what their
//! stages give, as tables.
//!
//! The formulas are those of N. Koren, *Improved vacuum tube models for SPICE simulations* (Glass
//! Audio, 1996), with his values for the 12AX7 (ECC83) and the values in common use for the EL84.
//! Grid current is an estimate: 2 kΩ above 0 V.

/// Volts over which grid current sets in.
const GRID_EDGE: f64 = 0.1;
const GRID_OHM: f64 = 2e3;

fn softplus(x: f64) -> f64 {
    if x > 40.0 { x } else { x.exp().ln_1p() }
}

/// Plate current of half an ECC83 in amperes: grid and plate against the cathode, in volts.
pub fn triode(grid: f64, plate: f64) -> f64 {
    let (mu, ex, kg, kp, kvb) = (100.0, 1.4, 1060.0, 600.0, 300.0);
    if plate <= 0.0 {
        return 0.0;
    }
    let e = plate / kp * softplus(kp * (1.0 / mu + grid / (kvb + plate * plate).sqrt()));
    2.0 * e.powf(ex) / kg
}

pub fn grid_current(grid: f64) -> f64 {
    GRID_EDGE / GRID_OHM * softplus(grid / GRID_EDGE)
}

/// The EL84. Its currents are a function of grid and screen; the plate's also has [`knee`].
pub const EL84_KNEE: f64 = 17.9;
/// Volts over which the plate current grows by its own size after the knee: 38 kΩ at 48 mA (data
/// sheet).
pub const EL84_SLOPE: f64 = 38e3 * 0.048;
/// Screen current as a part of the plate's before the knee.
pub const EL84_SCREEN: f64 = 401.7 / 4500.0;
pub const EL84_EXPONENT: f64 = 1.24;

/// Current of an EL84 for a screen of 1 V, `x` being the grid's voltage as a part of the
/// screen's. Times the screen's voltage to the power of [`EL84_EXPONENT`].
pub fn el84(x: f64) -> f64 {
    let (mu, kg, kp) = (21.29, 401.7, 111.04);
    2.0 * (softplus(kp * (1.0 / mu + x)) / kp).powf(EL84_EXPONENT) / kg
}

/// Where the rising `f` crosses zero between `a` and `b`.
fn zero(mut a: f64, mut b: f64, f: impl Fn(f64) -> f64) -> f64 {
    for _ in 0..40 {
        let mid = 0.5 * (a + b);
        if f(mid) > 0.0 {
            b = mid;
        } else {
            a = mid;
        }
    }
    0.5 * (a + b)
}

/// Plate voltage of a triode behind `ohm` from `supply`, all against ground.
fn plate(supply: f64, ohm: f64, grid: f64, cathode: f64) -> f64 {
    zero(cathode.min(supply), supply, |v| {
        triode(grid - cathode, v - cathode) - (supply - v) / ohm
    })
}

/// Cathode and plate voltage at rest with a cathode resistor and the grid at ground.
pub fn at_rest(supply: f64, load: f64, cathode_ohm: f64) -> [f64; 2] {
    let cathode = zero(0.0, 10.0, |k| {
        k / cathode_ohm - (supply - plate(supply, load, 0.0, k)) / load
    });
    [cathode, plate(supply, load, 0.0, cathode)]
}

/// Load and the valve's own resistance side by side, at rest.
fn output_ohm(load: f64, grid: f64, plate: f64) -> f64 {
    let own = 2.0 / (triode(grid, plate + 1.0) - triode(grid, plate - 1.0));
    load * own / (load + own)
}

const POINTS: usize = 512;

/// A curve with equal steps, straight in between.
#[derive(Clone)]
pub struct Table {
    from: f32,
    per_step: f32,
    y: [f32; POINTS],
}

impl Table {
    pub fn new(from: f64, to: f64, f: impl Fn(f64) -> f64) -> Self {
        let step = (to - from) / (POINTS - 1) as f64;
        Self {
            from: from as f32,
            per_step: (1.0 / step) as f32,
            y: core::array::from_fn(|k| f(from + step * k as f64) as f32),
        }
    }

    #[inline]
    pub fn at(&self, x: f32) -> f32 {
        let x = ((x - self.from) * self.per_step).clamp(0.0, (POINTS - 1) as f32);
        let k = (x as usize).min(POINTS - 2);
        self.y[k] + (x - k as f32) * (self.y[k + 1] - self.y[k])
    }
}

/// Grid voltage against the cathode, for a source that would give `open` behind `ohm`.
pub fn clamped(open: f64, ohm: f64) -> f64 {
    zero(open.min(0.0) - 1.0, open.max(0.0) + 1.0, |v| {
        v + ohm * grid_current(v) - open
    })
}

/// A stage as a curve: input against the cathode (in front of the grid's series resistance) to
/// the change of the output voltage, which has `ohm` in series.
#[derive(Clone)]
pub struct Stage {
    pub curve: Table,
    /// Cathode at rest.
    pub cathode: f32,
    pub ohm: f64,
    /// Plate current per volt of the curve.
    pub siemens: f32,
}

/// Amplifier's input stages: 220 kΩ from 290 V, 1.5 kΩ at the cathode common to two halves.
pub fn input_stage(supply: f64, load: f64, cathode_ohm: f64, source: f64) -> Stage {
    let [cathode, rest] = at_rest(supply, load, 2.0 * cathode_ohm);
    Stage {
        curve: Table::new(-8.0, 4.0, |x| {
            plate(supply, load, clamped(x, source) + cathode, cathode) - rest
        }),
        cathode: cathode as f32,
        ohm: output_ohm(load, -cathode, rest - cathode),
        siemens: (-1.0 / load) as f32,
    }
}

/// The amplifier's tone stage: a triode whose plate holds the grid of a cathode follower.
pub fn follower_stage(
    supply: f64,
    load: f64,
    cathode_ohm: f64,
    source: f64,
    follower_ohm: f64,
) -> Stage {
    let follower = |plate: f64| {
        zero(0.0, supply, |k| {
            k / follower_ohm - triode(plate - k, supply - k) - grid_current(plate - k)
        })
    };
    let pair = |grid: f64, cathode: f64| {
        let v = zero(cathode, supply, |v| {
            let drawn = grid_current(v - follower(v));
            triode(grid - cathode, v - cathode) + drawn - (supply - v) / load
        });
        follower(v)
    };
    let [cathode, rest] = at_rest(supply, load, cathode_ohm);
    let out = follower(rest);
    let slope =
        (triode(rest - out + 0.01, supply - out) - triode(rest - out - 0.01, supply - out)) / 0.02;
    let zero_out = pair(0.0, cathode);
    Stage {
        curve: Table::new(-8.0, 4.0, |x| {
            pair(clamped(x, source) + cathode, cathode) - zero_out
        }),
        cathode: cathode as f32,
        ohm: 1.0 / slope,
        siemens: (-1.0 / load) as f32,
    }
}

/// The phase inverter: two triodes on a common long tail. Its two outputs for the input, against
/// rest.
pub struct Inverter {
    pub curves: [Table; 2],
    pub ohm: f64,
    /// Plates at rest.
    #[cfg(test)]
    pub rest: f64,
}

pub fn inverter(supply: f64, load: f64, cathode_ohm: f64, tail: f64, source: f64) -> Inverter {
    let part = tail / (tail + cathode_ohm);
    // Cathodes for two grid voltages against ground, the first behind `source`.
    let balance = |grids: &dyn Fn(f64) -> [f64; 2]| {
        let sides = |k: f64| grids(k).map(|g| plate(supply, load, clamped(g - k, source) + k, k));
        let k = zero(0.0, supply, |k| {
            let current: f64 = sides(k).iter().map(|v| (supply - v) / load).sum();
            k / (tail + cathode_ohm) - current
        });
        (sides(k), k)
    };
    // At rest both grids hang on the tail; for the signal their capacitors hold them.
    let ([rest, _], cathode) = balance(&|k| [k * part; 2]);
    let hold = cathode * part;
    let signal = |x: f64| balance(&|_| [hold + x, hold]).0;
    Inverter {
        curves: [0, 1].map(|side| Table::new(-30.0, 30.0, |x| signal(x)[side] - rest)),
        ohm: output_ohm(load, hold - cathode, rest - cathode),
        #[cfg(test)]
        rest,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stages_rest_where_the_makers_measured_them() {
        // Amplifier drawing OS/013: tone stage 1.66 V and 180 to 190 V; input stage 170 V.
        let [k, p] = at_rest(290.0, 100e3, 1.5e3);
        assert!(
            (k - 1.66).abs() < 0.3 && (p - 185.0).abs() < 15.0,
            "{k} {p}"
        );
        let [_, p] = at_rest(290.0, 220e3, 3e3);
        assert!((p - 170.0).abs() < 15.0, "{p}");
        // Organ drawing SE-15: 1.3 V and 145 V from 235 V.
        let [k, p] = at_rest(235.0, 220e3, 2.2e3);
        assert!(
            (k - 1.3).abs() < 0.35 && (p - 145.0).abs() < 15.0,
            "{k} {p}"
        );
        // 230 V at the inverter's plates.
        let i = inverter(280.0, 100e3, 1.2e3, 47e3, 1.0);
        assert!((i.rest - 230.0).abs() < 12.0, "{}", i.rest);
    }

    #[test]
    fn output_valves_rest_at_ten_volts() {
        // Four on 50 Ω, "quiescent 10 V".
        let k = zero(1.0, 30.0, |k| {
            let screen = 320.0 - k;
            let i = el84(-k / screen) * screen.powf(EL84_EXPONENT);
            k - 50.0 * 4.0 * i * ((screen / EL84_KNEE).atan() + EL84_SCREEN)
        });
        assert!((k - 10.0).abs() < 1.0, "{k}");
    }

    #[test]
    fn grids_clamp() {
        assert!((clamped(-2.0, 100e3) + 2.0).abs() < 1e-3);
        assert!(clamped(5.0, 100e3) < 0.3);
    }
}
