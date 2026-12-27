use skew_desktop::gpu::*;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let g = Gpu::new(false).unwrap();
    let (w, h) = (1280u32, 720u32);
    let n = Now { place: [0.0, 0.0, 1.0, 1.0], look: [0.0; 4], at: [a[2].parse().unwrap(), w as f32 / h as f32, w as f32, h as f32] };
    let p = g.picture((w, h), &a[1], &n, None).unwrap();
    std::fs::write(&a[3], p.rgba()).unwrap();
}
