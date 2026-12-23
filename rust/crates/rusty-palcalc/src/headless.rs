//! Runs the window without a screen: the software renderer draws into memory, time only
//! moves when told to, and input is sent as events. For screenshots and tests.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use slint::Rgb8Pixel;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{LogicalPosition, PhysicalSize, PlatformError, SharedString};

struct HeadlessPlatform {
    window: Rc<MinimalSoftwareWindow>,
    clock: Rc<Cell<Duration>>,
}

impl Platform for HeadlessPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.window.clone())
    }

    fn duration_since_start(&self) -> Duration {
        self.clock.get()
    }
}

/// The one headless window of this process.
pub struct Screen {
    window: Rc<MinimalSoftwareWindow>,
    clock: Rc<Cell<Duration>>,
}

/// Makes Slint draw off screen. Call once per process, before [`crate::build`].
pub fn install(width: u32, height: u32) -> Screen {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    window.set_size(PhysicalSize::new(width, height));
    let clock = Rc::new(Cell::new(Duration::ZERO));
    slint::platform::set_platform(Box::new(HeadlessPlatform {
        window: window.clone(),
        clock: clock.clone(),
    }))
    .expect("the headless platform is installed once");
    Screen { window, clock }
}

impl Screen {
    /// Lets `ms` milliseconds pass, so animations and timers move on.
    pub fn advance(&self, ms: u64) {
        self.clock.set(self.clock.get() + Duration::from_millis(ms));
        slint::platform::update_timers_and_animations();
    }

    fn send(&self, event: WindowEvent) {
        self.window.window().dispatch_event(event);
        self.advance(16);
    }

    /// Moves the pointer to a window point without pressing a button.
    pub fn hover(&self, x: f32, y: f32) {
        self.send(WindowEvent::PointerMoved {
            position: LogicalPosition::new(x, y),
        });
    }

    pub fn click(&self, x: f32, y: f32) {
        let position = LogicalPosition::new(x, y);
        self.send(WindowEvent::PointerMoved { position });
        self.send(WindowEvent::PointerPressed {
            position,
            button: PointerEventButton::Left,
        });
        self.send(WindowEvent::PointerReleased {
            position,
            button: PointerEventButton::Left,
        });
    }

    /// Presses at `from`, moves to `to` in small steps, and lets go.
    pub fn drag(&self, from: (f32, f32), to: (f32, f32)) {
        let start = LogicalPosition::new(from.0, from.1);
        self.send(WindowEvent::PointerMoved { position: start });
        self.send(WindowEvent::PointerPressed {
            position: start,
            button: PointerEventButton::Left,
        });
        for step in 1..=10 {
            let t = step as f32 / 10.0;
            let position =
                LogicalPosition::new(from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
            self.send(WindowEvent::PointerMoved { position });
        }
        let end = LogicalPosition::new(to.0, to.1);
        self.send(WindowEvent::PointerMoved { position: end });
        self.send(WindowEvent::PointerReleased {
            position: end,
            button: PointerEventButton::Left,
        });
        // If anything glided on after letting go, it would show by now.
        self.advance(2000);
    }

    /// One mouse-wheel notch at (x, y); positive `delta_y` is the wheel turned away from you.
    pub fn scroll(&self, x: f32, y: f32, delta_y: f32) {
        let position = LogicalPosition::new(x, y);
        self.send(WindowEvent::PointerMoved { position });
        self.send(WindowEvent::PointerScrolled {
            position,
            delta_x: 0.0,
            delta_y,
        });
    }

    pub fn type_text(&self, text: &str) {
        for ch in text.chars() {
            let text: SharedString = ch.to_string().into();
            self.send(WindowEvent::KeyPressed { text: text.clone() });
            self.send(WindowEvent::KeyReleased { text });
        }
    }

    pub fn press_enter(&self) {
        let text: SharedString = slint::platform::Key::Return.into();
        self.send(WindowEvent::KeyPressed { text: text.clone() });
        self.send(WindowEvent::KeyReleased { text });
    }

    pub fn press_backspace(&self) {
        let text: SharedString = slint::platform::Key::Backspace.into();
        self.send(WindowEvent::KeyPressed { text: text.clone() });
        self.send(WindowEvent::KeyReleased { text });
    }

    pub fn press_escape(&self) {
        let text: SharedString = slint::platform::Key::Escape.into();
        self.send(WindowEvent::KeyPressed { text: text.clone() });
        self.send(WindowEvent::KeyReleased { text });
    }

    /// Draws the window as it is now into a PNG file.
    pub fn screenshot(&self, path: &Path) -> Result<(), String> {
        let size = self.window.window().size();
        let (width, height) = (size.width, size.height);
        let mut pixels = vec![Rgb8Pixel { r: 0, g: 0, b: 0 }; (width * height) as usize];
        self.window.request_redraw();
        self.window.draw_if_needed(|renderer| {
            renderer.render(&mut pixels, width as usize);
        });
        let bytes: Vec<u8> = pixels
            .iter()
            .flat_map(|pixel| [pixel.r, pixel.g, pixel.b])
            .collect();
        let image = image::RgbImage::from_raw(width, height, bytes)
            .ok_or("the buffer has the window's size")?;
        image.save(path).map_err(|error| error.to_string())
    }
}
