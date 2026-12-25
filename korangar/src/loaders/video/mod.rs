use std::iter;
use std::sync::{Arc, OnceLock};

#[cfg(feature = "debug")]
use korangar_debug::logging::{Colorize, Timer, print_debug};
use korangar_loaders::FileLoader;
use korangar_video::bink::{BinkTables, BinkVideo};
use korangar_video::ivf::Ivf;
use wgpu::TextureFormat;

use crate::loaders::{GameFileLoader, TextureLoader};
use crate::world::{Video, VideoFrame};

const BIK_FILE_ENDING: &str = ".bik";
const IVF_FILE_ENDING: &str = ".ivf";

/// binkw32.dll decoder tables (moddable, see the file for the DLL addresses).
const BINK_TABLES_PATH: &str = "data\\korangar\\exe\\bink_video.ron";
const ORIGINAL_BINK_TABLES: &str = include_str!("../../../archive/data/korangar/exe/bink_video.ron");

pub struct VideoLoader {
    game_file_loader: Arc<GameFileLoader>,
    texture_loader: Arc<TextureLoader>,
    bink_tables: OnceLock<BinkTables>,
}

impl VideoLoader {
    pub fn new(game_file_loader: Arc<GameFileLoader>, texture_loader: Arc<TextureLoader>) -> Self {
        Self {
            game_file_loader,
            texture_loader,
            bink_tables: OnceLock::new(),
        }
    }
}

impl VideoLoader {
    pub fn is_video_file(&self, path: &str) -> bool {
        path.ends_with(BIK_FILE_ENDING)
    }

    /// The tables from the archives when they parse and are usable, else the original ones.
    fn bink_tables(&self) -> &BinkTables {
        self.bink_tables.get_or_init(|| {
            self.game_file_loader
                .get(BINK_TABLES_PATH)
                .ok()
                .and_then(|bytes| ron::from_str::<BinkTables>(&String::from_utf8_lossy(&bytes)).ok())
                .filter(|tables| tables.validate().is_ok())
                .unwrap_or_else(|| ron::from_str(ORIGINAL_BINK_TABLES).expect("data/korangar/exe/bink_video.ron parses"))
        })
    }

    /// The exe opens `data\video\<texture name>` (0xA22FB0 prepends `video\`,
    /// CFile::Open 0x4F9010 prepends `data\` and reads the archives in order,
    /// so a mod's file wins). Kept for mods: a pre-encoded AV1 `<name>.bik.ivf`
    /// when there is no `.bik`.
    fn load_video(&self, path: &str) -> Option<Video> {
        let path = format!("data\\video\\{path}");

        #[cfg(feature = "debug")]
        let timer = Timer::new_dynamic(format!("load video data from {}", path.magenta()));

        let video = match self.game_file_loader.get(&path) {
            Ok(file_data) => self.load_bink(&path, file_data),
            Err(_) => self.load_ivf(&format!("{path}{IVF_FILE_ENDING}")),
        };

        // A dropped timer reports "failed".
        #[cfg(feature = "debug")]
        if video.is_some() {
            timer.stop();
        }

        video
    }

    fn load_bink(&self, path: &str, file_data: Vec<u8>) -> Option<Video> {
        let video = match BinkVideo::new(file_data, self.bink_tables().clone()) {
            Ok(video) => video,
            Err(_error) => {
                // The exe shows BinkGetError in a message box here (0xA22580 -> 0x661710); Korangar logs it.
                #[cfg(feature = "debug")]
                print_debug!("Can't open Bink video file `{}`: {}", path, _error);
                return None;
            }
        };

        // 0x4EB6E0: the video texture is created with the frame size, the model UVs are in frame space.
        let texture = self
            .texture_loader
            .create_raw(path, video.width(), video.height(), 1, TextureFormat::Rgba8UnormSrgb, false);

        Some(Video::bink(video, texture))
    }

    fn load_ivf(&self, path: &str) -> Option<Video> {
        let Ok(mut file_data) = self.game_file_loader.get(path) else {
            #[cfg(feature = "debug")]
            print_debug!("Could not find video file `{}`", path.trim_end_matches(IVF_FILE_ENDING));
            return None;
        };

        // The cached IVF files carry a blake3 hash value at the end, which we cut off.
        file_data.truncate(file_data.len().saturating_sub(blake3::OUT_LEN));

        let mut ivf = match Ivf::new(file_data.as_slice()) {
            Ok(ivf_file) => ivf_file,
            Err(_error) => {
                #[cfg(feature = "debug")]
                print_debug!("Can't open IVF video file `{}`: {}", path, _error);
                return None;
            }
        };

        if ivf.four_cc() != [b'A', b'V', b'0', b'1'] && ivf.four_cc() != [b'a', b'v', b'0', b'1'] {
            #[cfg(feature = "debug")]
            print_debug!("IVF is not an AV1 video file: {:?}", ivf.four_cc());
            return None;
        }

        let width = ivf.width() as u32;
        let height = ivf.height() as u32;
        let timescale = ivf.header().timebase_numerator as f64 / ivf.header().timebase_denominator as f64;

        let texture = self.texture_loader.create_raw(path, width, height, 1, TextureFormat::Rgba8UnormSrgb, false);

        let frames = Vec::from_iter(iter::from_fn(|| {
            ivf.read_frame().ok().flatten().map(|frame| VideoFrame {
                timestamp: frame.timestamp as i64,
                packet: frame.packet.into(),
            })
        }));

        Some(Video::new(width, height, timescale, frames, texture))
    }

    pub fn load(&self, path: &str) -> Video {
        match self.load_video(path) {
            Some(video) => video,
            None => {
                // 0x4EB7D1..0x4EB8C2: without a video the texture is 1x1 with pixel 0.
                let image = image::RgbaImage::new(1, 1);
                let texture = self.texture_loader.create_color(path, image, false);

                Video::new(1, 1, 1.0, Vec::new(), texture)
            }
        }
    }
}
