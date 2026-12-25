//! Parses every official `.gr2` of the 2022 client. The GRFs are looked up in
//! `$KORANGAR_GRF_DIR`, else in `../korangar`.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

use flate2::read::ZlibDecoder;
use ragnarok_bytes::{ByteReader, FromBytes};
use ragnarok_formats::archive::{FileTableRow, Header};
use ragnarok_formats::granny::GrannyFile;
use ragnarok_formats::granny::pose::{AnimationBinding, DeformedVertex, MotionControl, composite_pose, deform, find_bone, local_pose};

const GRF_HEADER_SIZE: u64 = 46;

/// Name, counts (textures, materials, skeletons, vertex datas, topologies,
/// meshes, models, track groups, animations), bones per skeleton, vertices
/// and triangles per mesh, then duration and track count per animation.
type Expected = (&'static str, [usize; 9], &'static [usize], &'static [usize], &'static [usize], &'static [(f32, usize)]);

const EXPECTED: [Expected; 21] = [
    ("data\\model\\3dmob_bone\\1_attack.gr2", [7, 16, 1, 0, 0, 0, 1, 1, 1], &[50], &[], &[], &[(1.1333, 50)]),
    ("data\\model\\3dmob_bone\\2_damage.gr2", [0, 1, 1, 0, 0, 0, 1, 1, 1], &[22], &[], &[], &[(1.3333, 22)]),
    ("data\\model\\3dmob_bone\\2_dead.gr2", [0, 1, 1, 0, 0, 0, 1, 1, 1], &[22], &[], &[], &[(3.3333, 22)]),
    ("data\\model\\3dmob_bone\\7_attack.gr2", [0, 5, 1, 0, 0, 0, 1, 1, 1], &[35], &[], &[], &[(1.5, 35)]),
    ("data\\model\\3dmob_bone\\7_damage.gr2", [0, 5, 1, 0, 0, 0, 1, 1, 1], &[35], &[], &[], &[(2.0, 35)]),
    ("data\\model\\3dmob_bone\\7_dead.gr2", [0, 5, 1, 0, 0, 0, 1, 1, 1], &[35], &[], &[], &[(3.6667, 35)]),
    ("data\\model\\3dmob_bone\\7_move.gr2", [0, 5, 1, 0, 0, 0, 1, 1, 1], &[35], &[], &[], &[(2.0, 35)]),
    ("data\\model\\3dmob_bone\\8_attack.gr2", [0, 4, 1, 2, 2, 2, 1, 1, 1], &[43], &[40, 40], &[28, 28], &[(1.8333, 43)]),
    ("data\\model\\3dmob_bone\\8_damage.gr2", [0, 4, 1, 2, 2, 2, 1, 1, 1], &[43], &[40, 40], &[28, 28], &[(1.5, 43)]),
    ("data\\model\\3dmob_bone\\8_dead.gr2", [0, 4, 1, 2, 2, 2, 1, 1, 1], &[43], &[40, 40], &[28, 28], &[(3.0, 43)]),
    ("data\\model\\3dmob_bone\\8_move.gr2", [0, 4, 1, 2, 2, 2, 1, 1, 1], &[43], &[40, 40], &[28, 28], &[(1.8667, 43)]),
    ("data\\model\\3dmob_bone\\9_attack.gr2", [0, 4, 1, 0, 0, 0, 1, 1, 1], &[31], &[], &[], &[(1.5, 31)]),
    ("data\\model\\3dmob_bone\\9_damage.gr2", [0, 4, 1, 0, 0, 0, 1, 1, 1], &[31], &[], &[], &[(1.6667, 31)]),
    ("data\\model\\3dmob_bone\\9_dead.gr2", [0, 4, 1, 0, 0, 0, 1, 1, 1], &[31], &[], &[], &[(3.5333, 31)]),
    ("data\\model\\3dmob_bone\\9_move.gr2", [0, 4, 1, 0, 0, 0, 1, 1, 1], &[31], &[], &[], &[(1.9667, 31)]),
    (
        "data\\model\\3dmob\\aguardian90_8.gr2",
        [4, 8, 1, 6, 6, 6, 1, 1, 1],
        &[43],
        &[40, 40, 175, 175, 231, 206],
        &[28, 28, 214, 228, 238, 298],
        &[(3.3333, 43)],
    ),
    ("data\\model\\3dmob\\empelium90_0.gr2", [1, 2, 1, 1, 1, 1, 1, 1, 1], &[18], &[159], &[138], &[(9.9333, 18)]),
    ("data\\model\\3dmob\\guildflag90_1.gr2", [2, 5, 1, 2, 2, 2, 1, 1, 1], &[41], &[8, 288], &[6, 184], &[(5.6667, 41)]),
    (
        "data\\model\\3dmob\\kguardian90_7.gr2",
        [5, 10, 1, 5, 5, 5, 1, 1, 1],
        &[35],
        &[25, 160, 242, 174, 133],
        &[37, 166, 344, 222, 176],
        &[(2.0, 35)],
    ),
    (
        "data\\model\\3dmob\\sguardian90_9.gr2",
        [4, 10, 1, 4, 4, 4, 1, 1, 1],
        &[31],
        &[156, 242, 63, 118],
        &[164, 344, 88, 160],
        &[(2.0, 31)],
    ),
    ("data\\model\\3dmob\\treasurebox_2.gr2", [1, 2, 1, 1, 1, 1, 1, 1, 1], &[22], &[217], &[192], &[(3.0, 22)]),
];

fn grf_dir() -> PathBuf {
    std::env::var_os("KORANGAR_GRF_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../korangar"))
}

fn inflate(compressed: &[u8]) -> Vec<u8> {
    let mut data = Vec::new();
    ZlibDecoder::new(compressed).read_to_end(&mut data).expect("can't inflate");
    data
}

/// Every file with this extension of one GRF 0x200 archive, keyed by its
/// lower case name.
fn read_files(archive: &str, extension: &str) -> HashMap<String, Vec<u8>> {
    let path = grf_dir().join(archive);
    let mut file = File::open(&path).unwrap_or_else(|error| panic!("can't open {}: {error}", path.display()));

    let mut header_bytes = vec![0u8; GRF_HEADER_SIZE as usize];
    file.read_exact(&mut header_bytes).unwrap();
    let header = Header::from_bytes(&mut ByteReader::without_metadata(&header_bytes)).unwrap();
    assert_eq!(header.version, 0x200, "only GRF 0x200 is supported");

    file.seek(SeekFrom::Start(GRF_HEADER_SIZE + header.file_table_offset as u64)).unwrap();
    let mut sizes = [0u8; 8];
    file.read_exact(&mut sizes).unwrap();
    let mut compressed = vec![0u8; u32::from_le_bytes(sizes[0..4].try_into().unwrap()) as usize];
    file.read_exact(&mut compressed).unwrap();
    let table = inflate(&compressed);

    let mut reader = ByteReader::without_metadata(&table);
    let rows: Vec<FileTableRow> = (0..header.get_file_count())
        .map(|_| FileTableRow::from_bytes(&mut reader).unwrap())
        .filter(|row| row.file_name.to_lowercase().ends_with(extension))
        .collect();

    rows.into_iter()
        .map(|row| {
            file.seek(SeekFrom::Start(GRF_HEADER_SIZE + row.offset as u64)).unwrap();
            let mut entry = vec![0u8; row.compressed_size_aligned as usize];
            file.read_exact(&mut entry).unwrap();
            entry.truncate(row.compressed_size as usize);
            (row.file_name.to_lowercase(), inflate(&entry))
        })
        .collect()
}

fn official_files_with(extension: &str) -> HashMap<String, Vec<u8>> {
    let mut files = read_files("rdata.grf", extension);
    // data.grf wins like in the client's GRF order.
    files.extend(read_files("data.grf", extension));
    files
}

fn official_files() -> HashMap<String, Vec<u8>> {
    official_files_with(".gr2")
}

/// Granny models are job actors only: no map's object list names a `.gr2`.
#[test]
#[ignore = "needs the official GRFs"]
fn no_map_object_is_a_granny_model() {
    let maps = official_files_with(".rsw");
    assert!(maps.len() > 100, "{}", maps.len());
    for (name, bytes) in &maps {
        let lower = bytes.to_ascii_lowercase();
        assert!(!lower.windows(4).any(|window| window == b".gr2"), "{name}");
    }
}

#[test]
#[ignore = "needs the official GRFs"]
fn every_official_granny_file_parses_with_expected_counts() {
    let files = official_files();
    assert_eq!(files.len(), EXPECTED.len(), "{:?}", files.keys().collect::<Vec<_>>());

    for (name, counts, bones, vertices, triangles, animations) in EXPECTED {
        let bytes = files.get(name).unwrap_or_else(|| panic!("{name} is missing"));
        let file = GrannyFile::from_bytes(bytes).unwrap_or_else(|error| panic!("{name}: {error}"));
        let c = file.counts;

        assert_eq!(
            [
                c.textures,
                c.materials,
                c.skeletons,
                c.vertex_datas,
                c.tri_topologies,
                c.meshes,
                c.models,
                c.track_groups,
                c.animations
            ],
            counts,
            "{name}"
        );
        assert_eq!(file.skeletons.iter().map(|skeleton| skeleton.bones.len()).collect::<Vec<_>>(), bones, "{name}");
        assert_eq!(file.meshes.iter().map(|mesh| mesh.vertices.len()).collect::<Vec<_>>(), vertices, "{name}");
        assert_eq!(file.meshes.iter().map(|mesh| mesh.indices.len() / 3).collect::<Vec<_>>(), triangles, "{name}");
        for mesh in &file.meshes {
            assert!(mesh.indices.iter().all(|index| (*index as usize) < mesh.vertices.len()), "{name}");
        }

        assert_eq!(file.animations.len(), animations.len(), "{name}");
        for (animation, (duration, tracks)) in file.animations.iter().zip(animations) {
            assert!((animation.duration - duration).abs() < 1e-3, "{name}: {}", animation.duration);
            assert_eq!(animation.track_groups[0].transform_tracks.len(), *tracks, "{name}");
        }

        for texture in &file.textures {
            let rgba = texture.rgba.as_ref().unwrap_or_else(|| panic!("{name}: {} did not decode", texture.name));
            assert_eq!(rgba.len(), (texture.width * texture.height * 4) as usize, "{name}");
        }
    }
}

#[test]
#[ignore = "needs the official GRFs"]
fn guild_flag_draws_banner_then_emblem() {
    let files = official_files();
    let file = GrannyFile::from_bytes(&files["data\\model\\3dmob\\guildflag90_1.gr2"]).unwrap();

    // Mesh order of Models[0].MeshBindings; the emblem plane is drawn only
    // with a guild emblem.
    let names: Vec<&str> = file.models[0]
        .mesh_bindings
        .iter()
        .map(|mesh| file.meshes[*mesh].name.as_str())
        .collect();
    assert_eq!(names, ["Object08", "Plane01"]);
    assert!(file.meshes.iter().all(|mesh| !mesh.is_rigid()));
}

/// Truncations and bit flips of the official files: errors are fine, panics
/// are not.
#[test]
#[ignore = "needs the official GRFs"]
fn mutated_official_files_never_panic() {
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut random = move || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (state >> 33) as usize
    };

    for bytes in official_files().values() {
        for step in 0..64 {
            let _ = GrannyFile::from_bytes(&bytes[..bytes.len() * step / 64]);
        }
        for _ in 0..64 {
            let mut mutated = bytes.clone();
            for _ in 0..1 + random() % 8 {
                let bit = random() % (mutated.len() * 8);
                mutated[bit / 8] ^= 1 << (bit % 8);
            }
            let _ = GrannyFile::from_bytes(&mutated);
        }
    }
}

/// Skinned vertices from the reference model of the DLL arithmetic
/// (scratchpad `anim_ref.py`, x87 deformer): file, model clock (`None` =
/// no control), loop count, mesh, vertex and position.
const SKINNED: &[(&str, Option<f32>, i32, &str, usize, [f32; 3])] = &[
    ("empelium90_0.gr2", Some(0.5), 0, "Cylinder13", 0, [-0.7066828, -2.2435226, -0.24704102]),
    ("empelium90_0.gr2", Some(0.5), 0, "Cylinder13", 158, [-5.4203663, -3.0015554, 6.261967]),
    ("empelium90_0.gr2", Some(23.7), 0, "Cylinder13", 0, [-1.4881352, 1.7974335, -0.24425869]),
    ("empelium90_0.gr2", Some(23.7), 0, "Cylinder13", 79, [2.6232688, 0.2135785, 0.06328541]),
    ("treasurebox_2.gr2", Some(1.0), 1, "Object02", 108, [-2.1175237, 4.498343, -0.7911129]),
    ("8_attack.gr2", Some(0.7), 1, "Bip01 L UpperArm01", 39, [3.485226, -0.5764112, 22.092007]),
    ("8_attack.gr2", Some(0.7), 1, "Bip01 L UpperArm02", 20, [-1.6536283, 5.7050896, 21.972855]),
    ("kguardian90_7.gr2", Some(5.3), 0, "Mesh04", 66, [2.0940623, -1.280118, 9.728816]),
    ("kguardian90_7.gr2", Some(5.3), 0, "HEAD", 173, [-1.0993447, 1.4326944, 23.818325]),
    ("kguardian90_7.gr2", Some(5.3), 0, "Object03", 24, [6.987859, -2.5106888, 17.272564]),
    ("guildflag90_1.gr2", None, 1, "Object08", 144, [6.310569, -2.737425, 29.23301]),
    ("guildflag90_1.gr2", None, 1, "Plane01", 7, [6.3867435, -3.6220808, 20.557564]),
];

fn skin(file: &GrannyFile, clock: Option<f32>, loop_count: i32, mesh_name: &str) -> Vec<DeformedVertex> {
    let model = &file.models[0];
    let skeleton = &file.skeletons[model.skeleton.unwrap()];
    let animation = &file.animations[0];
    let binding = AnimationBinding::new(animation, &model.name, skeleton).unwrap();
    let control = clock.map(|clock| {
        let mut control = MotionControl::new(animation.duration, 0.0, loop_count);
        control.set_clock(clock);
        control
    });
    let controls: Vec<_> = control.iter().map(|control| (animation, &binding, control)).collect();
    let composites = composite_pose(skeleton, &local_pose(skeleton, &controls));

    let mesh = model
        .mesh_bindings
        .iter()
        .map(|index| &file.meshes[*index])
        .find(|mesh| mesh.name == mesh_name)
        .unwrap();
    let to_bone_indices: Vec<usize> = mesh
        .bone_bindings
        .iter()
        .map(|name| find_bone(skeleton, name).unwrap_or(0))
        .collect();
    let mut vertices = Vec::new();
    deform(&mesh.vertices, &to_bone_indices, &composites, &mut vertices);
    vertices
}

#[test]
#[ignore = "needs the official GRFs"]
fn skinned_vertices_match_the_reference_model() {
    let files = official_files();
    for (name, clock, loop_count, mesh, vertex, expected) in SKINNED {
        let path = files
            .keys()
            .find(|path| path.ends_with(&format!("\\{name}")))
            .unwrap_or_else(|| panic!("{name} is missing"));
        let file = GrannyFile::from_bytes(&files[path]).unwrap();
        let position = skin(&file, *clock, *loop_count, mesh)[*vertex].position;
        for axis in 0..3 {
            assert!(
                (position[axis] - expected[axis]).abs() < 1e-4,
                "{name} {clock:?} {mesh} {vertex}: {position:?} != {expected:?}"
            );
        }
    }
}

#[test]
#[ignore = "needs the official GRFs"]
fn looping_stand_motion_changes_over_time_and_play_once_clamps() {
    let files = official_files();
    let file = GrannyFile::from_bytes(&files["data\\model\\3dmob\\empelium90_0.gr2"]).unwrap();
    let at = |clock, loop_count| skin(&file, Some(clock), loop_count, "Cylinder13")[0].position;

    assert_ne!(at(0.5, 0), at(1.0, 0));
    // Looping wraps at the duration, playing once holds the last frame.
    let duration = file.animations[0].duration;
    let wrapped = at(duration + 0.5, 0);
    assert!((0..3).all(|axis| (wrapped[axis] - at(0.5, 0)[axis]).abs() < 1e-3));
    assert_eq!(at(duration + 3.0, 1), at(duration, 1));

    let mut control = MotionControl::new(duration, 0.0, 1);
    control.set_clock(duration + 1.0);
    assert!(control.duration_left() <= 0.0);
    assert_eq!(MotionControl::new(duration, 0.0, 0).duration_left(), f32::INFINITY);
}