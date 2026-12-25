//! The screenshot of "Screenshot Trade" (mode message 0x44 -> `CMode::ProcessScreenShot` 0x661D40): the next frame
//! gets a stamp at its bottom left and is saved as `ScreenShot\screenNNN.jpg` next to the exe, then the chat shows
//! "<path> is Saved." in COLORREF 0xFF00.
// ponytail: only the trade asks for one; the PrintScreen key (H-05, w5-qol) can call `request_screenshot` as well.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use chrono::{DateTime, Datelike, Local, Timelike};
use korangar_networking::MessageColor;

use crate::Client;
use crate::features::chat::ChatChannel;
use crate::graphics::{Color, ScreenPosition};
use crate::loaders::FontSize;
use crate::renderer::AlignHorizontal;
use crate::state::{ClientStatePathExt, client_state};

/// `[0x1118A84]`: the number of the next file, counted up per screenshot.
static NEXT_NUMBER: AtomicU32 = AtomicU32::new(0);

/// 0x661F84: `"%d/%02d/%02d/%s  %02d: %02d: %02d     %s"` (date, weekday, time, the text of message 0x44).
pub(crate) fn stamp_text(now: DateTime<Local>, text: &str) -> String {
    const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    format!(
        "{}/{:02}/{:02}/{}  {:02}: {:02}: {:02}     {}",
        now.year(),
        now.month(),
        now.day(),
        DAYS[now.weekday().num_days_from_sunday() as usize],
        now.hour(),
        now.minute(),
        now.second(),
        text
    )
}

impl Client {
    /// Mode message 0x44: the next frame is stamped with `text` and saved.
    pub(crate) fn request_screenshot(&mut self, text: String) {
        self.client_state.follow_mut(client_state().trade()).screenshot_stamp = Some(stamp_text(Local::now(), &text));
        self.graphics_engine.request_screenshot();
    }

    /// 0x661F98-0x662027: the stamp in black at (5, h-16), (3, h-16), (4, h-15), (4, h-17), then white at (4, h-16).
    pub(crate) fn render_screenshot_stamp(&self) {
        let Some(stamp) = self.client_state.follow(client_state().trade()).screenshot_stamp.as_deref() else { return };
        let bottom = self.graphics_engine.get_window_size().y as f32;
        let copies = [(5.0, 16.0, Color::BLACK), (3.0, 16.0, Color::BLACK), (4.0, 15.0, Color::BLACK), (4.0, 17.0, Color::BLACK), (4.0, 16.0, Color::WHITE)];
        for (left, up, color) in copies {
            let position = ScreenPosition { left, top: bottom - up };
            self.top_interface_renderer.render_text(stamp, position, color, FontSize(12.0), AlignHorizontal::Left);
        }
    }

    /// After a frame: saves the requested screenshot once the engine captured it.
    pub(crate) fn save_requested_screenshot(&mut self) {
        if self.client_state.follow(client_state().trade()).screenshot_stamp.is_none() {
            return;
        }
        let Some(result) = self.graphics_engine.take_screenshot() else { return };
        self.client_state.follow_mut(client_state().trade()).screenshot_stamp = None;
        // An MCP screenshot that waited for this frame gets the next one.
        #[cfg(feature = "mcp")]
        if self.mcp.as_ref().is_some_and(|mcp| !mcp.pending_screenshots.is_empty()) {
            self.graphics_engine.request_screenshot();
        }
        let Ok(image) = result else { return };
        let directory = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|parent| parent.join("ScreenShot")))
            .unwrap_or_else(|| PathBuf::from("ScreenShot"));
        let _ = std::fs::create_dir_all(&directory);
        let path = loop {
            let path = directory.join(format!("screen{:03}.jpg", NEXT_NUMBER.fetch_add(1, Ordering::Relaxed)));
            if !path.exists() {
                break path;
            }
        };
        if image::DynamicImage::ImageRgba8(image).to_rgb8().save_with_format(&path, image::ImageFormat::Jpeg).is_ok() {
            let green = MessageColor::Rgb { red: 0, green: 255, blue: 0 };
            self.talk_line(format!("{} is Saved.", path.display()), green, ChatChannel::System, 0x00EF);
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::stamp_text;

    #[test]
    fn stamp() {
        let now = chrono::Local.with_ymd_and_hms(2026, 10, 11, 9, 5, 7).unwrap();
        assert_eq!(stamp_text(now, "[Trade_Bob]"), "2026/10/11/Sunday  09: 05: 07     [Trade_Bob]");
    }
}
