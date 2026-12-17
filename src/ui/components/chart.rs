use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use gtk4::{self as gtk, cairo, prelude::*};

use crate::core::history::Trace;
use crate::core::models::Section;

pub fn draw_series(
    ctx: &cairo::Context,
    color: gtk::gdk::RGBA,
    width: f64,
    height: f64,
    points: impl Iterator<Item = Option<(f64, f64)>>,
) -> Result<(), cairo::Error> {
    if width <= 0.0 || height <= 0.0 {
        return Ok(());
    }
    let (r, g, b) = (
        color.red().into(),
        color.green().into(),
        color.blue().into(),
    );
    ctx.rectangle(0.0, -1.0, width, height + 2.0);
    ctx.clip();
    ctx.set_source_rgba(r, g, b, 0.06);
    ctx.paint()?;
    ctx.set_source_rgba(r, g, b, 0.24);
    ctx.set_line_width(1.0);
    let rows = 2.0 * (height / 56.0).round().clamp(1.0, 4.0);
    let cols = (width / (height / rows)).round().clamp(4.0, 40.0);
    for i in 0..=cols as usize {
        let x = (width * i as f64 / cols).floor() + 0.5;
        ctx.move_to(x.min(width - 0.5), 0.0);
        ctx.line_to(x.min(width - 0.5), height);
    }
    for i in 0..=rows as usize {
        let y = (height * i as f64 / rows).floor() + 0.5;
        ctx.move_to(0.0, y);
        ctx.line_to(width, y);
    }
    ctx.stroke()?;
    ctx.set_line_width(2.0);
    ctx.set_line_cap(cairo::LineCap::Round);
    ctx.set_line_join(cairo::LineJoin::Round);
    let mut start = None;
    let mut end = 0.0;
    for point in points.chain([None]) {
        if let Some((time, level)) = point {
            let x = width * time;
            let y = height * (1.0 - level.clamp(0.0, 1.0));
            if start.is_none() {
                ctx.move_to(x - 0.5, y);
                start = Some(x);
            }
            ctx.line_to(x, y);
            end = x;
        } else if let Some(first) = start.take() {
            ctx.set_source_rgb(r, g, b);
            ctx.stroke_preserve()?;
            ctx.line_to(end, height);
            ctx.line_to(first, height);
            ctx.close_path();
            ctx.set_source_rgba(r, g, b, 0.32);
            ctx.fill()?;
        }
    }
    Ok(())
}

pub struct Spark {
    pub area: gtk::DrawingArea,
    trace: Rc<RefCell<Trace>>,
}
impl Spark {
    pub fn new(section: Section, range: &gtk::ToggleButton, name: &str) -> Self {
        let area = gtk::DrawingArea::builder()
            .content_height(42)
            .content_width(88)
            .hexpand(true)
            .accessible_role(gtk::AccessibleRole::Img)
            .build();
        area.add_css_class("monitor-chart");
        area.add_css_class(section.key());
        area.update_property(&[gtk::accessible::Property::Label(name)]);
        let trace = Rc::new(RefCell::new(Trace::default()));
        let data = trace.clone();
        let weak = area.downgrade();
        range.connect_toggled(move |_| {
            if let Some(a) = weak.upgrade() {
                a.queue_draw()
            }
        });
        let range = range.downgrade();
        area.set_draw_func(move |area, ctx, w, h| {
            let trace = data.borrow();
            let Some(&(now, _)) = trace.points.back() else {
                return;
            };
            let seconds = if range.upgrade().is_some_and(|r| r.is_active()) {
                300.0
            } else {
                60.0
            };
            let visible = || {
                trace
                    .points
                    .iter()
                    .filter(|(t, _)| now.duration_since(*t).as_secs_f64() <= seconds)
            };
            let peak = if section == Section::Internet {
                visible().filter_map(|(_, v)| *v).fold(1.0, f64::max)
            } else {
                1.0
            };
            let points = visible().map(|&(time, value)| {
                let x = 1.0 - now.duration_since(time).as_secs_f64() / seconds;
                Some((x, value? / peak))
            });
            ctx.translate(0.0, 2.0);
            if let Err(error) = draw_series(ctx, area.color(), w.into(), (h - 4).into(), points) {
                eprintln!("Could not draw chart: {error}");
            }
        });
        Self { area, trace }
    }
    pub fn push(&self, time: Instant, value: Option<f64>) {
        self.trace.borrow_mut().push(time, value);
        self.area.queue_draw();
    }
    pub fn gap(&self) {
        self.trace.borrow_mut().gap = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chart_fill_stops_at_missing_samples() {
        let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 120, 60).unwrap();
        let ctx = cairo::Context::new(&surface).unwrap();
        let points = [
            Some((0.0, 0.9)),
            Some((0.25, 0.9)),
            None,
            Some((0.75, 0.9)),
            Some((1.0, 0.9)),
        ];
        draw_series(&ctx, gtk::gdk::RGBA::BLUE, 120.0, 60.0, points.into_iter()).unwrap();
        drop(ctx);
        let pixels = surface.data().unwrap();
        let alpha = |x: usize| {
            let i = (120 * 40 + x) * 4;
            u32::from_ne_bytes(pixels[i..i + 4].try_into().unwrap()) >> 24
        };
        assert!(alpha(15) > alpha(45));
        assert!(alpha(105) > alpha(45));
        assert!(alpha(60) > alpha(45));
    }
}
