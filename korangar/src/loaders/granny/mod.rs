//! Granny (`.gr2`) job actors: the model resource of kro_c1's
//! `C3dGrannyModelRes` (load `0x9FB540`) and its motion cache (`0x9FF1F0`).

use std::sync::{Arc, Mutex, OnceLock};

use hashbrown::HashMap;
#[cfg(feature = "debug")]
use korangar_debug::logging::{Colorize, print_debug};
use korangar_loaders::FileLoader;
use ragnarok_formats::granny::pose::{AnimationBinding, find_bone};
use ragnarok_formats::granny::{DIFFUSE_TEXTURE_TYPE, GrannyFile};
use ragnarok_packets::JobId;
use serde::Deserialize;

use super::error::LoadError;
use super::{GameFileLoader, TextureLoader};
use crate::graphics::{Texture, TextureSet};
use crate::world::{JobIdentity, Library};

const EXE_TABLE_PATH: &str = "data\\korangar\\exe\\granny.ron";
const EXE_TABLE_ORIGINAL: &str = include_str!("../../../archive/data/korangar/exe/granny.ron");
/// `CResMgr` prefix of the `gr2` type (`0x44E5D0`).
const MODEL_DIRECTORY: &str = "data\\model\\3dmob\\";
/// `model\3dmob_bone\%d_%s.gr2` (`0xD67D84`).
const MOTION_DIRECTORY: &str = "data\\model\\3dmob_bone\\";
/// `ALPHAREF` of the Granny face list (`0x4E9B80`, test `GREATEREQUAL`).
const ALPHA_REFERENCE: u32 = 0xCF;

#[derive(Debug, Deserialize)]
pub struct GrannyExe {
    pub motion_names: Vec<String>,
    pub set_jobs: Vec<u16>,
    pub skipped_set: usize,
    pub flag_job: u16,
    pub emblem_mesh: usize,
}

static EXE_TABLE: OnceLock<GrannyExe> = OnceLock::new();

fn exe_table(loader: &GameFileLoader) -> &'static GrannyExe {
    EXE_TABLE.get_or_init(|| {
        loader
            .get(EXE_TABLE_PATH)
            .ok()
            .and_then(|bytes| ron::from_str(&String::from_utf8_lossy(&bytes)).ok())
            .unwrap_or_else(|| ron::from_str(EXE_TABLE_ORIGINAL).expect("data/korangar/exe/granny.ron parses"))
    })
}

/// One drawn mesh in `Models[0].MeshBindings` order.
pub struct GrannyDrawMesh {
    pub mesh: usize,
    /// Position in `MeshBindings` (the flag's emblem mesh is index 1).
    pub binding_index: usize,
    /// `NewMeshBinding` (`0x1001A645`): skeleton bone per mesh bone binding,
    /// 0 when the name is not found.
    pub to_bone_indices: Vec<usize>,
    pub texture_index: i32,
}

/// One motion: its file and the binding of its animation to the model.
pub struct GrannyMotion {
    pub file: GrannyFile,
    pub binding: AnimationBinding,
}

pub struct GrannyModel {
    pub name: String,
    pub file: GrannyFile,
    pub skeleton: usize,
    pub meshes: Vec<GrannyDrawMesh>,
    /// Stand, move, attack, dead, damage.
    pub motions: Vec<Option<GrannyMotion>>,
    pub texture_set: Arc<TextureSet>,
    /// `0x763B66`: X rotation pi/2 when the name contains "90", else pi.
    pub rotation_x: f32,
    pub flag_job: u16,
    pub emblem_mesh: usize,
}

pub struct GrannyLoader {
    game_file_loader: Arc<GameFileLoader>,
    texture_loader: Arc<TextureLoader>,
    cache: Mutex<HashMap<String, Arc<GrannyModel>>>,
}

fn load_error(message: String) -> LoadError {
    LoadError::UnsupportedFormat(message)
}

/// `0x9FB5D7`: atoi of up to 4 characters after the first '_' up to '.'.
fn motion_set(name: &str) -> Option<usize> {
    let (_, tail) = name.split_once('_')?;
    let digits: String = tail
        .chars()
        .take_while(|character| *character != '.')
        .take(4)
        .take_while(char::is_ascii_digit)
        .collect();
    Some(digits.parse().unwrap_or(0))
}

/// The exe's texture: A4R4G4B4 with alpha, A1R5G5B5 without (format table
/// `0xEE3900`), alpha tested `>= 0xCF`, so alpha becomes 0 or 255 here.
/// Premultiplied for Korangar's model pass.
fn texture_pixels(rgba: &[u8], has_alpha: bool) -> Vec<u8> {
    rgba.chunks_exact(4)
        .flat_map(|pixel| {
            let quantize = |value: u8| match has_alpha {
                true => (value >> 4) * 17,
                false => (value & 0xF8) | (value >> 5),
            };
            let alpha = match has_alpha {
                true => (pixel[3] >> 4) as u32 * 17 >= ALPHA_REFERENCE,
                false => true,
            };
            match alpha {
                true => [quantize(pixel[0]), quantize(pixel[1]), quantize(pixel[2]), 255],
                false => [0, 0, 0, 0],
            }
        })
        .collect()
}

impl GrannyLoader {
    pub fn new(game_file_loader: Arc<GameFileLoader>, texture_loader: Arc<TextureLoader>) -> Self {
        Self {
            game_file_loader,
            texture_loader,
            cache: Mutex::new(HashMap::new()),
        }
    }

    fn read(&self, path: &str) -> Result<GrannyFile, LoadError> {
        let bytes = self.game_file_loader.get(path).map_err(LoadError::File)?;
        GrannyFile::from_bytes(&bytes).map_err(|error| load_error(format!("{path}: {error}")))
    }

    /// The model of a job sprite name like `Guildflag90_1.gr2`, cached by
    /// name like `CResMgr::Get`.
    pub fn get_or_load(&self, library: &Library, name: &str) -> Result<Arc<GrannyModel>, LoadError> {
        if let Some(model) = self.cache.lock().unwrap().get(name) {
            return Ok(model.clone());
        }

        let model = Arc::new(self.load(library, name)?);
        self.cache.lock().unwrap().insert(name.to_owned(), model.clone());
        Ok(model)
    }

    fn load(&self, library: &Library, name: &str) -> Result<GrannyModel, LoadError> {
        let exe = exe_table(&self.game_file_loader);
        // C3dGrannyModelRes::Load fails without a motion set number.
        let set = motion_set(name).ok_or_else(|| load_error(format!("{name}: no motion set in the name")))?;
        // A missing or unreadable model is a CResMgr::Get failure: the red report of 0x5008E0 (w3-m2-map-load).
        let model_path = format!("{MODEL_DIRECTORY}{name}");
        let file = self.read(&model_path).inspect_err(|_| self.game_file_loader.report_load_failure(&model_path))?;
        let model = file.models.first().ok_or_else(|| load_error(format!("{name}: no model")))?;
        let skeleton_index = model.skeleton.ok_or_else(|| load_error(format!("{name}: model without a skeleton")))?;
        let skeleton = &file.skeletons[skeleton_index];

        // Texture of a mesh: the material of triangle group 0, its diffuse
        // texture, then the first texture of that name (0x9FB7B4).
        let mut textures: Vec<Arc<Texture>> = Vec::new();
        let mut texture_names: Vec<&str> = Vec::new();
        let mut meshes = Vec::new();
        for (binding_index, mesh_index) in model.mesh_bindings.iter().copied().enumerate() {
            let mesh = &file.meshes[mesh_index];
            let texture = mesh
                .triangle_groups
                .first()
                .and_then(|group| usize::try_from(group.material_index).ok())
                .and_then(|index| mesh.material_bindings.get(index).copied().flatten())
                .and_then(|material| file.material_texture_by_type(material, DIFFUSE_TEXTURE_TYPE))
                .map(|texture| &file.textures[texture]);
            let Some(texture) = texture else {
                continue;
            };
            let Some(rgba) = texture.rgba.as_ref() else {
                continue;
            };

            let texture_index = match texture_names.iter().position(|name| *name == texture.name) {
                Some(index) => index,
                None => {
                    let image = image::RgbaImage::from_raw(texture.width, texture.height, texture_pixels(rgba, texture.has_alpha))
                        .ok_or_else(|| load_error(format!("{name}: texture size mismatch")))?;
                    textures.push(self.texture_loader.create_color(&texture.name, image, false));
                    texture_names.push(&texture.name);
                    textures.len() - 1
                }
            };

            meshes.push(GrannyDrawMesh {
                mesh: mesh_index,
                binding_index,
                to_bone_indices: mesh
                    .bone_bindings
                    .iter()
                    .map(|bone| find_bone(skeleton, bone).unwrap_or(0))
                    .collect(),
                texture_index: texture_index as i32,
            });
        }

        let motions = (0..exe.motion_names.len())
            .map(|motion| self.load_motion(library, exe, set, motion, model, skeleton))
            .collect();
        let texture_set = Arc::new(self.texture_loader.create_texture_set(name, textures));

        Ok(GrannyModel {
            name: name.to_owned(),
            rotation_x: match name.contains("90") {
                true => std::f32::consts::FRAC_PI_2,
                false => std::f32::consts::PI,
            },
            skeleton: skeleton_index,
            meshes,
            motions,
            texture_set,
            flag_job: exe.flag_job,
            emblem_mesh: exe.emblem_mesh,
            file,
        })
    }

    /// `0x9FF1F0`: a missing file is skipped without a message; a file with
    /// another animation count than 1 is rejected (`0xA018B0`).
    fn load_motion(
        &self,
        library: &Library,
        exe: &GrannyExe,
        set: usize,
        motion: usize,
        model: &ragnarok_formats::granny::GrannyModel,
        skeleton: &ragnarok_formats::granny::GrannySkeleton,
    ) -> Option<GrannyMotion> {
        if set == exe.skipped_set {
            return None;
        }
        let path = match motion {
            0 => format!(
                "{MODEL_DIRECTORY}{}",
                library.get::<JobIdentity>(JobId(*exe.set_jobs.get(set)?))
            ),
            _ => format!("{MOTION_DIRECTORY}{set}_{}.gr2", exe.motion_names[motion]),
        };
        // Archive keys are lowercase; `GameFileLoader::get` lowercases, but
        // `file_exists` does not (job names are mixed case: `Empelium90_0.gr2`).
        if !self.game_file_loader.file_exists(&path.to_lowercase()) {
            return None;
        }

        let file = match self.read(&path) {
            Ok(file) if file.animations.len() == 1 => file,
            Ok(_) => {
                #[cfg(feature = "debug")]
                print_debug!("[{}] {path}: only single-animation files are supported", "error".red());
                return None;
            }
            Err(_error) => {
                #[cfg(feature = "debug")]
                print_debug!("[{}] can't load {path}: {:?}", "error".red(), _error);
                return None;
            }
        };
        let binding = AnimationBinding::new(&file.animations[0], &model.name, skeleton)?;
        Some(GrannyMotion { file, binding })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_values() {
        let table: GrannyExe = ron::from_str(EXE_TABLE_ORIGINAL).unwrap();
        assert_eq!(table.motion_names, ["stand", "move", "attack", "dead", "damage"]);
        assert_eq!(table.set_jobs, [1288, 722, 1324, 1000, 1000, 1000, 1000, 1286, 1285, 1287]);
        assert_eq!((table.skipped_set, table.flag_job, table.emblem_mesh), (1, 722, 1));
    }

    #[test]
    fn motion_set_follows_the_first_underscore() {
        assert_eq!(motion_set("Guildflag90_1.gr2"), Some(1));
        assert_eq!(motion_set("Kguardian90_7.gr2"), Some(7));
        assert_eq!(motion_set("TREASUREBOX_2.gr2"), Some(2));
        assert_eq!(motion_set("a_b_3.gr2"), Some(0));
        assert_eq!(motion_set("plain.gr2"), None);
    }

    #[test]
    fn texture_alpha_is_tested_at_0xcf() {
        let pixels = texture_pixels(&[255, 128, 7, 208, 255, 128, 7, 207], true);
        assert_eq!(pixels, [255, 136, 0, 255, 0, 0, 0, 0]);
        assert_eq!(texture_pixels(&[255, 128, 7, 0], false), [255, 132, 0, 255]);
    }
}
