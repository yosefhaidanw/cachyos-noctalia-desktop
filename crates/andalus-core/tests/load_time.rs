//! How long the data takes to read: `cargo test --release -p andalus-core --test load_time -- --ignored --nocapture`.
use andalus_core::{catalog::Catalog, look, profile::Profile, tweaks};

#[test]
#[ignore]
fn load_time() {
    let mut v: Vec<f64> = (0..60)
        .map(|_| {
            let t = std::time::Instant::now();
            std::hint::black_box((Catalog::load().unwrap(), tweaks::load().unwrap(), look::load().unwrap(), Profile::builtin()));
            t.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    v.sort_by(f64::total_cmp);
    println!("catalog + tweaks + look + profiles: median {:.2} ms, best {:.2} ms", v[30], v[0]);
}
