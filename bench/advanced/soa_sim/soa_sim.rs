use std::time::Instant;

struct Particles {
    x: Vec<f32>,
    y: Vec<f32>,
    z: Vec<f32>,
    vx: Vec<f32>,
    vy: Vec<f32>,
    vz: Vec<f32>,
    mass: Vec<f32>,
    life: Vec<i32>,
}

impl Particles {
    fn new() -> Self {
        Self {
            x: Vec::new(),
            y: Vec::new(),
            z: Vec::new(),
            vx: Vec::new(),
            vy: Vec::new(),
            vz: Vec::new(),
            mass: Vec::new(),
            life: Vec::new(),
        }
    }

    #[inline]
    fn push(&mut self, id: usize) {
        self.x.push(((id * 37) % 1000) as f32 * 0.01);
        self.y.push((((id * 53) % 1000) + 100) as f32 * 0.01);
        self.z.push(((id * 71) % 1000) as f32 * 0.01);
        self.vx.push((((id * 19) % 200) as i32 - 100) as f32 * 0.005);
        self.vy.push((((id * 29) % 200) as i32 - 50) as f32 * 0.005);
        self.vz.push((((id * 41) % 200) as i32 - 100) as f32 * 0.005);
        self.mass.push((1 + (id % 10)) as f32);
        self.life.push(2 + (id % 6) as i32);
    }

    #[inline]
    fn swap_remove(&mut self, idx: usize) {
        self.x.swap_remove(idx);
        self.y.swap_remove(idx);
        self.z.swap_remove(idx);
        self.vx.swap_remove(idx);
        self.vy.swap_remove(idx);
        self.vz.swap_remove(idx);
        self.mass.swap_remove(idx);
        self.life.swap_remove(idx);
    }

    fn step_columns(&mut self) {
        let dt: f32 = 0.016;
        let gdt: f32 = -9.81 * 0.016;
        let drag: f32 = 0.999;
        let bounce: f32 = -0.85;

        for (x, vx) in self.x.iter_mut().zip(self.vx.iter_mut()) {
            let v = *vx * drag;
            *vx = v;
            *x += v * dt;
        }

        for (y, vy) in self.y.iter_mut().zip(self.vy.iter_mut()) {
            let mut v = (*vy + gdt) * drag;
            let mut p = *y + v * dt;
            if p < 0.0 {
                p = -p;
                v *= bounce;
            }
            *vy = v;
            *y = p;
        }

        for (z, vz) in self.z.iter_mut().zip(self.vz.iter_mut()) {
            let v = *vz * drag;
            *vz = v;
            *z += v * dt;
        }
    }
}

fn bench_soa_sim() {
    let count: usize = 250_000;
    let ticks: usize = 120;
    let total_ops = count * ticks;

    let t0 = Instant::now();
    let mut particles = Particles::new();
    for i in 0..count {
        particles.push(i);
    }

    let mut next_id = count;
    let mut respawned: i64 = 0;
    for t in 0..ticks {
        particles.step_columns();

        if (t + 1) % 20 == 0 {
            for life in particles.life.iter_mut() {
                *life -= 1;
            }

            let mut i = 0;
            let mut expired = 0usize;
            while i < particles.life.len() {
                if particles.life[i] <= 0 {
                    particles.swap_remove(i);
                    expired += 1;
                } else {
                    i += 1;
                }
            }

            for _ in 0..expired {
                particles.push(next_id);
                next_id += 1;
            }
            respawned += expired as i64;
        }
    }

    let mut pos_sum: f64 = 0.0;
    let mut life_sum: i64 = 0;
    for i in 0..particles.x.len() {
        pos_sum += particles.x[i] as f64 + particles.y[i] as f64 + particles.z[i] as f64;
        life_sum += particles.life[i] as i64;
    }
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let pos_int = pos_sum.round() as i64;
    let errors = if particles.x.len() == count && respawned == 251158 && life_sum == 755207 { 0 } else { 1 };
    let ops_sec = if elapsed_ms > 0.0 { total_ops as f64 * 1000.0 / elapsed_ms } else { 0.0 };
    println!(
        "{{\"bench\":\"soa_sim\",\"ops\":{},\"errors\":{},\"elapsed_ms\":{:.2},\"ops_per_sec\":{:.2},\"respawned\":{},\"life_sum\":{},\"pos_sum\":{}}}",
        total_ops, errors, elapsed_ms, ops_sec, respawned, life_sum, pos_int
    );
}

fn main() {
    bench_soa_sim();
}
