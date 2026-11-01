use crate::tray::TrayState;

pub const SIZE: u32 = 32;
const SAMPLES: u32 = 4;

type Rgb = [u8; 3];

const MARK: Rgb = [0x2e, 0x6a, 0x4a];
const WHITE: Rgb = [0xff, 0xff, 0xff];
const RED: Rgb = [0xb4, 0x23, 0x18];
const GRAY: Rgb = [0x5f, 0x66, 0x70];
const AMBER: Rgb = [0xb5, 0x47, 0x08];
const BLUE: Rgb = [0x1d, 0x5f, 0xbf];
const GREEN: Rgb = [0x1f, 0x7a, 0x3f];

const CX: f32 = 23.0;
const CY: f32 = 23.0;
const STROKE: f32 = 1.1;

struct Canvas {
    pixels: Vec<[f32; 4]>,
}

fn segment_distance(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx * dx + dy * dy;
    let t = if len == 0.0 {
        0.0
    } else {
        (((x - a.0) * dx + (y - a.1) * dy) / len).clamp(0.0, 1.0)
    };
    let (px, py) = (a.0 + t * dx - x, a.1 + t * dy - y);
    (px * px + py * py).sqrt()
}

fn in_triangle(x: f32, y: f32, p: [(f32, f32); 3]) -> bool {
    let side = |a: (f32, f32), b: (f32, f32)| (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0);
    let (d1, d2, d3) = (side(p[0], p[1]), side(p[1], p[2]), side(p[2], p[0]));
    let negative = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let positive = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(negative && positive)
}

impl Canvas {
    fn new() -> Self {
        Canvas {
            pixels: vec![[0.0; 4]; (SIZE * SIZE) as usize],
        }
    }

    fn fill(&mut self, color: Rgb, inside: impl Fn(f32, f32) -> bool) {
        let step = 1.0 / SAMPLES as f32;
        for py in 0..SIZE {
            for px in 0..SIZE {
                let mut hits = 0;
                for sy in 0..SAMPLES {
                    for sx in 0..SAMPLES {
                        let x = px as f32 + (sx as f32 + 0.5) * step;
                        let y = py as f32 + (sy as f32 + 0.5) * step;
                        if inside(x, y) {
                            hits += 1;
                        }
                    }
                }
                if hits == 0 {
                    continue;
                }
                let alpha = hits as f32 / (SAMPLES * SAMPLES) as f32;
                let dst = &mut self.pixels[(py * SIZE + px) as usize];
                let out_alpha = alpha + dst[3] * (1.0 - alpha);
                for c in 0..3 {
                    let src = color[c] as f32 / 255.0;
                    dst[c] = if out_alpha == 0.0 {
                        0.0
                    } else {
                        (src * alpha + dst[c] * dst[3] * (1.0 - alpha)) / out_alpha
                    };
                }
                dst[3] = out_alpha;
            }
        }
    }

    fn polyline(&mut self, color: Rgb, points: &[(f32, f32)], width: f32) {
        let points = points.to_vec();
        self.fill(color, move |x, y| {
            points
                .windows(2)
                .any(|w| segment_distance(x, y, w[0], w[1]) <= width)
        });
    }

    fn circle(&mut self, color: Rgb, cx: f32, cy: f32, r: f32) {
        self.fill(color, move |x, y| {
            (x - cx).powi(2) + (y - cy).powi(2) <= r * r
        });
    }

    fn rect(&mut self, color: Rgb, x0: f32, y0: f32, x1: f32, y1: f32) {
        self.fill(color, move |x, y| x >= x0 && x <= x1 && y >= y0 && y <= y1);
    }

    fn rgba(self) -> Vec<u8> {
        self.pixels
            .into_iter()
            .flat_map(|[r, g, b, a]| {
                [r, g, b, a].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
            })
            .collect()
    }
}

fn mark(canvas: &mut Canvas) {
    canvas.fill(MARK, |x, y| {
        let r = 6.0;
        let (cx, cy) = (x.clamp(r, SIZE as f32 - r), y.clamp(r, SIZE as f32 - r));
        (x - cx).powi(2) + (y - cy).powi(2) <= r * r
    });
    canvas.rect(WHITE, 4.0, 6.0, 20.0, 9.0);
    canvas.rect(WHITE, 10.5, 9.0, 13.5, 19.0);
    canvas.rect(WHITE, 6.0, 19.0, 18.0, 22.0);
}

fn badge_circle(canvas: &mut Canvas, color: Rgb) {
    canvas.circle(WHITE, CX, CY, 9.6);
    canvas.circle(color, CX, CY, 8.4);
}

pub fn rgba(state: TrayState) -> Vec<u8> {
    let mut canvas = Canvas::new();
    mark(&mut canvas);
    match state {
        TrayState::Stopped => {
            badge_circle(&mut canvas, RED);
            canvas.polyline(WHITE, &[(19.5, 19.5), (26.5, 26.5)], STROKE);
            canvas.polyline(WHITE, &[(26.5, 19.5), (19.5, 26.5)], STROKE);
        }
        TrayState::NotConfigured => {
            badge_circle(&mut canvas, GRAY);
            canvas.polyline(
                WHITE,
                &[
                    (20.0, 20.5),
                    (21.0, 18.8),
                    (23.0, 18.2),
                    (25.0, 18.8),
                    (26.0, 20.5),
                    (25.2, 22.0),
                    (23.0, 23.3),
                    (23.0, 24.6),
                ],
                STROKE,
            );
            canvas.circle(WHITE, 23.0, 27.6, 1.3);
        }
        TrayState::Paused => {
            badge_circle(&mut canvas, GRAY);
            canvas.rect(WHITE, 19.5, 19.0, 21.7, 27.0);
            canvas.rect(WHITE, 24.3, 19.0, 26.5, 27.0);
        }
        TrayState::Attention => {
            let outline = [(23.0, 12.0), (33.0, 31.5), (13.0, 31.5)];
            let inner = [(23.0, 14.6), (30.9, 30.3), (15.1, 30.3)];
            canvas.fill(WHITE, move |x, y| in_triangle(x, y, outline));
            canvas.fill(AMBER, move |x, y| in_triangle(x, y, inner));
            canvas.polyline(WHITE, &[(23.0, 19.5), (23.0, 25.0)], STROKE);
            canvas.circle(WHITE, 23.0, 28.0, 1.3);
        }
        TrayState::Sending => {
            badge_circle(&mut canvas, BLUE);
            canvas.polyline(WHITE, &[(23.0, 27.5), (23.0, 19.0)], STROKE);
            canvas.polyline(WHITE, &[(19.3, 22.7), (23.0, 19.0), (26.7, 22.7)], STROKE);
        }
        TrayState::AllClear => {
            badge_circle(&mut canvas, GREEN);
            canvas.polyline(WHITE, &[(19.0, 23.3), (22.0, 26.3), (27.3, 20.0)], STROKE);
        }
    }
    canvas.rgba()
}
