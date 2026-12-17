//! T-079 room microbench and raw interleaved stereo parity fixtures.
use modal_bench::{ftz, t079_fdn::*};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    hint::black_box,
    io::{BufWriter, Write},
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
    time::Instant,
};

struct Counting;
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
#[global_allocator]
static HEAP: Counting = Counting;
// SAFETY: every request is forwarded unchanged to System.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}

const FS: f64 = 48000.;
#[derive(Clone, Copy)]
enum Mode {
    Continuous,
    SubnormalFtz,
    SubnormalNoFtz,
}
fn bench(name: &str, mut room: impl Process, mode: Mode) {
    let mut x = std::array::from_fn::<_, 128, _>(|i| ((i as f32) * 0.314).sin() * 0.1);
    let mut l = [0.; 128];
    let mut r = [0.; 128];
    let mut times = [0u64; 3000];
    let old = match mode {
        Mode::SubnormalNoFtz => ftz::disable(),
        Mode::Continuous | Mode::SubnormalFtz => ftz::enable(),
    };
    match mode {
        Mode::Continuous => {
            for _ in 0..1024 {
                room.process_block(black_box(&x), &mut l, &mut r);
                black_box((&l, &r));
            }
        }
        Mode::SubnormalFtz | Mode::SubnormalNoFtz => {
            // Advance ~23.5 s past impulse so the decaying f32 tail crosses into subnormals (~1.2e-38).
            x.fill(0.);
            x[0] = 1.;
            room.process_block(black_box(&x), &mut l, &mut r);
            x[0] = 0.;
            for _ in 0..8800 {
                room.process_block(black_box(&x), &mut l, &mut r);
                black_box((&l, &r));
            }
        }
    }
    let start = ALLOCS.load(Ordering::Relaxed);
    for ns in &mut times {
        let now = Instant::now();
        room.process_block(black_box(&x), &mut l, &mut r);
        black_box((&l, &r));
        *ns = now.elapsed().as_nanos() as u64;
    }
    let count = ALLOCS.load(Ordering::Relaxed) - start;
    ftz::restore(old);
    assert_eq!(count, 0);
    times.sort_unstable();
    let ms = |i: usize| times[i] as f64 / 1e6;
    println!(
        "{name} {:.4} {:.2} {:.6} {:.6} {:.6} {:.6} {count}",
        room.state_bytes() as f64 / 1024.,
        times.iter().sum::<u64>() as f64 / (3000. * 128.),
        ms(1499),
        ms(2969),
        ms(2996),
        ms(2999)
    );
}
fn impulse(mut room: impl Process) -> Vec<[f64; 2]> {
    (0..FRAMES)
        .map(|i| room.sample(f64::from(i == 0)))
        .collect()
}
fn dump(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    for (name, ir) in [
        ("f16_f32", impulse(SsmRoomF32::<16>::new(FS, false, true))),
        (
            "f16_mixed",
            impulse(SsmRoomMixed::<16>::new(FS, false, true)),
        ),
        ("f16_f64", impulse(SsmRoomF64::<16>::new(FS, false, true))),
        (
            "f16long_f32",
            impulse(SsmRoomF32::<16>::new(FS, true, true)),
        ),
        ("f8_f32", impulse(SsmRoomF32::<8>::new(FS, false, true))),
        ("early24_f32", impulse(Early24F32::new(FS, true))),
        ("early24_f64", impulse(Early24F64::new(FS, true))),
    ] {
        let mut file = BufWriter::new(std::fs::File::create(dir.join(format!("{name}.bin")))?);
        for x in ir.into_iter().flatten() {
            file.write_all(&x.to_le_bytes())?;
        }
        file.flush()?;
        println!("{name} {FRAMES} frames");
    }
    Ok(())
}
fn precision() {
    let reference = impulse(SsmRoomF64::<16>::new(FS, false, true));
    for (name, y) in [
        ("f32", impulse(SsmRoomF32::<16>::new(FS, false, true))),
        ("mixed", impulse(SsmRoomMixed::<16>::new(FS, false, true))),
    ] {
        let mut peak = 0f64;
        let mut energy = 0.;
        for (a, b) in reference.iter().flatten().zip(y.iter().flatten()) {
            let e = a - b;
            peak = peak.max(e.abs());
            energy += e * e;
        }
        let tail_sig = (y[96000..112800]
            .iter()
            .flatten()
            .map(|x| x * x)
            .sum::<f64>()
            / (2 * 16800) as f64)
            .sqrt();
        let tail_err = (reference[96000..112800]
            .iter()
            .flatten()
            .zip(y[96000..112800].iter().flatten())
            .map(|(a, b)| (a - b).powi(2))
            .sum::<f64>()
            / (2 * 16800) as f64)
            .sqrt();
        println!(
            "{name} max {peak:e} rms {:e} tail_sig {tail_sig:e} tail_err {tail_err:e}",
            (energy / (2 * FRAMES) as f64).sqrt()
        );
    }
}
fn main() -> std::io::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if !args.is_empty() {
        assert!(
            args.len() == 2 && args[0] == "--dump-ir",
            "expected --dump-ir DIR"
        );
        return dump(Path::new(&args[1]));
    }
    println!("case state_kib mean_ns_per_sample p50_ms p99_ms p999_ms peak_ms allocs");
    bench(
        "f16_058s_f32",
        FdnRoomF32::<16>::new(FS, false, false),
        Mode::Continuous,
    );
    bench(
        "f16_058s_mixed",
        FdnRoomMixed::<16>::new(FS, false, false),
        Mode::Continuous,
    );
    bench(
        "f16_058s_f64",
        FdnRoomF64::<16>::new(FS, false, false),
        Mode::Continuous,
    );
    bench(
        "f16_095s_f32",
        FdnRoomF32::<16>::new(FS, true, false),
        Mode::Continuous,
    );
    bench(
        "f16_095s_mixed",
        FdnRoomMixed::<16>::new(FS, true, false),
        Mode::Continuous,
    );
    bench(
        "f8_029s_f32",
        FdnRoomF32::<8>::new(FS, false, false),
        Mode::Continuous,
    );
    bench("early24_f32", Early24F32::new(FS, false), Mode::Continuous);
    bench(
        "f16_058s_early24_f32",
        SsmRoomF32::<16>::new(FS, false, false),
        Mode::Continuous,
    );
    bench(
        "f16_058s_early24_mixed",
        SsmRoomMixed::<16>::new(FS, false, false),
        Mode::Continuous,
    );
    bench(
        "f16_095s_early24_f32",
        SsmRoomF32::<16>::new(FS, true, false),
        Mode::Continuous,
    );
    bench(
        "f8_029s_early24_f32",
        SsmRoomF32::<8>::new(FS, false, false),
        Mode::Continuous,
    );
    bench(
        "f16_058s_early24_f32_subnormal_ftz",
        SsmRoomF32::<16>::new(FS, false, false),
        Mode::SubnormalFtz,
    );
    bench(
        "f16_058s_early24_f32_subnormal_noftz",
        SsmRoomF32::<16>::new(FS, false, false),
        Mode::SubnormalNoFtz,
    );
    precision();
    Ok(())
}
