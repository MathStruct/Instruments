//! A linear circuit as it is drawn: nodes joined by resistors, capacitors, coils and amplifying
//! stages, solved in real time.
//!
//! Capacitors and coils become a conductance and a source each (trapezoidal rule), which keeps the
//! circuit's stability at every sample rate and squeezes only the highest frequencies: 10 kHz of
//! the circuit lies at 8.9 kHz with 48 kHz sampling. The nodes are solved once when the circuit
//! changes; per sample there is one matrix product over the capacitors and coils.
//!
//! *Ports* are the nodes where currents come in and where a conductance changes all the time: a
//! busbar with its keys, a light-dependent resistor. They cost a small system of their own instead
//! of a new solution of the whole circuit.

/// Largest number of nodes without ground, of capacitors and coils, and of ports.
pub const NODES: usize = 46;
pub const REACTIVE: usize = 36;
pub const PORTS: usize = 8;

/// The ground node.
pub const GND: usize = 0;
/// An open and a closed switch, in ohms.
pub const OPEN: f64 = 1e9;
pub const CLOSED: f64 = 1.0;

#[derive(Debug, Clone, Copy, Default)]
struct Element {
    from: usize,
    to: usize,
    /// Farads if positive, henries if negative.
    value: f64,
}

/// The drawing. Node [`GND`] is ground; others are used as they are named, up to [`NODES`].
#[derive(Clone)]
pub struct Circuit {
    y: Box<[[f64; NODES + 1]; NODES + 1]>,
    reactive: [Element; REACTIVE],
    len: usize,
    /// Highest node in use.
    nodes: usize,
    ports: [usize; PORTS],
    output: usize,
    tap: usize,
}

impl Default for Circuit {
    fn default() -> Self {
        Self {
            y: Box::new([[0.0; NODES + 1]; NODES + 1]),
            reactive: [Element::default(); REACTIVE],
            len: 0,
            nodes: 0,
            ports: [GND; PORTS],
            output: GND,
            tap: GND,
        }
    }
}

impl Circuit {
    /// Empties it for a new drawing. Does not allocate.
    pub fn clear(&mut self) {
        self.y.iter_mut().for_each(|row| row.fill(0.0));
        self.len = 0;
        self.nodes = 0;
        self.ports = [GND; PORTS];
        self.tap = GND;
    }

    pub fn resistor(&mut self, a: usize, b: usize, ohm: f64) {
        let g = 1.0 / ohm;
        self.nodes = self.nodes.max(a).max(b);
        self.y[a][a] += g;
        self.y[b][b] += g;
        self.y[a][b] -= g;
        self.y[b][a] -= g;
    }

    pub fn switch(&mut self, a: usize, b: usize, closed: bool) {
        self.resistor(a, b, if closed { CLOSED } else { OPEN });
    }

    pub fn capacitor(&mut self, a: usize, b: usize, farad: f64) {
        self.react(a, b, farad);
    }

    pub fn coil(&mut self, a: usize, b: usize, henry: f64) {
        self.react(a, b, -henry);
    }

    fn react(&mut self, from: usize, to: usize, value: f64) {
        self.nodes = self.nodes.max(from).max(to);
        self.reactive[self.len] = Element { from, to, value };
        self.len += 1;
    }

    /// A transistor or a valve for small signals: draws `siemens` · (`plus` − `minus`) out of node
    /// `from` into node `to`.
    pub fn stage(&mut self, from: usize, to: usize, plus: usize, minus: usize, siemens: f64) {
        self.nodes = self.nodes.max(from).max(to).max(plus).max(minus);
        self.y[from][plus] += siemens;
        self.y[from][minus] -= siemens;
        self.y[to][plus] -= siemens;
        self.y[to][minus] += siemens;
    }

    pub fn port(&mut self, index: usize, node: usize) {
        self.nodes = self.nodes.max(node);
        self.ports[index] = node;
    }

    pub fn output(&mut self, node: usize) {
        self.output = node;
    }

    /// A second output, see [`Network::tap`].
    pub fn tap(&mut self, node: usize) {
        self.tap = node;
    }

    /// Voltage at the output for one ampere into `port`, at `hz`, with `loads` in siemens at the
    /// ports: the exact answer of the drawing, independent of [`Network`]. Real and imaginary part.
    pub fn response(&self, port: usize, loads: &[f64], hz: f64) -> [f64; 2] {
        // [G −B; B G] [re; im] = [i; 0] for Y = G + jB.
        let n = NODES;
        let mut m = vec![vec![0.0; 4 * n]; 2 * n];
        for a in 0..n {
            for b in 0..n {
                m[a][b] = self.y[a + 1][b + 1];
                m[a + n][b + n] = self.y[a + 1][b + 1];
            }
        }
        let mut join = |a: usize, b: usize, x: f64| {
            if a != GND && b != GND {
                m[a - 1][b - 1 + n] -= x;
                m[a - 1 + n][b - 1] += x;
            }
        };
        for e in &self.reactive[..self.len] {
            let w = core::f64::consts::TAU * hz;
            let b = if e.value > 0.0 {
                w * e.value
            } else {
                1.0 / (w * e.value)
            };
            join(e.from, e.from, b);
            join(e.to, e.to, b);
            join(e.from, e.to, -b);
            join(e.to, e.from, -b);
        }
        for (&node, g) in self.ports.iter().zip(loads) {
            if node != GND {
                m[node - 1][node - 1] += g;
                m[node - 1 + n][node - 1 + n] += g;
            }
        }
        for a in 0..n {
            // Nodes the drawing does not use.
            if m[a][a] == 0.0 && m[a][a + n] == 0.0 {
                m[a][a] = 1.0;
                m[a + n][a + n] = 1.0;
            }
        }
        let mut x = vec![0.0; 2 * n];
        x[self.ports[port] - 1] = 1.0;
        for k in 0..2 * n {
            let best = (k..2 * n)
                .max_by(|&i, &j| m[i][k].abs().total_cmp(&m[j][k].abs()))
                .unwrap();
            m.swap(k, best);
            x.swap(k, best);
            for i in k + 1..2 * n {
                let f = m[i][k] / m[k][k];
                if f != 0.0 {
                    for j in k..2 * n {
                        m[i][j] -= f * m[k][j];
                    }
                    x[i] -= f * x[k];
                }
            }
        }
        for k in (0..2 * n).rev() {
            let sum: f64 = (k + 1..2 * n).map(|j| m[k][j] * x[j]).sum();
            x[k] = (x[k] - sum) / m[k][k];
        }
        [x[self.output - 1], x[self.output - 1 + n]]
    }
}

/// The circuit in motion.
pub struct Network {
    sample_rate: f64,
    len: usize,
    /// Columns: what each source contributes to the next sources, to the ports and to the output.
    a: Box<[[f32; REACTIVE]; REACTIVE]>,
    to_ports: [[f32; PORTS]; REACTIVE],
    to_output: [f32; REACTIVE],
    to_tap: [f32; REACTIVE],
    /// The same for a current into each port.
    b: [[f32; REACTIVE]; PORTS],
    q: [[f32; PORTS]; PORTS],
    r: [f32; PORTS],
    r_tap: [f32; PORTS],
    tap: f32,
    /// Conductance at each port, and the ports' solution for it.
    loads: [f32; PORTS],
    solved: [[f32; PORTS]; PORTS],
    sources: [f32; REACTIVE],
    inverse: Box<[[f64; NODES + 1]; NODES + 1]>,
    scratch: Box<[[f64; NODES + 1]; NODES + 1]>,
}

impl Network {
    pub fn new(circuit: &Circuit, sample_rate: f64) -> Self {
        let mut new = Self {
            sample_rate,
            len: 0,
            a: Box::new([[0.0; REACTIVE]; REACTIVE]),
            to_ports: [[0.0; PORTS]; REACTIVE],
            to_output: [0.0; REACTIVE],
            to_tap: [0.0; REACTIVE],
            b: [[0.0; REACTIVE]; PORTS],
            q: [[0.0; PORTS]; PORTS],
            r: [0.0; PORTS],
            r_tap: [0.0; PORTS],
            tap: 0.0,
            loads: [0.0; PORTS],
            solved: [[0.0; PORTS]; PORTS],
            sources: [0.0; REACTIVE],
            inverse: Box::new([[0.0; NODES + 1]; NODES + 1]),
            scratch: Box::new([[0.0; NODES + 1]; NODES + 1]),
        };
        new.redraw(circuit);
        new
    }

    /// Takes over a changed drawing with the same capacitors and coils in the same order; their
    /// charge stays. Does not allocate.
    pub fn redraw(&mut self, circuit: &Circuit) {
        self.len = circuit.len;
        let reactive = &circuit.reactive[..circuit.len];
        let conductance = |e: &Element| {
            if e.value > 0.0 {
                2.0 * e.value * self.sample_rate
            } else {
                -0.5 / (e.value * self.sample_rate)
            }
        };
        self.scratch.copy_from_slice(&*circuit.y);
        let m = &mut self.scratch;
        for e in reactive {
            let g = conductance(e);
            m[e.from][e.from] += g;
            m[e.to][e.to] += g;
            m[e.from][e.to] -= g;
            m[e.to][e.from] -= g;
        }
        invert(m, &mut self.inverse, circuit.nodes);
        let z = &self.inverse;
        for (k, source) in reactive.iter().enumerate() {
            let at = |node: usize| z[node][source.from] - z[node][source.to];
            for (j, e) in reactive.iter().enumerate() {
                let sign = e.value.signum();
                let own = if j == k { 1.0 } else { 0.0 };
                let v = at(e.from) - at(e.to);
                self.a[k][j] = (sign * (2.0 * conductance(e) * v - own)) as f32;
            }
            self.to_ports[k] = circuit.ports.map(|node| at(node) as f32);
            self.to_output[k] = at(circuit.output) as f32;
            self.to_tap[k] = at(circuit.tap) as f32;
        }
        for (p, &from) in circuit.ports.iter().enumerate() {
            for (j, e) in reactive.iter().enumerate() {
                let v = z[e.from][from] - z[e.to][from];
                self.b[p][j] = (e.value.signum() * 2.0 * conductance(e) * v) as f32;
            }
            self.q[p] = circuit.ports.map(|node| z[node][from] as f32);
            self.r[p] = z[circuit.output][from] as f32;
            self.r_tap[p] = z[circuit.tap][from] as f32;
        }
        self.solve_ports();
    }

    /// The ports' own system, for v = w + Q (J − G v).
    fn solve_ports(&mut self) {
        let mut m = [[0.0f32; 2 * PORTS]; PORTS];
        for (i, row) in m.iter_mut().enumerate() {
            for j in 0..PORTS {
                row[j] = self.q[j][i] * self.loads[j];
            }
            row[i] += 1.0;
            row[PORTS + i] = 1.0;
        }
        // No pivoting: for resistors alone every leading minor is positive.
        for k in 0..PORTS {
            let scale = 1.0 / m[k][k];
            m[k].iter_mut().for_each(|x| *x *= scale);
            let pivot = m[k];
            for (i, row) in m.iter_mut().enumerate() {
                let f = row[k];
                if i != k && f != 0.0 {
                    row.iter_mut().zip(&pivot).for_each(|(x, p)| *x -= f * p);
                }
            }
        }
        for (to, row) in self.solved.iter_mut().zip(&m) {
            to.copy_from_slice(&row[PORTS..]);
        }
    }

    /// One sample: `currents` into the ports in amperes, `loads` from the ports to ground in
    /// siemens. Returns the output in volts.
    #[inline]
    pub fn process(&mut self, currents: &[f32; PORTS], loads: &[f32; PORTS]) -> f32 {
        if *loads != self.loads {
            self.loads = *loads;
            self.solve_ports();
        }
        let n = self.len;
        let mut next = [0.0f32; REACTIVE];
        let mut w = [0.0f32; PORTS];
        let mut out = 0.0;
        let mut tap = 0.0;
        for k in 0..n {
            let s = self.sources[k];
            next.iter_mut()
                .zip(&self.a[k])
                .for_each(|(x, a)| *x += a * s);
            w.iter_mut()
                .zip(&self.to_ports[k])
                .for_each(|(x, c)| *x += c * s);
            out += self.to_output[k] * s;
            tap += self.to_tap[k] * s;
        }
        for (q, j) in self.q.iter().zip(currents) {
            w.iter_mut().zip(q).for_each(|(x, q)| *x += q * j);
        }
        for p in 0..PORTS {
            let v: f32 = self.solved[p].iter().zip(&w).map(|(m, w)| m * w).sum();
            let i = currents[p] - self.loads[p] * v;
            next.iter_mut()
                .zip(&self.b[p])
                .for_each(|(x, b)| *x += b * i);
            out += self.r[p] * i;
            tap += self.r_tap[p] * i;
        }
        self.sources = next;
        self.tap = tap;
        out
    }

    /// The voltage at [`Circuit::tap`] in the last sample.
    #[inline]
    pub fn tap(&self) -> f32 {
        self.tap
    }

    pub fn reset(&mut self) {
        self.sources.fill(0.0);
        self.tap = 0.0;
    }
}

/// A small circuit in motion, cheaper than [`Network`]: `S` capacitors and coils, currents into the
/// first `I` ports, no varying conductances. Gives the output and the tap.
#[derive(Debug, Clone)]
pub struct Filter<const S: usize, const I: usize> {
    a: [[f32; S]; S],
    b: [[f32; S]; I],
    c: [[f32; 2]; S],
    d: [[f32; 2]; I],
    sources: [f32; S],
}

impl<const S: usize, const I: usize> Filter<S, I> {
    /// `network` is only used to solve the drawing.
    pub fn new(circuit: &Circuit, network: &mut Network) -> Self {
        let mut new = Self {
            a: [[0.0; S]; S],
            b: [[0.0; S]; I],
            c: [[0.0; 2]; S],
            d: [[0.0; 2]; I],
            sources: [0.0; S],
        };
        new.redraw(circuit, network);
        new
    }

    /// As [`Network::redraw`]. Does not allocate.
    pub fn redraw(&mut self, circuit: &Circuit, network: &mut Network) {
        assert_eq!(circuit.len, S);
        network.redraw(circuit);
        for k in 0..S {
            self.a[k].copy_from_slice(&network.a[k][..S]);
            self.c[k] = [network.to_output[k], network.to_tap[k]];
        }
        for p in 0..I {
            self.b[p].copy_from_slice(&network.b[p][..S]);
            self.d[p] = [network.r[p], network.r_tap[p]];
        }
    }

    /// Output and tap for no current in this sample.
    #[inline]
    pub fn rest(&self) -> [f32; 2] {
        let mut out = [0.0; 2];
        for (c, s) in self.c.iter().zip(&self.sources) {
            out[0] += c[0] * s;
            out[1] += c[1] * s;
        }
        out
    }

    /// Volts at the output per ampere into the first port, within the same sample.
    #[inline]
    pub fn at_once(&self) -> f32 {
        self.d[0][0]
    }

    #[inline]
    pub fn process(&mut self, currents: [f32; I]) -> [f32; 2] {
        let mut out = self.rest();
        let mut next = [0.0f32; S];
        for (a, s) in self.a.iter().zip(&self.sources) {
            next.iter_mut().zip(a).for_each(|(x, a)| *x += a * s);
        }
        for ((b, d), i) in self.b.iter().zip(&self.d).zip(currents) {
            next.iter_mut().zip(b).for_each(|(x, b)| *x += b * i);
            out[0] += d[0] * i;
            out[1] += d[1] * i;
        }
        self.sources = next;
        out
    }

    pub fn reset(&mut self) {
        self.sources = [0.0; S];
    }
}

/// Inverse of rows and columns 1 to `nodes`; row and column 0 (ground) become zero, nodes that are not
/// used stay without effect.
fn invert(
    m: &mut [[f64; NODES + 1]; NODES + 1],
    z: &mut [[f64; NODES + 1]; NODES + 1],
    nodes: usize,
) {
    for (i, row) in z.iter_mut().enumerate() {
        row.fill(0.0);
        if i > 0 {
            row[i] = 1.0;
        }
    }
    for (i, row) in m.iter_mut().enumerate().skip(1) {
        row[0] = 0.0;
        if row[i] == 0.0 {
            row[i] = 1.0;
        }
    }
    for k in 1..=nodes {
        let mut best = k;
        for i in k + 1..=nodes {
            if m[i][k].abs() > m[best][k].abs() {
                best = i;
            }
        }
        m.swap(k, best);
        z.swap(k, best);
        let scale = 1.0 / m[k][k];
        m[k][..=nodes].iter_mut().for_each(|x| *x *= scale);
        z[k][..=nodes].iter_mut().for_each(|x| *x *= scale);
        let (pivot, solved) = (m[k], z[k]);
        for i in 1..=nodes {
            let f = m[i][k];
            if i != k && f != 0.0 {
                m[i][..=nodes]
                    .iter_mut()
                    .zip(&pivot)
                    .for_each(|(x, p)| *x -= f * p);
                z[i][..=nodes]
                    .iter_mut()
                    .zip(&solved)
                    .for_each(|(x, p)| *x -= f * p);
            }
        }
    }
}
