use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Stroke, TextureHandle, TextureOptions};
use realfft::{num_complex::Complex, RealFftPlanner, RealToComplex};
use std::{collections::VecDeque, sync::Arc};

const FS: f32 = 48_000.0;
const NFFT: usize = 16_384;
const HOP: usize = 800; // 60 fps
const COLS: usize = 88 * 12;
const ROWS: usize = 360;
const BG: Color32 = Color32::from_rgb(9, 11, 17);
const PANEL: Color32 = Color32::from_rgb(17, 21, 31);
const LINE: Color32 = Color32::from_rgb(36, 43, 59);
const TXT: Color32 = Color32::from_rgb(232, 236, 245);
const MUTED: Color32 = Color32::from_rgb(139, 149, 170);
const LOW: Color32 = Color32::from_rgb(77, 163, 255);
const HIGH: Color32 = Color32::from_rgb(255, 138, 76);
const OK: Color32 = Color32::from_rgb(45, 212, 167);

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t.clamp(0.0, 1.0)) as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}
fn heat(v: f32) -> Color32 {
    const S: [(f32, [u8; 3]); 7] = [(0.0, [9, 11, 17]), (0.18, [27, 16, 68]), (0.38, [81, 18, 124]), (0.56, [183, 55, 121]), (0.74, [251, 135, 97]), (0.9, [254, 213, 135]), (1.0, [252, 253, 230])];
    let v = v.clamp(0.0, 1.0);
    for w in S.windows(2) {
        if v <= w[1].0 {
            let c = |x: [u8; 3]| Color32::from_rgb(x[0], x[1], x[2]);
            return lerp(c(w[0].1), c(w[1].1), (v - w[0].0) / (w[1].0 - w[0].0));
        }
    }
    Color32::WHITE
}
fn dev_color(c: f32) -> Color32 {
    if c.abs() <= 2.0 { OK } else if c < 0.0 { lerp(Color32::from_rgb(38, 62, 100), LOW, c.abs() / 25.0) } else { lerp(Color32::from_rgb(110, 62, 40), HIGH, c / 25.0) }
}
fn is_black(k: usize) -> bool { matches!((k + 9) % 12, 1 | 3 | 6 | 8 | 10) }
fn name(k: usize) -> String {
    let m = k + 21; let o = m / 12 - 1;
    let n = ["c", "cis", "d", "dis", "e", "f", "fis", "g", "gis", "a", "ais", "h"][m % 12];
    let up = { let mut c = n.chars(); c.next().unwrap().to_uppercase().collect::<String>() + c.as_str() };
    match o { 0 => format!("{up}₂"), 1 => format!("{up}₁"), 2 => up, 3 => n.into(), _ => format!("{n}{}", ["¹", "²", "³", "⁴", "⁵"][o - 4]) }
}
fn strings(k: usize) -> usize { if k < 14 { 1 } else if k < 36 { 2 } else { 3 } }
fn pl(x: f32, d: usize) -> String { format!("{x:.d$}").replace('.', ",") }
fn pls(x: f32, d: usize) -> String { format!("{x:+.d$}").replace('.', ",").replace('-', "−") }
const SEQ: [usize; 7] = [39, 43, 46, 51, 36, 27, 48];

/// Syntetyczny fortepian: jeden dzwiek na raz, trzy struny, inharmonicznosc.
struct Synth { t: u64, note: usize, dev: [f32; 88] }
impl Synth {
    fn block(&mut self, out: &mut Vec<f32>) {
        let every = (FS * 0.95) as u64;
        for _ in 0..HOP {
            let local = self.t % every;
            self.note = SEQ[((self.t / every) as usize).min(6)];
            let tt = local as f64 / FS as f64;
            let f0 = 27.5 * 2f64.powf((self.note as f64 + self.dev[self.note] as f64 / 100.0) / 12.0);
            let b = (9.26e-2 * (self.note as f64 + 21.0) - 13.64).exp() + (-8.9e-2 * (self.note as f64 + 21.0) - 7.0).exp();
            let mut s = 0.0;
            for n in 1..=9u32 {
                let n = n as f64;
                let f = n * f0 * (1.0 + b * n * n).sqrt();
                if f > 12_000.0 { break; }
                s += (-(1.2 + 0.4 * n) * tt).exp() / n.powf(1.1) * (std::f64::consts::TAU * f * tt).sin();
            }
            let noise = ((self.t.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407) >> 33) as f64 / 2f64.powi(31) - 0.5) * 0.004;
            let fade = ((every - local) as f64 / 6000.0).min(1.0) * (local as f64 / 60.0).min(1.0);
            out.push((s * 0.3 * fade + noise) as f32);
            self.t += 1;
        }
    }
}

struct App {
    row: Vec<f32>, synth: Synth, ring: VecDeque<f32>, fft: Arc<dyn RealToComplex<f32>>, buf: Vec<f32>, spec: Vec<Complex<f32>>, scr: Vec<Complex<f32>>, win: Vec<f32>,
    tex: Option<TextureHandle>, head: usize, needle: f32, cents: f32, frames: u32, t0: f64, fps: f32,
}
impl App {
    fn new() -> Self {
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(NFFT);
        let (buf, spec, scr) = (fft.make_input_vec(), fft.make_output_vec(), fft.make_scratch_vec());
        let mut dev = [0f32; 88];
        for (k, d) in dev.iter_mut().enumerate() {
            let x = k as f32;
            *d = -9.0 + 13.0 * (x * 0.21).sin() * (x * 0.043).cos() - if k > 50 { 6.0 } else { 0.0 };
            if (36..60).contains(&k) && k % 3 != 0 { *d *= 0.08; }
        }
        dev[48] = -6.4;
        Self { row: vec![0.0; COLS], synth: Synth { t: 0, note: 48, dev }, ring: VecDeque::from(vec![0.0; NFFT]), win: (0..NFFT).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / NFFT as f32).cos()).collect(), fft, buf, spec, scr, tex: None, head: 0, needle: 0.0, cents: 0.0, frames: 0, t0: 0.0, fps: 0.0 }
    }
    fn step(&mut self, ctx: &egui::Context) {
        if self.synth.t > (FS * (0.95 * 6.0 + 0.62)) as u64 { return; }
        let mut b = Vec::with_capacity(HOP);
        self.synth.block(&mut b);
        self.ring.drain(..HOP);
        self.ring.extend(b);
        for ((o, x), w) in self.buf.iter_mut().zip(self.ring.iter()).zip(&self.win) { *o = x * w; }
        self.fft.process_with_scratch(&mut self.buf, &mut self.spec, &mut self.scr).unwrap();
        let df = FS / NFFT as f32;
        let edge = |c: usize| 27.5 * 2f32.powf((c as f32 / 12.0 - 0.5) / 12.0) / df;
        let vals: Vec<f32> = (0..COLS).map(|c| {
            let (a, z) = (edge(c), edge(c + 1));
            let m = if z - a < 1.5 {
                let i = ((a + z) * 0.5) as usize; let f = (a + z) * 0.5 - i as f32;
                self.spec[i].norm() * (1.0 - f) + self.spec[i + 1].norm() * f
            } else { self.spec[a as usize..(z as usize + 1).min(self.spec.len())].iter().map(|c| c.norm()).fold(0.0, f32::max) };
            ((20.0 * (m + 1e-6).log10() + 12.0) / 68.0).clamp(0.0, 1.0)
        }).collect();
        let row: Vec<Color32> = vals.iter().map(|v| heat(*v)).collect();
        for (a, b) in self.row.iter_mut().zip(&vals) { *a = if *b > *a { *b } else { *a * 0.9 + *b * 0.1 }; }
        let tex = self.tex.get_or_insert_with(|| ctx.load_texture("wf", egui::ColorImage::filled([COLS, ROWS], BG), TextureOptions::LINEAR));
        self.head = (self.head + ROWS - 1) % ROWS;
        tex.set_partial([0, self.head], egui::ColorImage::new([COLS, 1], row), TextureOptions::LINEAR);
        // odczyt 1. partialu
        let f = 27.5 * 2f32.powf(self.synth.note as f32 / 12.0);
        let c = (f / df).round() as usize; let w = ((f * 0.05) / df).ceil() as usize + 1;
        let k = (c - w.min(c - 1)..c + w).max_by(|&a, &b| self.spec[a].norm().total_cmp(&self.spec[b].norm())).unwrap();
        let l = |i: usize| self.spec[i].norm().max(1e-9).ln();
        let d = 0.5 * (l(k - 1) - l(k + 1)) / (l(k - 1) - 2.0 * l(k) + l(k + 1));
        self.cents = 1200.0 * ((k as f32 + d) * df / f).log2();
        self.needle += (self.cents.clamp(-50.0, 50.0) - self.needle) * 0.12;
    }
}
impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _f: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.step(&ctx);
        let now = ctx.input(|i| i.time);
        self.frames += 1;
        if now - self.t0 > 2.0 { self.fps = self.frames as f32 / (now - self.t0) as f32; println!("fps {:.1}", self.fps); self.frames = 0; self.t0 = now; }
        let full = ui.max_rect();
        let p = ui.painter().clone();
        p.rect_filled(full, 0.0, BG);
        let m = 20.0;
        let kw = (full.width() - 2.0 * m) / 88.0;
        let x0 = full.left() + m;
        let note = self.synth.note;
        let fnt = |s: f32| FontId::proportional(s);
        // naglowek
        p.text(pos2(x0, 30.0), Align2::LEFT_CENTER, "muzykant", fnt(24.0), TXT);
        p.text(pos2(x0 + 132.0, 31.0), Align2::LEFT_CENTER, "Run 3  ·  korekta  ·  A4 = 440 Hz", fnt(15.0), MUTED);
        let ok = self.synth.dev.iter().filter(|d| d.abs() <= 2.0).count();
        p.text(pos2(full.right() - m, 31.0), Align2::RIGHT_CENTER, format!("dane syntetyczne  ·  {ok} / 88 w tolerancji  ·  {:.0} fps", self.fps), fnt(15.0), MUTED);
        // wodospad
        let kb_h = 104.0; let bottom = 270.0;
        let sp = Rect::from_min_max(pos2(x0, 58.0), pos2(full.right() - m, 150.0));
        let wf = Rect::from_min_max(pos2(x0, 154.0), pos2(full.right() - m, full.bottom() - bottom - kb_h));
        p.line_segment([sp.left_bottom(), sp.right_bottom()], Stroke::new(1.0, LINE));
        let sx = sp.width() / COLS as f32;
        for (i, v) in self.row.iter().enumerate() {
            let x = sp.left() + (i as f32 + 0.5) * sx; let y = sp.bottom() - v * sp.height();
            p.line_segment([pos2(x, sp.bottom()), pos2(x, y)], Stroke::new(sx.max(1.0), heat(0.25 + v * 0.6).gamma_multiply(0.55)));
        }
        p.add(egui::Shape::line(self.row.iter().enumerate().map(|(i, v)| pos2(sp.left() + (i as f32 + 0.5) * sx, sp.bottom() - v * sp.height())).collect(), Stroke::new(1.5, Color32::from_rgb(255, 214, 170))));
        if let Some(t) = &self.tex {
            let h = self.head as f32 / ROWS as f32; let split = wf.top() + wf.height() * (1.0 - h);
            p.image(t.id(), Rect::from_min_max(wf.min, pos2(wf.right(), split)), Rect::from_min_max(pos2(0.0, h), pos2(1.0, 1.0)), Color32::WHITE);
            p.image(t.id(), Rect::from_min_max(pos2(wf.left(), split), wf.max), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, h)), Color32::WHITE);
        }
        for oct in 0..8 { let x = x0 + (3 + 12 * oct) as f32 * kw; p.line_segment([pos2(x, wf.top()), pos2(x, wf.bottom())], Stroke::new(1.0, Color32::from_white_alpha(14))); }
        // mapa klawiszy: kolumna = polton, wiec wodospad pada na swoj klawisz
        let ky = wf.bottom() + 6.0;
        for k in 0..88 {
            let x = x0 + k as f32 * kw; let h = if is_black(k) { 58.0 } else { 90.0 };
            let r = Rect::from_min_size(pos2(x + 0.75, ky), vec2(kw - 1.5, h));
            let base = if is_black(k) { Color32::from_rgb(24, 28, 39) } else { Color32::from_rgb(46, 53, 70) };
            p.rect_filled(r, 2.0, base);
            p.rect_filled(Rect::from_min_max(pos2(r.left(), r.bottom() - 16.0), r.max), 2.0, dev_color(self.synth.dev[k]));
            if k == note { p.rect_stroke(r.expand(1.5), 3.0, Stroke::new(2.0, TXT), egui::StrokeKind::Outside); }
            if k % 12 == 3 { p.text(pos2(x + kw * 0.5, ky + 97.0), Align2::CENTER_CENTER, name(k), fnt(11.0), MUTED); }
        }
        // dol: akcja, igla, chor
        let y0 = ky + kb_h + 8.0; let w = full.width() - 2.0 * m; let hh = full.bottom() - y0 - 16.0;
        let a = Rect::from_min_size(pos2(x0, y0), vec2(w * 0.33, hh)); let g = Rect::from_min_size(pos2(a.right() + 14.0, y0), vec2(w * 0.40, hh)); let u = Rect::from_min_max(pos2(g.right() + 14.0, y0), pos2(x0 + w, y0 + hh));
        for r in [a, g, u] { p.rect_filled(r, 10.0, PANEL); p.rect_stroke(r, 10.0, Stroke::new(1.0, LINE), egui::StrokeKind::Inside); }
        let c = self.cents; let col = if c.abs() <= 2.0 { OK } else if c < 0.0 { LOW } else { HIGH };
        p.text(a.min + vec2(20.0, 26.0), Align2::LEFT_CENTER, format!("{}  ·  {}", name(note), ["jedyna struna", "struna lewa (1 z 2)", "struna środkowa (2 z 3)"][strings(note) - 1]), fnt(16.0), MUTED);
        p.text(a.min + vec2(20.0, 72.0), Align2::LEFT_CENTER, if c.abs() <= 2.0 { "Gotowe" } else if c < 0.0 { "Naciągnij" } else { "Poluzuj" }, fnt(40.0), col);
        p.text(a.min + vec2(20.0, 116.0), Align2::LEFT_CENTER, format!("o {} centa", pl(c.abs(), 1)), fnt(24.0), TXT);
        p.text(a.min + vec2(20.0, 158.0), Align2::LEFT_CENTER, ["Kliny: niepotrzebne", "Klin: na strunie prawej", "Kliny: na strunie lewej i prawej"][strings(note) - 1], fnt(15.0), MUTED);
        p.text(a.min + vec2(20.0, 182.0), Align2::LEFT_CENTER, ["Potem: następny klawisz", "Potem: struna prawa do unisonu", "Potem: struna lewa do unisonu"][strings(note) - 1], fnt(15.0), MUTED);
        // igla
        let cc = pos2(g.center().x, g.bottom() - 34.0); let rr = (hh - 62.0).min(g.width() * 0.46);
        let at = |c: f32, r: f32| -> Pos2 { let t = (-90.0 + c / 50.0 * 62.0f32).to_radians(); cc + vec2(t.cos() * r, t.sin() * r) };
        for i in -50..=50 { if i % 2 == 0 { let big = i % 10 == 0; let s = if (i as i32).abs() <= 2 { OK } else if big { TXT } else { LINE }; p.line_segment([at(i as f32, rr), at(i as f32, rr - if big { 16.0 } else { 9.0 })], Stroke::new(if big { 2.0 } else { 1.2 }, s)); if [-50, -20, 0, 20, 50].contains(&i) { p.text(at(i as f32, rr + 14.0), Align2::CENTER_CENTER, if i == 0 { "0".into() } else { format!("{i:+}").replace('-', "−") }, fnt(12.0), MUTED); } } }
        p.line_segment([cc, at(self.needle, rr - 6.0)], Stroke::new(3.0, col)); p.circle_filled(cc, 7.0, col);
        let f = 27.5 * 2f32.powf((note as f32 + c / 100.0) / 12.0);
        p.text(pos2(g.center().x, g.bottom() - 14.0), Align2::CENTER_CENTER, format!("{} Hz    {} c", pl(f, 2), pls(c, 1)), fnt(17.0), TXT);
        // chor
        p.text(u.min + vec2(18.0, 26.0), Align2::LEFT_CENTER, "Chór strun, zakres ±15 centów", fnt(15.0), MUTED);
        for (i, d) in [-9.8f32, c, -2.1].iter().enumerate() {
            let y = u.top() + 66.0 + i as f32 * 44.0; let (l, r) = (u.left() + 78.0, u.right() - 58.0);
            p.text(pos2(u.left() + 18.0, y), Align2::LEFT_CENTER, ["lewa", "środek", "prawa"][i], fnt(14.0), TXT);
            p.line_segment([pos2(l, y), pos2(r, y)], Stroke::new(2.0, LINE)); let mid = (l + r) * 0.5;
            p.line_segment([pos2(mid, y - 9.0), pos2(mid, y + 9.0)], Stroke::new(1.5, MUTED));
            p.circle_filled(pos2(mid + d / 15.0 * (r - l) * 0.5, y), 7.0, dev_color(*d * 3.0));
            p.text(pos2(u.right() - 16.0, y), Align2::RIGHT_CENTER, pls(*d, 1), fnt(14.0), MUTED);
        }
        ctx.request_repaint();
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn mic() -> Result<cpal::Stream, Box<dyn std::error::Error>> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    let d = cpal::default_host().default_input_device().ok_or("brak mikrofonu")?;
    let cfg = d.default_input_config()?;
    let (mut tx, _rx) = rtrb::RingBuffer::<f32>::new(1 << 16);
    let s = d.build_input_stream(cfg.into(), move |x: &[f32], _: &_| { for v in x { let _ = tx.push(*v); } }, |e| eprintln!("{e}"), None)?;
    s.play()?;
    Ok(s)
}
#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let _mic = if std::env::args().any(|a| a == "--mic") { mic().map_err(|e| eprintln!("mic: {e}")).ok() } else { None };
    let o = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_inner_size([1368.0, 912.0]).with_position([0.0, 0.0]), ..Default::default() };
    eframe::run_native("muzykant", o, Box::new(|_| Ok(Box::new(App::new()))))
}
#[cfg(target_arch = "wasm32")]
fn main() {
    use wasm_bindgen::JsCast;
    let c = web_sys::window().unwrap().document().unwrap().get_element_by_id("c").unwrap().dyn_into::<web_sys::HtmlCanvasElement>().unwrap();
    wasm_bindgen_futures::spawn_local(async move { eframe::WebRunner::new().start(c, eframe::WebOptions::default(), Box::new(|_| Ok(Box::new(App::new())))).await.unwrap(); });
}
