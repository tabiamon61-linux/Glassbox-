//! Tux w prawym dolnym rogu: po kliknięciu podskakuje i skrzeczy.
use eframe::egui::{self, pos2, vec2, Color32, Shape};
use std::{f32::consts::{PI, TAU}, fs, io::Write, process::{Command, Stdio}, thread, time::Instant};

const RATE: u32 = 22_050;
const JUMP: f32 = 0.55;

/// Dwa krótkie „kwa-ak” jako 16-bitowy WAV mono.
fn wav() -> Vec<u8> {
    let mut samples: Vec<i16> = Vec::new();
    for (length, high, low) in [(0.13_f32, 720.0_f32, 430.0_f32), (0.22, 640.0, 300.0)] {
        let count = (length * RATE as f32) as usize;
        let mut phase = 0.0_f32;
        for i in 0..count {
            let t = i as f32 / count as f32;
            let freq = high + (low - high) * t + 40.0 * (TAU * 9.0 * t).sin();
            phase += TAU * freq / RATE as f32;
            let tone = phase.sin() + 0.5 * (2.0 * phase).sin() + 0.3 * (3.0 * phase).sin();
            let rasp = 0.7 + 0.3 * (TAU * 55.0 * i as f32 / RATE as f32).sin();
            samples.push((tone * rasp * (PI * t).sin() * 7000.0) as i16);
        }
        samples.extend(std::iter::repeat(0).take(RATE as usize / 20));
    }
    let data = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend(b"RIFF");
    out.extend((36 + data).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend([1, 0, 1, 0]); // PCM, mono
    out.extend(RATE.to_le_bytes());
    out.extend((RATE * 2).to_le_bytes());
    out.extend([2, 0, 16, 0]);
    out.extend(b"data");
    out.extend(data.to_le_bytes());
    out.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    out
}

fn squawk() {
    thread::spawn(|| {
        let path = std::env::temp_dir().join(format!("glassbox-tux-{}.wav", std::process::id()));
        // create_new nie podąża za cudzym dowiązaniem w /tmp
        match fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => if f.write_all(&wav()).is_err() { return },
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return,
        }
        for player in ["pw-play", "paplay", "aplay"] {
            let status = Command::new(player).arg(&path)
                .stdout(Stdio::null()).stderr(Stdio::null()).status();
            if status.is_ok_and(|s| s.success()) {
                return;
            }
        }
        eprintln!("{}", crate::i18n::t("[glassbox] brak pw-play/paplay/aplay, Tux milczy", "[glassbox] no pw-play/paplay/aplay, Tux stays silent"));
    });
}

#[derive(Default)]
pub struct Tux {
    jumped: Option<Instant>,
}

impl Tux {
    pub fn show(&mut self, ctx: &egui::Context) {
        egui::Area::new("tux".into()).order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_BOTTOM, [-12.0, -8.0])
            .show(ctx, |ui| {
                let (rect, response) = ui.allocate_exact_size(vec2(60.0, 90.0), egui::Sense::click());
                if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.jumped = Some(Instant::now());
                    squawk();
                }
                let t = self.jumped.map_or(1.0, |j| j.elapsed().as_secs_f32() / JUMP);
                let lift = if t < 1.0 {
                    ctx.request_repaint();
                    (PI * t).sin() * 22.0
                } else {
                    0.0
                };
                draw(ui.painter(), pos2(rect.center().x, rect.bottom() - 6.0 - lift));
            });
    }
}

/// `feet` to środek linii stóp.
fn draw(p: &egui::Painter, feet: egui::Pos2) {
    let at = |x: f32, y: f32| feet + vec2(x, y);
    let black = Color32::from_rgb(0x10, 0x10, 0x14);
    let white = Color32::from_rgb(0xf2, 0xf2, 0xf2);
    let orange = Color32::from_rgb(0xff, 0xa3, 0x1a);
    let oval = |x: f32, y: f32, rx: f32, ry: f32, color: Color32| {
        let points = (0..32).map(|i| {
            let a = i as f32 / 32.0 * TAU;
            at(x + rx * a.cos(), y + ry * a.sin())
        }).collect();
        p.add(Shape::convex_polygon(points, color, egui::Stroke::NONE));
    };
    oval(-19.0, -22.0, 6.0, 15.0, black); // skrzydła
    oval(19.0, -22.0, 6.0, 15.0, black);
    oval(0.0, -25.0, 19.0, 25.0, black); // tułów
    oval(0.0, -50.0, 14.0, 14.0, black); // głowa
    oval(0.0, -20.0, 13.0, 18.0, white); // brzuch
    for x in [-5.0, 5.0] {
        oval(x, -54.0, 4.0, 5.0, white);
        oval(x * 0.8, -53.0, 1.8, 2.2, black);
    }
    oval(0.0, -45.0, 7.0, 4.0, orange); // dziób
    oval(-10.0, -1.0, 10.0, 4.5, orange); // stopy
    oval(10.0, -1.0, 10.0, 4.5, orange);
}

#[cfg(test)]
mod tests {
    #[test]
    fn wav_header_matches_length() {
        let w = super::wav();
        assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()) as usize, w.len() - 44);
    }
}
