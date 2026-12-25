mod action;
mod animation;
mod archive;
pub(crate) mod color;
mod rectangle;

mod r#async;
mod effect;
pub mod error;
mod font;
mod gamefile;
mod granny;
mod map;
mod model;
mod server;
mod smoothing;
mod sprite;
mod texture;
mod video;

pub use self::action::*;
pub use self::animation::*;
pub(crate) use self::archive::client::{client_file, show_client_files_problem};
#[cfg(test)]
pub(crate) use self::archive::client::{sha256, test_archive, test_client_dir, test_grf_file};
#[cfg(test)]
pub(crate) use self::archive::Archive;
pub use self::r#async::*;
pub use self::effect::EffectLoader;
pub use self::font::{FontLoader, FontSize, GlyphInstruction, OverflowBehavior, Scaling};
pub use self::gamefile::*;
pub use self::granny::{GrannyLoader, GrannyModel};
pub use self::map::{GAT_TILE_SIZE, MapLoader};
pub use self::model::*;
pub use self::server::{ClientInfo, ClientInfoPathExt, PacketVersion, ServiceId, load_client_info};
pub use self::smoothing::{smooth_ground_normals, smooth_model_normals};
pub use self::sprite::*;
pub use self::texture::{ImageType, TextureLoader, TextureSetBuilder, TextureSetTexture};
pub use self::video::VideoLoader;

// Placeholders of Korangar's own archive, only for videos Korangar can't play, its own grayscale interface icons and
// version 2.4 models it can't read yet. A game file that is missing or broken has no placeholder: it is reported and not drawn, like
// the original client does (CResMgr::Get kro_c1.exe 0x500D00).
pub const FALLBACK_PNG_FILE: &str = "missing.png";
pub const FALLBACK_TGA_FILE: &str = "missing.tga";
pub const FALLBACK_MODEL_FILE: &str = "missing.rsm";
