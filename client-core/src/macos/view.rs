//! The stream window as the session sees it, from the connection's first step to the end of the stream.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use miroar_protocol::video::{SourceColor, VideoFormat};

use super::capture::MacCapture;
use super::main_thread::OnMain;
use super::render::Device;
use super::video::MacVideo;
use super::window::StreamWindow;
use crate::capture_session::{CaptureError, CaptureOutput, CaptureRequest};
use crate::platform::{ConnectStep, OutputError, StreamView, VideoOutput, WindowOptions};

pub struct MacView {
    window: Arc<OnMain<StreamWindow>>,
    device: Device,
    options: WindowOptions,
    is_closed: Arc<AtomicBool>,
}

impl MacView {
    pub fn new(
        window: OnMain<StreamWindow>,
        device: Device,
        options: WindowOptions,
        is_closed: Arc<AtomicBool>,
    ) -> Self {
        Self { window: Arc::new(window), device, options, is_closed }
    }
}

impl StreamView for MacView {
    fn show_step(&self, step: ConnectStep) {
        OnMain::run_later(&self.window, move |window| window.show_step(step));
    }

    fn show_failure(&self, title: &str, detail: &str) {
        let (title, detail) = (title.to_owned(), detail.to_owned());
        OnMain::run_later(&self.window, move |window| window.show_failure(&title, &detail));
    }

    fn start_video(
        &self,
        format: &VideoFormat,
        color: Option<&SourceColor>,
    ) -> Result<Box<dyn VideoOutput>, OutputError> {
        let video =
            MacVideo::open(self.window.clone(), &self.device, format, color, &self.options, self.is_closed.clone())?;
        Ok(Box::new(video))
    }

    fn start_capture(&self, request: &CaptureRequest) -> Result<Box<dyn CaptureOutput>, CaptureError> {
        let on_step = |step| self.show_step(step);
        let capture = MacCapture::open(self.window.clone(), &self.device, request, self.is_closed.clone(), &on_step)?;
        Ok(Box::new(capture))
    }

    fn is_closed(&self) -> bool {
        self.is_closed.load(Ordering::Acquire)
    }

    fn close(&self) {
        OnMain::run_later(&self.window, StreamWindow::close);
    }

    fn show_notice(&self, text: &str) {
        let text = text.to_owned();
        OnMain::run_later(&self.window, move |window| window.show_notice(&text));
    }
}
