//! The stream window as the session sees it, from the connection's first step to the end of the stream.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use miroar_protocol::crop::Crop;
use miroar_protocol::video::{SourceColor, VideoFormat};

use super::main_thread::OnMain;
use super::render::Device;
use super::video::MacVideo;
use super::window::StreamWindow;
use crate::actions::Point;
use crate::platform::{ConnectStep, LoaderTexts, OutputError, ScreenPoint, StreamView, VideoOutput, WindowOptions};

/// A tool waits for the answer to place the pointer: late, it is useless.
const SCREEN_POINT_TIMEOUT: Duration = Duration::from_millis(300);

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

    fn is_closed(&self) -> bool {
        self.is_closed.load(Ordering::Acquire)
    }

    fn close(&self) {
        OnMain::run_later(&self.window, StreamWindow::close);
    }

    fn show_texts(&self, texts: &LoaderTexts) {
        let texts = texts.clone();
        OnMain::run_later(&self.window, move |window| window.show_texts(&texts));
    }

    fn show_notice(&self, text: &str) {
        let text = text.to_owned();
        OnMain::run_later(&self.window, move |window| window.show_notice(&text));
    }

    fn show_crop(&self, crop: Crop) {
        OnMain::run_later(&self.window, move |window| window.show_crop(crop));
    }

    fn allow_hiding_desktop(&self, is_allowed: bool) {
        OnMain::run_later(&self.window, move |window| window.allow_hiding_desktop(is_allowed));
    }

    fn screen_point(&self, point: Point) -> Option<ScreenPoint> {
        let (reply, answer) = mpsc::sync_channel(1);
        OnMain::run_later(&self.window, move |window| {
            let _ = reply.try_send(window.screen_point(point));
        });
        answer.recv_timeout(SCREEN_POINT_TIMEOUT).ok().flatten()
    }
}
