use std::time::Instant;

fn bench_cpu_compute() {
    let t0 = Instant::now();
    let n = 512usize;
    let mut a = vec![0.0f64; n * n];
    let mut b = vec![0.0f64; n * n];
    let mut c = vec![0.0f64; n * n];
    for i in 0..n {
        for j in 0..n {
            a[i * n + j] = ((i * 7 + j * 13) % 100) as f64 * 0.01;
            b[i * n + j] = ((i * 11 + j * 5) % 100) as f64 * 0.01;
        }
    }
    for i in 0..n {
        let row_c = i * n;
        let row_a = i * n;
        for k in 0..n {
            let aik = a[row_a + k];
            let row_b = k * n;
            for j in 0..n {
                c[row_c + j] += aik * b[row_b + j];
            }
        }
    }
    let mat_sum: f64 = c.iter().sum();

    let limit = 20_000_000usize;
    let mut is_comp = vec![0u8; limit + 1];
    let mut p = 2usize;
    while p * p <= limit {
        if is_comp[p] == 0 {
            let mut m = p * p;
            while m <= limit {
                is_comp[m] = 1;
                m += p;
            }
        }
        p += 1;
    }
    let primes = is_comp[2..=limit].iter().filter(|&&v| v == 0).count();

    let pi = std::f64::consts::PI;
    let solar_mass = 4.0 * pi * pi;
    let days_per_year = 365.24;
    let mut bx = [0.0, 4.84143144246472090, 8.34336671824457987, 12.8943695621391310, 15.3796971148509165];
    let mut by = [0.0, -1.16032004402742839, 4.12479856412430479, -15.1111514016986312, -25.9193146099879641];
    let mut bz = [0.0, -0.103622044471123109, -0.403523417114321381, -0.223307578892655734, 0.179258772950371181];
    let mut vx = [0.0, 1.66007664274403694e-3 * days_per_year, -2.76742510726862411e-3 * days_per_year, 2.96460137564761618e-3 * days_per_year, 2.68067772490389322e-3 * days_per_year];
    let mut vy = [0.0, 7.69901118419740425e-3 * days_per_year, 4.99852801234917238e-3 * days_per_year, 2.37847173959480950e-3 * days_per_year, 1.62824170038242295e-3 * days_per_year];
    let mut vz = [0.0, -6.90460016972063023e-5 * days_per_year, 2.30417297573763929e-5 * days_per_year, -2.96589568540237556e-5 * days_per_year, -9.51592254519715870e-5 * days_per_year];
    let mass = [solar_mass, 9.54791938424326609e-4 * solar_mass, 2.85885980666130812e-4 * solar_mass, 4.36624404335156298e-5 * solar_mass, 5.15138902046611451e-5 * solar_mass];
    let (mut px, mut py, mut pz) = (0.0, 0.0, 0.0);
    for i in 0..5 { px += vx[i] * mass[i]; py += vy[i] * mass[i]; pz += vz[i] * mass[i]; }
    vx[0] = -px / solar_mass; vy[0] = -py / solar_mass; vz[0] = -pz / solar_mass;
    let dt: f64 = 0.01;
    for _ in 0..5_000_000 {
        for i in 0..5 {
            for j in (i + 1)..5 {
                let (dx, dy, dz) = (bx[i] - bx[j], by[i] - by[j], bz[i] - bz[j]);
                let d2: f64 = dx * dx + dy * dy + dz * dz;
                let mag = dt / (d2 * d2.sqrt());
                let (mj, mi) = (mass[j] * mag, mass[i] * mag);
                vx[i] -= dx * mj; vy[i] -= dy * mj; vz[i] -= dz * mj;
                vx[j] += dx * mi; vy[j] += dy * mi; vz[j] += dz * mi;
            }
        }
        for i in 0..5 { bx[i] += dt * vx[i]; by[i] += dt * vy[i]; bz[i] += dt * vz[i]; }
    }
    let mut energy: f64 = 0.0;
    for i in 0..5 {
        energy += 0.5 * mass[i] * (vx[i] * vx[i] + vy[i] * vy[i] + vz[i] * vz[i]);
        for j in (i + 1)..5 {
            let (dx, dy, dz) = (bx[i] - bx[j], by[i] - by[j], bz[i] - bz[j]);
            let d2: f64 = dx * dx + dy * dy + dz * dz;
            energy -= (mass[i] * mass[j]) / d2.sqrt();
        }
    }
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let ops = 512 * 512 * 512 + 20_000_000 + 5_000_000;
    let mat_int = mat_sum.round() as i64;
    let eng_int = (energy * 10000.0).round() as i64;
    let errors = if primes == 1270607 && mat_int == 32882094 && eng_int == -1691 { 0 } else { 1 };
    println!(
        "{{\"bench\":\"cpu_compute\",\"ops\":{},\"errors\":{},\"elapsed_ms\":{:.2},\"ops_per_sec\":{:.2},\"primes\":{},\"mat_sum\":{},\"energy_x10k\":{}}}",
        ops, errors, elapsed_ms, ops as f64 * 1000.0 / elapsed_ms, primes, mat_int, eng_int
    );
}


fn main() {
    bench_cpu_compute();
}
