use super::*;

/// Builds an uncompressed one-section file: a root with a file name and one
/// skeleton with one bone.
struct Builder {
    data: Vec<u8>,
    fixups: Vec<(u32, u32)>,
}

impl Builder {
    fn alloc(&mut self, size: usize) -> u32 {
        let offset = self.data.len() as u32;
        self.data.resize(self.data.len() + size, 0);
        offset
    }

    fn put(&mut self, at: u32, value: u32) {
        self.data[at as usize..at as usize + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn point(&mut self, at: u32, to: u32) {
        self.fixups.push((at, to));
    }

    fn string(&mut self, text: &str) -> u32 {
        let offset = self.alloc(text.len() + 1);
        self.data[offset as usize..offset as usize + text.len()].copy_from_slice(text.as_bytes());
        offset
    }

    /// A type: (kind, name, referenced type, width) per member.
    fn type_of(&mut self, members: &[(u32, &str, Option<u32>, u32)]) -> u32 {
        let names: Vec<u32> = members.iter().map(|member| self.string(member.1)).collect();
        let offset = self.alloc((members.len() + 1) * 32);
        for (index, (member, name)) in members.iter().zip(names).enumerate() {
            let at = offset + index as u32 * 32;
            self.put(at, member.0);
            self.point(at + 4, name);
            if let Some(reference) = member.2 {
                self.point(at + 8, reference);
            }
            self.put(at + 12, member.3);
        }
        offset
    }

    fn file(&self, root_type: u32, root: u32) -> Vec<u8> {
        let mut file = vec![0u8; 32 + 56 + 44];
        file[..16].copy_from_slice(&MAGIC);
        let header = |file: &mut Vec<u8>, at: usize, value: u32| file[at..at + 4].copy_from_slice(&value.to_le_bytes());
        header(&mut file, 32, FILE_FORMAT_VERSION);
        header(&mut file, 44, 56);
        header(&mut file, 48, 1);
        header(&mut file, 56, root_type);
        header(&mut file, 64, root);

        let data_offset = file.len() as u32;
        file.extend_from_slice(&self.data);
        let fixup_offset = file.len() as u32;
        for (from, to) in &self.fixups {
            for value in [*from, 0, *to] {
                file.extend_from_slice(&value.to_le_bytes());
            }
        }

        let section = 88;
        for (index, value) in [0, data_offset, self.data.len() as u32, self.data.len() as u32, 4, 0, 0, fixup_offset, self.fixups.len() as u32]
            .into_iter()
            .enumerate()
        {
            header(&mut file, section + index * 4, value);
        }
        file
    }
}

fn synthetic_file() -> Vec<u8> {
    let mut builder = Builder {
        data: Vec::new(),
        fixups: Vec::new(),
    };
    let bone_type = builder.type_of(&[
        (kind::STRING, "Name", None, 0),
        (kind::INT32, "ParentIndex", None, 0),
        (kind::TRANSFORM, "Transform", None, 0),
        (kind::REAL32, "InverseWorldTransform", None, 16),
    ]);
    let skeleton_type = builder.type_of(&[(kind::STRING, "Name", None, 0), (kind::REFERENCE_TO_ARRAY, "Bones", Some(bone_type), 0)]);
    let root_type = builder.type_of(&[
        (kind::STRING, "FromFileName", None, 0),
        (kind::ARRAY_OF_REFERENCES, "Skeletons", Some(skeleton_type), 0),
    ]);

    let bone = builder.alloc(4 + 4 + 68 + 64);
    let bone_name = builder.string("Bip01");
    builder.point(bone, bone_name);
    builder.put(bone + 4, u32::MAX);
    builder.put(bone + 8, 1);
    builder.put(bone + 12, 2.5f32.to_bits());
    builder.put(bone + 24, 1.0f32.to_bits());

    let skeleton = builder.alloc(4 + 8);
    let skeleton_name = builder.string("skeleton");
    builder.point(skeleton, skeleton_name);
    builder.put(skeleton + 4, 1);
    builder.point(skeleton + 8, bone);

    let skeletons = builder.alloc(4);
    builder.point(skeletons, skeleton);

    let root = builder.alloc(4 + 8);
    let file_name = builder.string("flag.max");
    builder.point(root, file_name);
    builder.put(root + 4, 1);
    builder.point(root + 8, skeletons);

    builder.file(root_type, root)
}

#[test]
fn synthetic_file_parses() {
    let file = GrannyFile::from_bytes(&synthetic_file()).unwrap();

    assert_eq!(file.from_file_name, "flag.max");
    assert_eq!(file.counts.skeletons, 1);
    let bone = &file.skeletons[0].bones[0];
    assert_eq!((bone.name.as_str(), bone.parent_index), ("Bip01", -1));
    assert_eq!(bone.local_transform.flags, 1);
    assert_eq!(bone.local_transform.position[0], 2.5);
    assert_eq!(bone.local_transform.orientation, [1.0, 0.0, 0.0, 0.0]);
}

#[test]
fn every_truncation_fails_cleanly() {
    let bytes = synthetic_file();
    for length in 0..bytes.len() {
        assert!(GrannyFile::from_bytes(&bytes[..length]).is_err(), "length {length} parsed");
    }
}

/// Small LCG so the mutations are reproducible without a crate.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as u32
    }
}

/// Flips a few bits at a time; any result but a panic is fine.
fn mutate_without_panic(bytes: &[u8], iterations: usize, seed: u64) {
    let mut random = Lcg(seed);
    for _ in 0..iterations {
        let mut mutated = bytes.to_vec();
        for _ in 0..1 + random.next() % 4 {
            let bit = random.next() as usize % (mutated.len() * 8);
            mutated[bit / 8] ^= 1 << (bit % 8);
        }
        let _ = GrannyFile::from_bytes(&mutated);
    }
}

#[test]
fn bit_flips_never_panic() {
    mutate_without_panic(&synthetic_file(), 20_000, 1);
}

#[test]
fn recursive_inline_type_fails() {
    let mut builder = Builder {
        data: Vec::new(),
        fixups: Vec::new(),
    };
    let name = builder.string("Loop");
    let root_type = builder.alloc(64);
    builder.put(root_type, kind::INLINE);
    builder.point(root_type + 4, name);
    builder.point(root_type + 8, root_type);
    let root = builder.alloc(4);
    let bytes = builder.file(root_type, root);

    assert!(GrannyFile::from_bytes(&bytes).is_err());
}

#[test]
fn oodle_and_bink_reject_garbage_without_panic() {
    let mut random = Lcg(7);
    for length in [0usize, 1, 0x27, 0x28, 0x40, 0x200, 0x1000] {
        let data: Vec<u8> = (0..length).map(|_| random.next() as u8).collect();
        let half = length as u32 / 2;
        let _ = oodle::decompress(&data, [half / 2, half, 4096]);
        let _ = bink::decode(&data, 64, 32, true);
        let _ = bink::decode(&data, 8, 8, false);
    }
}

#[test]
fn diffuse_texture_follows_the_usage_table() {
    let material = |name: &str, maps: Vec<(&str, usize)>, texture: Option<usize>| GrannyMaterial {
        name: name.to_owned(),
        maps: maps
            .into_iter()
            .map(|(usage, material)| GrannyMaterialMap {
                usage: usage.to_owned(),
                material: Some(material),
            })
            .collect(),
        texture,
    };
    let file = GrannyFile {
        from_file_name: String::new(),
        art_tool_info: None,
        counts: GrannyCounts::default(),
        textures: Vec::new(),
        materials: vec![
            material("multi", vec![("Bump", 2), ("diffuse color", 1)], None),
            material("diffuse", Vec::new(), Some(4)),
            material("bump", Vec::new(), Some(5)),
        ],
        skeletons: Vec::new(),
        meshes: Vec::new(),
        models: Vec::new(),
        animations: Vec::new(),
    };

    assert_eq!(file.material_texture_by_type(0, DIFFUSE_TEXTURE_TYPE), Some(4));
    assert_eq!(file.material_texture_by_type(0, 6), Some(5));
    assert_eq!(file.material_texture_by_type(1, DIFFUSE_TEXTURE_TYPE), None);
    assert_eq!(file.material_texture_by_type(9, DIFFUSE_TEXTURE_TYPE), None);
}
