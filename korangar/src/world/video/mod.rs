use std::sync::Arc;

use korangar_video::bink::BinkVideo;
use korangar_video::{Decoder, Error, Picture};
use wgpu::{Extent3d, Queue, TexelCopyBufferLayout, TexelCopyTextureInfo};

use crate::graphics::Texture;

pub struct Video {
    width: u32,
    height: u32,
    playback: Playback,
    rgba_data: Vec<u8>,
    texture: Arc<Texture>,
}

enum Playback {
    Av1(Av1Playback),
    Bink(BinkPlayback),
}

struct Av1Playback {
    timescale: f64,
    frames: Vec<VideoFrame>,
    decoder: Decoder,
    current_timestamp: f64,
    last_timestamp: i64,
    next_picture_timestamp: i64,
    next_frame_index: usize,
    next_picture: Option<Picture>,
}

/// Bink playback as kro_c1.exe drives binkw32.dll (update 0xA226A0): frames
/// follow the header frame rate, late frames are decoded without being shown
/// (BinkShouldSkip) and the last frame loops to the first (loop mode 1).
struct BinkPlayback {
    video: BinkVideo,
    /// Seconds per frame from the header.
    frame_duration: f64,
    elapsed: f64,
    next_frame_time: f64,
    due: bool,
}

/// ponytail: at most this many frames are decoded per update when playback is
/// behind (e.g. after a hitch); the rest of the gap is dropped instead of
/// stalling the render thread. Raise it if long videos visibly drift.
const MAX_BINK_CATCH_UP_FRAMES: u32 = 8;

pub struct VideoFrame {
    pub timestamp: i64,
    pub packet: Arc<[u8]>,
}

impl Video {
    pub fn new(width: u32, height: u32, timescale: f64, frames: Vec<VideoFrame>, texture: Arc<Texture>) -> Self {
        Self {
            width,
            height,
            playback: Playback::Av1(Av1Playback {
                timescale,
                frames,
                decoder: Decoder::new().expect("Can't create decoder"),
                current_timestamp: 0.0,
                last_timestamp: -1,
                next_picture_timestamp: -1,
                next_frame_index: 0,
                next_picture: None,
            }),
            rgba_data: vec![0; width as usize * height as usize * 4],
            texture,
        }
    }

    /// The texture must be exactly as large as the video frame.
    pub fn bink(video: BinkVideo, texture: Arc<Texture>) -> Self {
        let (width, height) = (video.width(), video.height());
        let (dividend, divider) = video.frame_rate();
        Self {
            width,
            height,
            playback: Playback::Bink(BinkPlayback {
                frame_duration: f64::from(divider) / f64::from(dividend),
                video,
                elapsed: 0.0,
                next_frame_time: 0.0,
                due: false,
            }),
            rgba_data: vec![0; width as usize * height as usize * 4],
            texture,
        }
    }

    pub fn check_for_next_frame(&mut self) {
        let Playback::Av1(playback) = &mut self.playback else {
            return;
        };

        if playback.frames.is_empty() || playback.next_picture_timestamp >= 0 {
            return;
        }

        match playback.decoder.get_picture(playback.next_picture.take()) {
            Ok(picture) => {
                let next_timestamp = picture.timestamp().unwrap_or(0);

                if next_timestamp < playback.last_timestamp {
                    // Video is looping.
                    playback.current_timestamp = 0.0;
                }
                playback.last_timestamp = next_timestamp;

                playback.next_picture_timestamp = next_timestamp;
                playback.next_picture = Some(picture);
            }
            Err(Error::Again) => loop {
                match playback.decoder.send_pending_data() {
                    Ok(_) => { /* No pending data left */ }
                    Err(Error::Again) => break,
                    Err(_error) => {
                        /* Decoding error. Nothing we can do. */
                        return;
                    }
                }

                let Some(frame) = playback.frames.get(playback.next_frame_index) else {
                    playback.next_frame_index = 0;
                    continue;
                };
                playback.next_frame_index += 1;

                let timestamp = (frame.timestamp as f64 / playback.timescale).floor() as i64;

                match playback.decoder.send_data(Arc::clone(&frame.packet), None, Some(timestamp), None) {
                    Ok(_) => continue,
                    Err(Error::Again) => match playback.decoder.send_pending_data() {
                        Ok(_) | Err(Error::Again) => break,
                        Err(_error) => {
                            /* Decoding error. Nothing we can do. */
                            return;
                        }
                    },
                    Err(_error) => {
                        /* Decoding error. Nothing we can do. */
                        return;
                    }
                }
            },
            Err(_error) => { /* Decoding error. Nothing we can do. */ }
        };
    }

    /// Delta time is expected to be in seconds.
    pub fn should_show_next_frame(&mut self, delta_time: f64) -> bool {
        match &mut self.playback {
            Playback::Av1(playback) => {
                if playback.frames.is_empty() {
                    return false;
                }

                let ms = delta_time * 1000.0;
                playback.current_timestamp += ms;

                playback.next_picture_timestamp >= 0 && playback.current_timestamp.floor() as i64 >= playback.next_picture_timestamp
            }
            Playback::Bink(playback) => {
                playback.elapsed += delta_time;
                playback.due = playback.elapsed >= playback.next_frame_time;
                playback.due
            }
        }
    }

    pub fn update_texture(&mut self, queue: &Queue) {
        match &mut self.playback {
            Playback::Av1(playback) => {
                playback.next_picture_timestamp = -1;

                let Some(picture) = playback.next_picture.as_ref() else {
                    return;
                };

                picture.write_rgba8(&mut self.rgba_data);
            }
            Playback::Bink(playback) => {
                if !std::mem::take(&mut playback.due) {
                    return;
                }

                // Decode the due frame and every frame that is already late, show only the last one.
                let mut decoded = 0;
                while playback.elapsed >= playback.next_frame_time {
                    if decoded == MAX_BINK_CATCH_UP_FRAMES {
                        playback.next_frame_time = playback.elapsed + playback.frame_duration;
                        break;
                    }
                    // A broken frame keeps the previous picture, the next frames still play.
                    let _ = playback.video.decode_next();
                    playback.next_frame_time += playback.frame_duration;
                    decoded += 1;
                }

                playback.video.write_rgba(&mut self.rgba_data);
            }
        }

        queue.write_texture(
            TexelCopyTextureInfo {
                texture: self.texture.get_texture(),
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            self.rgba_data.as_slice(),
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(self.width * 4),
                rows_per_image: Some(self.height),
            },
            Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
    }

    pub fn get_texture(&self) -> &Arc<Texture> {
        &self.texture
    }
}
