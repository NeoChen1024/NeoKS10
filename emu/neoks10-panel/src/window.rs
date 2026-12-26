//! The window: the picture at a whole number of screen pixels for each of
//! its pixels, in the middle. F11 changes to the full screen and back.
//!
//! On Wayland, the compositor gives the time of each picture. X11 has no
//! such event, so a timer gives 60 pictures in each second there.

use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::{Duration, Instant};

use ks10_panel::table::{HEIGHT, PALETTE, WIDTH};
use ks10_panel::{Brightness, Picture};
use softbuffer::{Context, Surface};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, KeyEvent, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, OwnedDisplayHandle};
use winit::keyboard::{Key, NamedKey};
use winit::platform::wayland::ActiveEventLoopExtWayland;
use winit::window::{Fullscreen, Window, WindowId};

use crate::Last;

const FRAME: Duration = Duration::from_nanos(1_000_000_000 / 60);

struct App {
    context: Context<OwnedDisplayHandle>,
    surface: Option<Surface<OwnedDisplayHandle, Rc<Window>>>,
    last: Last,
    lamps: Brightness,
    picture: Picture,
    /// The time of the last step of the brightness.
    then: Instant,
    /// The size of the last picture on the screen.
    drawn: Option<PhysicalSize<u32>>,
    end: Result<(), String>,
}

/// Show the panel until the window closes or `neoks10` ends.
pub fn run(last: Last, tau: Duration) -> Result<(), String> {
    let e = EventLoop::new().map_err(|e| e.to_string())?;
    let mut app = App {
        context: Context::new(e.owned_display_handle()).map_err(|e| e.to_string())?,
        surface: None,
        last,
        lamps: Brightness::new(tau),
        picture: Picture::new(),
        then: Instant::now(),
        drawn: None,
        end: Ok(()),
    };
    e.run_app(&mut app).map_err(|e| e.to_string())?;
    app.end
}

impl App {
    fn open(&mut self, e: &ActiveEventLoop) -> Result<(), String> {
        let size = PhysicalSize::new(WIDTH as u32, HEIGHT as u32);
        let a = Window::default_attributes()
            .with_title("NeoKS10")
            .with_inner_size(size)
            .with_min_inner_size(size);
        let w = Rc::new(e.create_window(a).map_err(|e| e.to_string())?);
        self.surface = Some(Surface::new(&self.context, w).map_err(|e| e.to_string())?);
        Ok(())
    }

    /// Draw the panel of now. Returns true if a new picture is on its way to
    /// the screen.
    fn draw(&mut self) -> Result<bool, String> {
        let Some(s) = &mut self.surface else {
            return Ok(false);
        };
        let f = self.last.get().ok_or("neoks10 ended")?;
        let now = Instant::now();
        self.lamps.step(&f, now - self.then);
        self.then = now;
        let changed = self.picture.show(&self.lamps.get());
        let window = s.window().clone();
        let size = window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return Ok(false);
        };
        if !changed && self.drawn == Some(size) {
            return Ok(false);
        }
        s.resize(w, h).map_err(|e| e.to_string())?;
        let mut b = s.buffer_mut().map_err(|e| e.to_string())?;
        scale(
            self.picture.pixels(),
            &mut b,
            size.width as usize,
            size.height as usize,
        );
        window.pre_present_notify();
        b.present().map_err(|e| e.to_string())?;
        self.drawn = Some(size);
        Ok(true)
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, e: &ActiveEventLoop) {
        if self.surface.is_none()
            && let Err(t) = self.open(e)
        {
            self.end = Err(t);
            e.exit();
        }
    }

    fn new_events(&mut self, _: &ActiveEventLoop, cause: StartCause) {
        if let (StartCause::ResumeTimeReached { .. }, Some(s)) = (cause, &self.surface) {
            s.window().request_redraw();
        }
    }

    fn window_event(&mut self, e: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(s) = &self.surface else { return };
        match event {
            WindowEvent::CloseRequested => e.exit(),
            WindowEvent::Resized(_) => s.window().request_redraw(),
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key: Key::Named(NamedKey::F11),
                        state: ElementState::Pressed,
                        repeat: false,
                        ..
                    },
                ..
            } => {
                let full = s.window().fullscreen().is_none();
                s.window()
                    .set_fullscreen(full.then_some(Fullscreen::Borderless(None)));
            }
            WindowEvent::RedrawRequested => match self.draw() {
                // The compositor asks for the next picture.
                Ok(true) if e.is_wayland() => {
                    if let Some(s) = &self.surface {
                        s.window().request_redraw();
                    }
                    e.set_control_flow(ControlFlow::Wait);
                }
                Ok(_) => e.set_control_flow(ControlFlow::WaitUntil(self.then + FRAME)),
                Err(t) => {
                    self.end = Err(t);
                    e.exit();
                }
            },
            _ => {}
        }
    }
}

/// Draw the picture `from` in the middle of `to`, `n` × `n` pixels for each
/// of its pixels, with the largest `n` that fits. The rest has the colour of
/// the frame of the panel. A window that is too small shows a part.
fn scale(from: &[u32], to: &mut [u32], w: usize, h: usize) {
    let n = (w / WIDTH).min(h / HEIGHT).max(1);
    let (left, top) = (
        w.saturating_sub(n * WIDTH) / 2,
        h.saturating_sub(n * HEIGHT) / 2,
    );
    let metal = PALETTE[2];
    let mut lines = to.chunks_exact_mut(w);
    for l in lines.by_ref().take(top) {
        l.fill(metal);
    }
    for row in from.as_chunks::<WIDTH>().0 {
        let Some(first) = lines.next() else { return };
        first.fill(metal);
        for (d, p) in first[left..].chunks_mut(n).zip(row) {
            d.fill(*p);
        }
        for l in lines.by_ref().take(n - 1) {
            l.copy_from_slice(first);
        }
    }
    lines.for_each(|l| l.fill(metal));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_whole_number_of_pixels_in_the_middle() {
        let mut from = vec![1; WIDTH * HEIGHT];
        from[0] = 7;
        from[WIDTH * HEIGHT - 1] = 9;
        for (w, h, n) in [
            (WIDTH, HEIGHT, 1),
            (1920, 1080, 1),
            (2560, 1440, 2),
            (2570, 1500, 2),
            (3840, 2160, 3),
        ] {
            let mut to = vec![0; w * h];
            scale(&from, &mut to, w, h);
            let count = |v| to.iter().filter(|&&p| p == v).count();
            assert_eq!(
                (count(7), count(9), count(0)),
                (n * n, n * n, 0),
                "{w} x {h}"
            );
            assert_eq!(count(PALETTE[2]), w * h - n * n * WIDTH * HEIGHT);
            let (x, y) = ((w - n * WIDTH) / 2, (h - n * HEIGHT) / 2);
            assert_eq!(to.iter().position(|&p| p == 7), Some(y * w + x));
        }
        // Too small: a part of the picture, no panic.
        let mut to = vec![0; 100 * 50];
        scale(&from, &mut to, 100, 50);
        assert_eq!((to[0], to[1]), (7, 1));
    }
}
