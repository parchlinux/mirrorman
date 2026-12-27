use std::cell::Cell;
use std::f64::consts::PI;
use std::rc::Rc;

use gtk4::prelude::*;

#[derive(Clone)]
pub struct ProgressRing {
    pub widget: gtk4::DrawingArea,
    fraction: Rc<Cell<f64>>,
    spinning: Rc<Cell<bool>>,
    angle: Rc<Cell<f64>>,
    tick_active: Rc<Cell<bool>>,
}

impl ProgressRing {
    pub fn new(size: i32) -> Self {
        let fraction: Rc<Cell<f64>> = Rc::new(Cell::new(0.0));
        let spinning = Rc::new(Cell::new(false));
        let angle: Rc<Cell<f64>> = Rc::new(Cell::new(0.0));
        let tick_active = Rc::new(Cell::new(false));

        let widget = gtk4::DrawingArea::new();
        widget.set_content_width(size);
        widget.set_content_height(size);
        widget.set_valign(gtk4::Align::Center);
        widget.set_halign(gtk4::Align::Center);

        let frac_draw = fraction.clone();
        let spin_draw = spinning.clone();
        let angle_draw = angle.clone();
        widget.set_draw_func(move |area, cr, width, height| {
            let w = width as f64;
            let h = height as f64;
            let cx = w / 2.0;
            let cy = h / 2.0;
            let stroke = (w.min(h) * 0.14).clamp(2.2, 3.5);
            let radius = (w.min(h) - stroke) / 2.0 - 0.5;

            let color = area.color();

            cr.set_line_width(stroke);
            cr.set_line_cap(gtk4::cairo::LineCap::Round);
            cr.set_source_rgba(
                color.red() as f64,
                color.green() as f64,
                color.blue() as f64,
                0.20,
            );
            cr.arc(cx, cy, radius, 0.0, 2.0 * PI);
            let _ = cr.stroke();

            cr.set_source_rgba(0.0, 0.66, 1.0, 0.95);
            if spin_draw.get() {
                let start = angle_draw.get();
                let end = start + PI * 0.65;
                cr.arc(cx, cy, radius, start, end);
                let _ = cr.stroke();
            } else {
                let f = frac_draw.get().clamp(0.0, 1.0);
                if f > 0.0 {
                    let start = -PI / 2.0;
                    let end = start + f * 2.0 * PI;
                    cr.arc(cx, cy, radius, start, end);
                    let _ = cr.stroke();
                }
            }
        });

        Self {
            widget,
            fraction,
            spinning,
            angle,
            tick_active,
        }
    }

    pub fn set_fraction(&self, value: f64) {
        self.spinning.set(false);
        self.fraction.set(value.clamp(0.0, 1.0));
        self.widget.queue_draw();
    }

    pub fn set_spinning(&self, active: bool) {
        self.spinning.set(active);
        if active && !self.tick_active.get() {
            self.tick_active.set(true);
            let spinning = self.spinning.clone();
            let angle = self.angle.clone();
            let tick_active = self.tick_active.clone();
            self.widget.add_tick_callback(move |area, _| {
                if !spinning.get() {
                    tick_active.set(false);
                    return gtk4::glib::ControlFlow::Break;
                }
                angle.set((angle.get() + 0.14) % (2.0 * PI));
                area.queue_draw();
                gtk4::glib::ControlFlow::Continue
            });
        } else {
            self.widget.queue_draw();
        }
    }
}
