//! HUD coordinates are logical points relative to the selected display.
use rune::{Align, DisplayTarget, Drag, OverlayPlacement, Phase, ScreenEdge};

const BOTTOM_GAP: f32 = 32.;
pub const BOTTOM: OverlayPlacement = OverlayPlacement::Edge {
    edge: ScreenEdge::Bottom,
    align: Align::Center,
    margin: BOTTOM_GAP,
    inset: 0.,
};
struct Screen {
    display: DisplayTarget,
    origin: (i32, i32),
    size: (u32, u32),
    scale: f32,
    work: [f32; 4],
}
impl Screen {
    fn from(d: rune::Display) -> Self {
        let ((x, y), (w, h)) = d.work_area();
        let scale = d.scale as f32;
        Self {
            display: d.id.map(DisplayTarget::Id).unwrap_or_default(),
            origin: d.position,
            size: d.size,
            scale,
            work: [
                (x - d.position.0) as f32 / scale,
                (y - d.position.1) as f32 / scale,
                w as f32 / scale,
                h as f32 / scale,
            ],
        }
    }
    fn local(&self, (x, y): (i32, i32)) -> Option<[f32; 2]> {
        let (x, y) = (x - self.origin.0, y - self.origin.1);
        (x >= 0 && y >= 0 && (x as u32) < self.size.0 && (y as u32) < self.size.1)
            .then_some([x as f32 / self.scale, y as f32 / self.scale])
    }
}

fn place(
    [left, top, w, h]: [f32; 4],
    (width, height): (f32, f32),
    [x, y]: [f32; 2],
    magnet: &mut Option<usize>,
) -> OverlayPlacement {
    let dx = (w - width).max(0.);
    let dy = (h - height).max(0.);
    let mut x = (x - left).clamp(0., dx);
    let mut y = (y - top).clamp(0., dy);
    // Compare the unsnapped HUD origin to each edge-centred origin on every
    // move. A wider breakaway radius prevents flicker at the capture boundary.
    const CATCH: f32 = 46.;
    const RELEASE: f32 = 62.;
    const GAP: f32 = 16.;
    let points = [
        (dx / 2., GAP.min(dy)),
        (dx / 2., (dy - BOTTOM_GAP).max(0.)),
        (GAP.min(dx), dy / 2.),
        ((dx - GAP).max(0.), dy / 2.),
    ];
    let distance = |i: usize| {
        let (a, b) = points[i];
        (x - a).hypot(y - b)
    };
    *magnet = magnet.filter(|&i| distance(i) <= RELEASE).or_else(|| {
        (0..points.len())
            .min_by(|&a, &b| distance(a).total_cmp(&distance(b)))
            .filter(|&i| distance(i) <= CATCH)
    });
    // Keep the same anchor as reset, including when the editor grows upward.
    if *magnet == Some(1) {
        return BOTTOM;
    }
    if let Some(i) = *magnet {
        (x, y) = points[i];
    }
    OverlayPlacement::Rect {
        x: left + x,
        y: top + y,
        width,
        height,
    }
}

pub struct Position {
    current: (DisplayTarget, OverlayPlacement),
    start: (DisplayTarget, OverlayPlacement),
    screens: Vec<Screen>,
    shown: Option<DisplayTarget>,
    magnet: Option<usize>,
}
impl Default for Position {
    fn default() -> Self {
        let current = (DisplayTarget::UnderPointer, BOTTOM);
        Self {
            start: current.clone(),
            current,
            screens: Vec::new(),
            shown: None,
            magnet: None,
        }
    }
}
// The drag rectangle is the reference for every resize. Never rebase on a
// clamped position, so deleting text brings the panel back to its original spot.
fn resize_rect(work: [f32; 4], placement: OverlayPlacement, size: (f32, f32)) -> OverlayPlacement {
    let OverlayPlacement::Rect {
        x,
        y,
        height: original,
        ..
    } = placement
    else {
        return placement;
    };
    let [left, top, w, h] = work;
    let (width, height) = size;
    let spare = (h - original).max(0.);
    let fraction = if spare > 0. { (y - top) / spare } else { 0.5 };
    let anchor = if fraction < 0.33 {
        0.
    } else if fraction > 0.67 {
        1.
    } else {
        0.5
    };
    OverlayPlacement::Rect {
        x: x.clamp(left, left + (w - width).max(0.)),
        y: (y + (original - height) * anchor).clamp(top, top + (h - height).max(0.)),
        width,
        height,
    }
}

impl Position {
    pub fn refresh(&mut self) {
        self.screens = rune::displays().into_iter().map(Screen::from).collect();
        self.shown = None;
    }

    pub fn locate(&mut self, local: impl Fn((i32, i32)) -> Option<(f32, f32)>, size: (f32, f32)) {
        self.shown = self
            .screens
            .iter()
            .find(|screen| {
                let Some((x, y)) = local(screen.origin) else {
                    return false;
                };
                let dx = size.0 / 2. - x;
                let dy = size.1 / 2. - y;
                dx >= 0.
                    && dy >= 0.
                    && dx < screen.size.0 as f32 / screen.scale
                    && dy < screen.size.1 as f32 / screen.scale
            })
            .map(|s| s.display.clone());
    }

    fn screen(&self) -> Option<&Screen> {
        let target = if self.current.0 == DisplayTarget::UnderPointer {
            self.shown.as_ref()
        } else {
            Some(&self.current.0)
        };
        self.screens
            .iter()
            .find(|s| Some(&s.display) == target)
            .or_else(|| {
                self.screens
                    .iter()
                    .min_by(|a, b| a.work[3].total_cmp(&b.work[3]))
            })
    }

    pub fn max_height(&self) -> f32 {
        self.screen().map_or(720., |s| s.work[3] - BOTTOM_GAP - 8.)
    }

    pub fn placement(&self, size: (f32, f32)) -> OverlayPlacement {
        let Some(screen) = self.screen() else {
            return self.current.1;
        };
        if self.current.1 == BOTTOM {
            let below = if cfg!(windows) {
                0.
            } else {
                (screen.size.1 as f32 / screen.scale - screen.work[1] - screen.work[3]).max(0.)
            };
            return OverlayPlacement::Edge {
                edge: ScreenEdge::Bottom,
                align: Align::Center,
                margin: BOTTOM_GAP + below,
                inset: 0.,
            };
        }
        resize_rect(screen.work, self.current.1, size)
    }

    pub fn reset(&mut self) -> (DisplayTarget, OverlayPlacement) {
        self.magnet = None;
        self.current.1 = BOTTOM;
        self.current.clone()
    }
    pub fn drag(
        &mut self,
        d: &mut Drag,
        size: (f32, f32),
        top_inset: f32,
    ) -> Option<(DisplayTarget, OverlayPlacement)> {
        if d.phase == Phase::Down {
            self.magnet = None;
            let [x, y] = d.window_point();
            d.set_data_xy([x, y - top_inset]);
            self.start = self.current.clone();
            self.screens = rune::displays().into_iter().map(Screen::from).collect();
            return None;
        }
        let up = d.phase == Phase::Up;
        if up && d.cancelled() {
            self.current = self.start.clone();
            return Some(self.current.clone());
        }
        if d.data == 0. {
            if d.dx.hypot(d.dy) < 4. {
                return (up && d.clicks == 2).then(|| self.reset());
            }
            d.data = 1.;
        }
        let point = d.screen_point()?;
        let (screen, [x, y]) = self
            .screens
            .iter()
            .find_map(|s| Some((s, s.local(point)?)))?;
        let [gx, gy] = d.data_xy();
        if self.current.0 != screen.display {
            self.magnet = None;
        }
        let next = (
            screen.display.clone(),
            place(screen.work, size, [x - gx, y - gy], &mut self.magnet),
        );
        if self.current == next {
            return None;
        }
        self.current = next.clone();
        Some(next)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn growth_keeps_edges_and_centre_anchored_and_clamps_to_work_area() {
        let work = [0., 24., 1440., 900.];
        for (y, expected) in [
            (24., 24.),
            (424., 274.),
            (824., 524.),
            (490., 340.),
            (750., 450.),
        ] {
            let original = OverlayPlacement::Rect {
                x: 22.,
                y,
                width: 460.,
                height: 100.,
            };
            assert_eq!(
                resize_rect(work, original, (460., 400.)),
                OverlayPlacement::Rect {
                    x: 22.,
                    y: expected,
                    width: 460.,
                    height: 400.
                }
            );
            assert_eq!(resize_rect(work, original, (460., 100.)), original);
            let OverlayPlacement::Rect { y, .. } = resize_rect(work, original, (460., 860.)) else {
                panic!()
            };
            assert!((24. ..=64.).contains(&y));
        }
    }
    #[test]
    fn live_snap_holds_and_releases_at_all_four_edges() {
        let bounds = [0., 24., 1440., 876.];
        for (size, dx, dy) in [((460., 108.), 980., 768.), ((420., 52.), 1020., 824.)] {
            for (i, (a, b)) in [
                (dx / 2., 16.),
                (dx / 2., dy - 32.),
                (16., dy / 2.),
                (dx - 16., dy / 2.),
            ]
            .into_iter()
            .enumerate()
            {
                let mut magnet = None;
                let mut drag = |delta| {
                    place(
                        bounds,
                        size,
                        if i < 2 {
                            [a + delta, 24. + b]
                        } else {
                            [a, 24. + b + delta]
                        },
                        &mut magnet,
                    )
                };
                let goal = if i == 1 {
                    Position::default().reset().1
                } else {
                    OverlayPlacement::Rect {
                        x: a,
                        y: 24. + b,
                        width: size.0,
                        height: size.1,
                    }
                };
                assert_ne!(drag(55.), goal);
                assert_eq!(drag(40.), goal);
                assert_eq!(drag(55.), goal);
                assert_ne!(drag(65.), goal);
                assert_ne!(drag(55.), goal);
                assert_eq!(drag(-20.), goal);
            }
            assert_eq!(
                place(bounds, size, [100., 300.], &mut None),
                OverlayPlacement::Rect {
                    x: 100.,
                    y: 300.,
                    width: size.0,
                    height: size.1
                }
            );
            assert_eq!(
                place(bounds, size, [-12., 0.], &mut None),
                place(bounds, size, [0., 24.], &mut None)
            );
        }
    }
}
