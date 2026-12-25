//! Reader for the Granny 2.1 model files (`.gr2`, file format 6) used by the
//! 2022 kRO client for guild flags, guardians, the emperium and the treasure
//! chest. Written from the static disassembly of granny2.dll 2.1.0.5 and the
//! official files: sections (optionally "Oodle0" compressed), pointer fixups
//! and the self-describing type tree, read by member name.

mod bink;
mod oodle;
pub mod pose;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;

/// File magic of little-endian, 32-bit Granny 2.1 files.
const MAGIC: [u8; 16] = [
    0xB8, 0x67, 0xB0, 0xCA, 0xF8, 0x6D, 0xB1, 0x0F, 0x84, 0x72, 0x8C, 0x7E, 0x5E, 0x19, 0x00, 0x1E,
];
const FILE_FORMAT_VERSION: u32 = 6;
const MAXIMUM_SECTION_COUNT: u32 = 32;
const MAXIMUM_SECTION_SIZE: u32 = 64 << 20;
const MAXIMUM_MEMBER_COUNT: usize = 256;
const MAXIMUM_TYPE_DEPTH: usize = 32;
const MAXIMUM_MATERIAL_DEPTH: usize = 16;

/// Material usage type of the diffuse texture (`GrannyGetMaterialTextureByType`
/// argument 2 at `0xA00EA6`).
pub const DIFFUSE_TEXTURE_TYPE: u32 = 2;

/// Map usage names and their texture types (`0x1002A0D0`).
const MATERIAL_USAGES: [(u32, &str); 20] = [
    (2, "color"),
    (3, "specularRollOff"),
    (6, "normalCamera"),
    (1, "Ambient Color"),
    (2, "Diffuse Color"),
    (3, "Specular Color"),
    (4, "Self-Illumination"),
    (5, "Opacity"),
    (6, "Bump"),
    (7, "Reflection"),
    (8, "Refraction"),
    (9, "Displacement"),
    (1, "BaseColor"),
    (2, "BaseColor"),
    (3, "Specularity"),
    (4, "Luminosity"),
    (5, "Transparency"),
    (6, "Bump"),
    (7, "ReflectionImage"),
    (8, "RefractionImage"),
];

/// Granny texture encodings.
pub const BINK_TEXTURE_ENCODING: u32 = 3;
pub const RAW_TEXTURE_ENCODING: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrannyError {
    message: &'static str,
}

impl GrannyError {
    fn new(message: &'static str) -> Self {
        Self { message }
    }
}

impl fmt::Display for GrannyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.message)
    }
}

impl std::error::Error for GrannyError {}

fn error(message: &'static str) -> GrannyError {
    GrannyError::new(message)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Address {
    section: u32,
    offset: u32,
}

impl Address {
    fn add(self, offset: usize) -> Result<Self, GrannyError> {
        let offset = u32::try_from(offset)
            .ok()
            .and_then(|offset| self.offset.checked_add(offset))
            .ok_or(error("address overflow"))?;
        Ok(Self {
            section: self.section,
            offset,
        })
    }
}

/// Member kinds of the Granny type tree.
mod kind {
    pub const END: u32 = 0;
    pub const INLINE: u32 = 1;
    pub const REFERENCE: u32 = 2;
    pub const REFERENCE_TO_ARRAY: u32 = 3;
    pub const ARRAY_OF_REFERENCES: u32 = 4;
    pub const VARIANT_REFERENCE: u32 = 5;
    pub const REFERENCE_TO_VARIANT_ARRAY: u32 = 7;
    pub const STRING: u32 = 8;
    pub const TRANSFORM: u32 = 9;
    pub const REAL32: u32 = 10;
    pub const INT8: u32 = 11;
    pub const NORMAL_UINT8: u32 = 14;
    pub const INT16: u32 = 15;
    pub const NORMAL_UINT16: u32 = 18;
    pub const INT32: u32 = 19;
    pub const UINT32: u32 = 20;
}

#[derive(Debug, Clone)]
struct Member {
    kind: u32,
    name: String,
    reference: Option<Address>,
    width: usize,
}

#[derive(Debug, Clone, Copy)]
struct Object {
    type_address: Address,
    address: Address,
}

struct Field {
    member: Member,
    address: Address,
}

/// Decompressed sections plus their pointer fixups.
struct Sections {
    data: Vec<Vec<u8>>,
    pointers: HashMap<Address, Address>,
    /// Memoized type sizes so that hostile type trees stay linear.
    type_sizes: RefCell<HashMap<Address, usize>>,
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, GrannyError> {
    bytes
        .get(offset..offset.saturating_add(4))
        .map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
        .ok_or(error("file truncated"))
}

impl Sections {
    fn load(bytes: &[u8]) -> Result<(Self, Address, Address), GrannyError> {
        if bytes.get(..16) != Some(&MAGIC[..]) {
            return Err(error("not a little-endian 32-bit Granny file"));
        }
        if read_u32(bytes, 32)? != FILE_FORMAT_VERSION {
            return Err(error("unsupported Granny file format version"));
        }

        let section_offset = read_u32(bytes, 44)? as usize;
        let section_count = read_u32(bytes, 48)?;
        if section_count == 0 || section_count > MAXIMUM_SECTION_COUNT {
            return Err(error("section count out of range"));
        }
        let root_type = Address {
            section: read_u32(bytes, 52)?,
            offset: read_u32(bytes, 56)?,
        };
        let root_object = Address {
            section: read_u32(bytes, 60)?,
            offset: read_u32(bytes, 64)?,
        };

        let mut data = Vec::with_capacity(section_count as usize);
        let mut headers = Vec::with_capacity(section_count as usize);
        let mut total_size = 0u32;
        for index in 0..section_count as usize {
            let header = 32usize.saturating_add(section_offset).saturating_add(index * 44);
            let field = |number: usize| read_u32(bytes, header + number * 4);
            let (compression, data_offset, data_size, expanded_size) = (field(0)?, field(1)? as usize, field(2)? as usize, field(3)?);
            let (stop0, stop1) = (field(5)?, field(6)?);
            headers.push((field(7)? as usize, field(8)? as usize));

            total_size = total_size.saturating_add(expanded_size);
            if total_size > MAXIMUM_SECTION_SIZE {
                return Err(error("sections too large"));
            }
            let source = bytes
                .get(data_offset..data_offset.saturating_add(data_size))
                .ok_or(error("section data out of bounds"))?;

            let section = match compression {
                _ if expanded_size == 0 => Vec::new(),
                0 => {
                    if data_size > expanded_size as usize {
                        return Err(error("section data larger than its expanded size"));
                    }
                    let mut section = source.to_vec();
                    section.resize(expanded_size as usize, 0);
                    section
                }
                1 => oodle::decompress(source, [stop0, stop1, expanded_size])?,
                _ => return Err(error("unsupported section compression")),
            };
            data.push(section);
        }

        let mut pointers = HashMap::new();
        for (section, (fixup_offset, fixup_count)) in headers.into_iter().enumerate() {
            let table = bytes
                .get(fixup_offset..fixup_offset.saturating_add(fixup_count.saturating_mul(12)))
                .ok_or(error("pointer fixups out of bounds"))?;
            for fixup in table.chunks_exact(12) {
                let from = read_u32(fixup, 0)?;
                let target = Address {
                    section: read_u32(fixup, 4)?,
                    offset: read_u32(fixup, 8)?,
                };
                let target_size = data.get(target.section as usize).ok_or(error("pointer fixup to a missing section"))?.len();
                if (from as usize).saturating_add(4) > data[section].len() || target.offset as usize > target_size {
                    return Err(error("pointer fixup out of bounds"));
                }
                pointers.insert(
                    Address {
                        section: section as u32,
                        offset: from,
                    },
                    target,
                );
            }
        }

        let sections = Self {
            data,
            pointers,
            type_sizes: RefCell::default(),
        };
        Ok((sections, root_type, root_object))
    }

    fn bytes(&self, address: Address, length: usize) -> Result<&[u8], GrannyError> {
        let start = address.offset as usize;
        self.data
            .get(address.section as usize)
            .and_then(|section| section.get(start..start.checked_add(length)?))
            .ok_or(error("read out of section bounds"))
    }

    fn u32(&self, address: Address) -> Result<u32, GrannyError> {
        read_u32(self.bytes(address, 4)?, 0)
    }

    fn f32(&self, address: Address) -> Result<f32, GrannyError> {
        self.u32(address).map(f32::from_bits)
    }

    fn pointer(&self, address: Address) -> Option<Address> {
        self.pointers.get(&address).copied()
    }

    fn c_string(&self, address: Address) -> Result<String, GrannyError> {
        let section = self.data.get(address.section as usize).ok_or(error("string out of bounds"))?;
        let tail = section.get(address.offset as usize..).ok_or(error("string out of bounds"))?;
        let end = tail.iter().position(|byte| *byte == 0).ok_or(error("unterminated string"))?;
        // Latin-1 like the exe's byte strings.
        Ok(tail[..end].iter().map(|byte| *byte as char).collect())
    }

    fn members(&self, type_address: Address) -> Result<Vec<Member>, GrannyError> {
        let mut members = Vec::new();
        for index in 0..MAXIMUM_MEMBER_COUNT {
            let address = type_address.add(index * 32)?;
            let kind = self.u32(address)?;
            if kind == kind::END {
                return Ok(members);
            }
            let name = match self.pointer(address.add(4)?) {
                Some(name) => self.c_string(name)?,
                None => String::new(),
            };
            let width = self.u32(address.add(12)?)? as i32;
            members.push(Member {
                kind,
                name,
                reference: self.pointer(address.add(8)?),
                width: width.max(1) as usize,
            });
        }
        Err(error("type has too many members"))
    }

    fn member_size(&self, member: &Member, depth: usize) -> Result<usize, GrannyError> {
        let size = match member.kind {
            kind::INLINE => self.type_size(member.reference.ok_or(error("inline member without a type"))?, depth + 1)?,
            kind::REFERENCE | kind::STRING | kind::REAL32 | kind::INT32 | kind::UINT32 => 4,
            kind::REFERENCE_TO_ARRAY | kind::ARRAY_OF_REFERENCES | kind::VARIANT_REFERENCE => 8,
            kind::REFERENCE_TO_VARIANT_ARRAY => 12,
            kind::TRANSFORM => 68,
            kind::INT8..=kind::NORMAL_UINT8 => 1,
            kind::INT16..=kind::NORMAL_UINT16 => 2,
            _ => return Err(error("unknown member kind")),
        };
        size.checked_mul(member.width).ok_or(error("member too large"))
    }

    fn type_size(&self, type_address: Address, depth: usize) -> Result<usize, GrannyError> {
        if depth > MAXIMUM_TYPE_DEPTH {
            return Err(error("type tree too deep"));
        }
        if let Some(size) = self.type_sizes.borrow().get(&type_address) {
            return Ok(*size);
        }
        let size = self
            .members(type_address)?
            .iter()
            .try_fold(0usize, |size, member| Ok(size.saturating_add(self.member_size(member, depth)?)))?;
        self.type_sizes.borrow_mut().insert(type_address, size);
        Ok(size)
    }

    fn field(&self, object: Object, name: &str) -> Result<Option<Field>, GrannyError> {
        let mut offset = 0;
        for member in self.members(object.type_address)? {
            if member.name == name {
                let address = object.address.add(offset)?;
                return Ok(Some(Field { member, address }));
            }
            offset += self.member_size(&member, 0)?;
        }
        Ok(None)
    }

    fn field_of_kind(&self, object: Object, name: &str, expected: &[u32]) -> Result<Option<Field>, GrannyError> {
        match self.field(object, name)? {
            Some(field) if !expected.contains(&field.member.kind) => Err(error("member has an unexpected kind")),
            field => Ok(field),
        }
    }

    fn string(&self, object: Object, name: &str) -> Result<String, GrannyError> {
        match self.field_of_kind(object, name, &[kind::STRING])? {
            Some(field) => match self.pointer(field.address) {
                Some(address) => self.c_string(address),
                None => Ok(String::new()),
            },
            None => Ok(String::new()),
        }
    }

    fn integer(&self, object: Object, name: &str) -> Result<i32, GrannyError> {
        match self.field_of_kind(object, name, &[kind::INT32, kind::UINT32])? {
            Some(field) => Ok(self.u32(field.address)? as i32),
            None => Ok(0),
        }
    }

    fn integers<const N: usize>(&self, object: Object, name: &str) -> Result<[i32; N], GrannyError> {
        let mut values = [0; N];
        if let Some(field) = self.field_of_kind(object, name, &[kind::INT32, kind::UINT32])? {
            for (index, value) in values.iter_mut().enumerate().take(field.member.width) {
                *value = self.u32(field.address.add(index * 4)?)? as i32;
            }
        }
        Ok(values)
    }

    fn real(&self, object: Object, name: &str) -> Result<f32, GrannyError> {
        match self.field_of_kind(object, name, &[kind::REAL32])? {
            Some(field) => self.f32(field.address),
            None => Ok(0.0),
        }
    }

    fn reals<const N: usize>(&self, object: Object, name: &str) -> Result<[f32; N], GrannyError> {
        let mut values = [0.0; N];
        if let Some(field) = self.field_of_kind(object, name, &[kind::REAL32])? {
            for (index, value) in values.iter_mut().enumerate().take(field.member.width) {
                *value = self.f32(field.address.add(index * 4)?)?;
            }
        }
        Ok(values)
    }

    fn transform(&self, object: Object, name: &str) -> Result<GrannyTransform, GrannyError> {
        match self.field_of_kind(object, name, &[kind::TRANSFORM])? {
            Some(field) => {
                let real = |index: usize| self.f32(field.address.add(4 + index * 4)?);
                Ok(GrannyTransform {
                    flags: self.u32(field.address)?,
                    position: [real(0)?, real(1)?, real(2)?],
                    orientation: [real(3)?, real(4)?, real(5)?, real(6)?],
                    scale_shear: [
                        real(7)?,
                        real(8)?,
                        real(9)?,
                        real(10)?,
                        real(11)?,
                        real(12)?,
                        real(13)?,
                        real(14)?,
                        real(15)?,
                    ],
                })
            }
            None => Ok(GrannyTransform::IDENTITY),
        }
    }

    fn inline(&self, object: Object, name: &str) -> Result<Option<Object>, GrannyError> {
        self.field_of_kind(object, name, &[kind::INLINE])?
            .map(|field| {
                Ok(Object {
                    type_address: field.member.reference.ok_or(error("inline member without a type"))?,
                    address: field.address,
                })
            })
            .transpose()
    }

    fn reference(&self, object: Object, name: &str) -> Result<Option<Object>, GrannyError> {
        let Some(field) = self.field_of_kind(object, name, &[kind::REFERENCE])? else {
            return Ok(None);
        };
        let type_address = field.member.reference.ok_or(error("reference without a type"))?;
        Ok(self.pointer(field.address).map(|address| Object { type_address, address }))
    }

    fn count(&self, address: Address) -> Result<usize, GrannyError> {
        usize::try_from(self.u32(address)? as i32).map_err(|_| error("negative array count"))
    }

    /// `ReferenceToArray`: element type, count and the element bytes.
    fn array_data(&self, object: Object, name: &str) -> Result<Option<(Address, usize, usize, Address)>, GrannyError> {
        let Some(field) = self.field_of_kind(object, name, &[kind::REFERENCE_TO_ARRAY])? else {
            return Ok(None);
        };
        let count = self.count(field.address)?;
        let type_address = field.member.reference.ok_or(error("array without a type"))?;
        let Some(data) = self.pointer(field.address.add(4)?) else {
            return match count {
                0 => Ok(None),
                _ => Err(error("array data is missing")),
            };
        };
        let stride = self.type_size(type_address, 0)?;
        if stride == 0 && count > 0 {
            return Err(error("array of empty elements"));
        }
        // Validates the whole array before anything is allocated for it.
        self.bytes(data, count.checked_mul(stride).ok_or(error("array too large"))?)?;
        Ok(Some((type_address, count, stride, data)))
    }

    fn array(&self, object: Object, name: &str) -> Result<Vec<Object>, GrannyError> {
        match self.array_data(object, name)? {
            Some((type_address, count, stride, data)) => (0..count)
                .map(|index| {
                    Ok(Object {
                        type_address,
                        address: data.add(index * stride)?,
                    })
                })
                .collect(),
            None => Ok(Vec::new()),
        }
    }

    /// `ReferenceToArray` of a single primitive member: its kind and bytes.
    fn primitive_array(&self, object: Object, name: &str) -> Result<(u32, &[u8]), GrannyError> {
        let Some((type_address, count, stride, data)) = self.array_data(object, name)? else {
            return Ok((kind::END, &[]));
        };
        let members = self.members(type_address)?;
        let [member] = members.as_slice() else {
            return Err(error("array is not an array of primitives"));
        };
        if self.member_size(member, 0)? != stride {
            return Err(error("array is not an array of primitives"));
        }
        Ok((member.kind, self.bytes(data, count * stride)?))
    }

    fn reals_array(&self, object: Object, name: &str) -> Result<Vec<f32>, GrannyError> {
        match self.primitive_array(object, name)? {
            (kind::END, _) => Ok(Vec::new()),
            (kind::REAL32, bytes) => Ok(bytes
                .chunks_exact(4)
                .map(|bytes| f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
                .collect()),
            _ => Err(error("array of reals has an unexpected kind")),
        }
    }

    fn indices_array(&self, object: Object, name: &str) -> Result<Vec<u32>, GrannyError> {
        match self.primitive_array(object, name)? {
            (kind::END, _) => Ok(Vec::new()),
            (kind::INT32 | kind::UINT32, bytes) => Ok(bytes
                .chunks_exact(4)
                .map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
                .collect()),
            (kind::INT16..=kind::NORMAL_UINT16, bytes) => Ok(bytes
                .chunks_exact(2)
                .map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]) as u32)
                .collect()),
            _ => Err(error("array of indices has an unexpected kind")),
        }
    }

    /// `ArrayOfReferences`: element addresses (`None` for null entries).
    fn references(&self, object: Object, name: &str) -> Result<Vec<Option<Object>>, GrannyError> {
        let Some(field) = self.field_of_kind(object, name, &[kind::ARRAY_OF_REFERENCES])? else {
            return Ok(Vec::new());
        };
        let count = self.count(field.address)?;
        let type_address = field.member.reference.ok_or(error("array without a type"))?;
        let Some(data) = self.pointer(field.address.add(4)?) else {
            return match count {
                0 => Ok(Vec::new()),
                _ => Err(error("array data is missing")),
            };
        };
        self.bytes(data, count.checked_mul(4).ok_or(error("array too large"))?)?;
        (0..count)
            .map(|index| {
                Ok(self
                    .pointer(data.add(index * 4)?)
                    .map(|address| Object { type_address, address }))
            })
            .collect()
    }

    /// `ReferenceToVariantArray`: element type, count, stride and data.
    fn variant_array(&self, object: Object, name: &str) -> Result<Option<(Address, usize, usize, Address)>, GrannyError> {
        let Some(field) = self.field_of_kind(object, name, &[kind::REFERENCE_TO_VARIANT_ARRAY])? else {
            return Ok(None);
        };
        let count = self.count(field.address.add(4)?)?;
        let (Some(type_address), Some(data)) = (self.pointer(field.address), self.pointer(field.address.add(8)?)) else {
            return match count {
                0 => Ok(None),
                _ => Err(error("variant array data is missing")),
            };
        };
        let stride = self.type_size(type_address, 0)?;
        self.bytes(data, count.checked_mul(stride).ok_or(error("array too large"))?)?;
        Ok(Some((type_address, count, stride, data)))
    }
}

/// `granny_transform`: flags (1 position, 2 orientation, 4 scale/shear),
/// position, orientation quaternion (x, y, z, w) and a row-major 3x3
/// scale/shear matrix.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GrannyTransform {
    pub flags: u32,
    pub position: [f32; 3],
    pub orientation: [f32; 4],
    pub scale_shear: [f32; 9],
}

impl GrannyTransform {
    pub const IDENTITY: Self = Self {
        flags: 0,
        position: [0.0; 3],
        orientation: [0.0, 0.0, 0.0, 1.0],
        scale_shear: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    };
}

#[derive(Debug, Clone, PartialEq)]
pub struct GrannyArtToolInfo {
    pub name: String,
    pub units_per_meter: f32,
    pub origin: [f32; 3],
    pub right_vector: [f32; 3],
    pub up_vector: [f32; 3],
    pub back_vector: [f32; 3],
}

#[derive(Debug, Clone)]
pub struct GrannyTexture {
    pub name: String,
    pub texture_type: i32,
    pub width: u32,
    pub height: u32,
    pub encoding: u32,
    pub has_alpha: bool,
    pub image_count: usize,
    /// Image 0, MIP level 0 as RGBA8888 (`GrannyCopyTextureImage` at
    /// `0xA01177`); `None` when the encoding is not supported.
    pub rgba: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub struct GrannyMaterialMap {
    pub usage: String,
    pub material: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct GrannyMaterial {
    pub name: String,
    pub maps: Vec<GrannyMaterialMap>,
    pub texture: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct GrannyBone {
    pub name: String,
    pub parent_index: i32,
    pub local_transform: GrannyTransform,
    /// Row-major 4x4 inverse of the rest world transform (row vectors).
    pub inverse_world_transform: [f32; 16],
}

#[derive(Debug, Clone)]
pub struct GrannySkeleton {
    pub name: String,
    pub bones: Vec<GrannyBone>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GrannyVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub texture_coordinates: [f32; 2],
    pub bone_indices: [u8; 4],
    pub bone_weights: [u8; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrannyTriangleGroup {
    pub material_index: i32,
    pub first_triangle: i32,
    pub triangle_count: i32,
}

#[derive(Debug, Clone)]
pub struct GrannyMesh {
    pub name: String,
    pub vertices: Vec<GrannyVertex>,
    pub indices: Vec<u32>,
    pub triangle_groups: Vec<GrannyTriangleGroup>,
    pub material_bindings: Vec<Option<usize>>,
    pub bone_bindings: Vec<String>,
}

impl GrannyMesh {
    /// `GrannyMeshIsRigid` (granny2 `0x1001A240`): exactly one bone binding.
    pub fn is_rigid(&self) -> bool {
        self.bone_bindings.len() == 1
    }
}

#[derive(Debug, Clone)]
pub struct GrannyModel {
    pub name: String,
    pub skeleton: Option<usize>,
    pub initial_placement: GrannyTransform,
    pub mesh_bindings: Vec<usize>,
}

/// Old style (Granny 2.1) B-spline curve.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GrannyCurve {
    pub degree: i32,
    pub knots: Vec<f32>,
    pub controls: Vec<f32>,
}

#[derive(Debug, Clone)]
pub struct GrannyTransformTrack {
    pub name: String,
    pub position_curve: GrannyCurve,
    pub orientation_curve: GrannyCurve,
    pub scale_shear_curve: GrannyCurve,
}

#[derive(Debug, Clone)]
pub struct GrannyTrackGroup {
    pub name: String,
    pub transform_tracks: Vec<GrannyTransformTrack>,
    pub initial_placement: GrannyTransform,
    pub accumulation_flags: i32,
    pub loop_translation: [f32; 3],
}

#[derive(Debug, Clone)]
pub struct GrannyAnimation {
    pub name: String,
    pub duration: f32,
    pub time_step: f32,
    pub track_groups: Vec<GrannyTrackGroup>,
}

/// Array lengths of the file info (`granny_file_info`, `0x10031D48`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GrannyCounts {
    pub textures: usize,
    pub materials: usize,
    pub skeletons: usize,
    pub vertex_datas: usize,
    pub tri_topologies: usize,
    pub meshes: usize,
    pub models: usize,
    pub track_groups: usize,
    pub animations: usize,
}

#[derive(Debug, Clone)]
pub struct GrannyFile {
    pub from_file_name: String,
    pub art_tool_info: Option<GrannyArtToolInfo>,
    pub counts: GrannyCounts,
    pub textures: Vec<GrannyTexture>,
    pub materials: Vec<GrannyMaterial>,
    pub skeletons: Vec<GrannySkeleton>,
    pub meshes: Vec<GrannyMesh>,
    pub models: Vec<GrannyModel>,
    pub animations: Vec<GrannyAnimation>,
}

fn non_null(objects: Vec<Option<Object>>) -> Result<Vec<Object>, GrannyError> {
    objects
        .into_iter()
        .map(|object| object.ok_or(error("null entry in an object array")))
        .collect()
}

fn index_map(objects: &[Object]) -> HashMap<Address, usize> {
    objects.iter().enumerate().map(|(index, object)| (object.address, index)).collect()
}

fn read_texture(sections: &Sections, object: Object) -> Result<GrannyTexture, GrannyError> {
    let width = sections.integer(object, "Width")?;
    let height = sections.integer(object, "Height")?;
    let encoding = sections.integer(object, "Encoding")? as u32;
    let layout = sections.inline(object, "Layout")?;
    let bits_for_component = match layout {
        Some(layout) => sections.integers::<4>(layout, "BitsForComponent")?,
        None => [0; 4],
    };
    // GrannyTextureHasAlpha (granny2 0x10022ED0): alpha bits of the layout.
    let has_alpha = bits_for_component[3] != 0;
    let images = sections.array(object, "Images")?;
    let pixels = match images.first() {
        Some(image) => match sections.array(*image, "MIPLevels")?.first() {
            Some(level) => sections.primitive_array(*level, "Pixels")?.1,
            None => &[],
        },
        None => &[],
    };

    let (width, height) = (
        u32::try_from(width).map_err(|_| error("negative texture size"))?,
        u32::try_from(height).map_err(|_| error("negative texture size"))?,
    );
    // A texture that does not decode leaves its meshes undrawn instead of
    // failing the whole file.
    let rgba = match (encoding, layout) {
        (BINK_TEXTURE_ENCODING, _) => bink::decode(pixels, width, height, has_alpha).ok(),
        (RAW_TEXTURE_ENCODING, Some(layout)) => {
            let bytes_per_pixel = sections.integer(layout, "BytesPerPixel")?;
            let shifts = sections.integers::<4>(layout, "ShiftForComponent")?;
            raw_to_rgba(pixels, width, height, bytes_per_pixel, shifts, bits_for_component).ok()
        }
        _ => None,
    };

    Ok(GrannyTexture {
        name: sections.string(object, "FromFileName")?,
        texture_type: sections.integer(object, "TextureType")?,
        width,
        height,
        encoding,
        has_alpha,
        image_count: images.len(),
        rgba,
    })
}

/// Raw (encoding 1) pixels in a little-endian packed layout.
fn raw_to_rgba(pixels: &[u8], width: u32, height: u32, bytes_per_pixel: i32, shifts: [i32; 4], bits: [i32; 4]) -> Result<Vec<u8>, GrannyError> {
    let bytes_per_pixel = usize::try_from(bytes_per_pixel)
        .ok()
        .filter(|size| (1..=4).contains(size))
        .ok_or(error("raw texture pixel size out of range"))?;
    let pixel_count = (width as usize).checked_mul(height as usize).ok_or(error("texture too large"))?;
    let pixels = pixels
        .get(..pixel_count.checked_mul(bytes_per_pixel).ok_or(error("texture too large"))?)
        .ok_or(error("raw texture pixels out of bounds"))?;

    let component = |value: u32, index: usize| -> u8 {
        let (shift, bits) = (shifts[index].clamp(0, 31) as u32, bits[index].clamp(0, 8) as u32);
        match bits {
            0 => 0xFF,
            bits => {
                let maximum = (1u32 << bits) - 1;
                (((value >> shift) & maximum) * 255 / maximum) as u8
            }
        }
    };

    Ok(pixels
        .chunks_exact(bytes_per_pixel)
        .flat_map(|pixel| {
            let value = pixel.iter().rev().fold(0u32, |value, byte| (value << 8) | *byte as u32);
            [component(value, 0), component(value, 1), component(value, 2), component(value, 3)]
        })
        .collect())
}

fn read_vertices(sections: &Sections, vertex_data: Object) -> Result<Vec<GrannyVertex>, GrannyError> {
    let Some((type_address, count, stride, data)) = sections.variant_array(vertex_data, "Vertices")? else {
        return Ok(Vec::new());
    };

    // Offsets of the components the PNT332 conversion and the deformer use.
    let mut position = None;
    let mut normal = None;
    let mut texture_coordinates = None;
    let mut weights = None;
    let mut indices = None;
    let mut offset = 0;
    for member in sections.members(type_address)? {
        let slot = match member.name.as_str() {
            "Position" => Some((&mut position, kind::REAL32, 3)),
            "Normal" => Some((&mut normal, kind::REAL32, 3)),
            "TextureCoordinates0" => Some((&mut texture_coordinates, kind::REAL32, 2)),
            "BoneWeights" => Some((&mut weights, kind::NORMAL_UINT8, 4)),
            "BoneIndices" => Some((&mut indices, kind::NORMAL_UINT8, 4)),
            _ => None,
        };
        if let Some((slot, expected, maximum_width)) = slot {
            let byte_sized = expected == kind::NORMAL_UINT8 && (kind::INT8..=kind::NORMAL_UINT8).contains(&member.kind);
            if (member.kind != expected && !byte_sized) || member.width > maximum_width {
                return Err(error("unsupported vertex component"));
            }
            *slot = Some((offset, member.width));
        }
        offset += sections.member_size(&member, 0)?;
    }

    let bytes = sections.bytes(data, count * stride)?;
    let real = |vertex: &[u8], offset: usize| f32::from_le_bytes([vertex[offset], vertex[offset + 1], vertex[offset + 2], vertex[offset + 3]]);
    let reals = |vertex: &[u8], component: Option<(usize, usize)>, values: &mut [f32]| {
        if let Some((offset, width)) = component {
            for (index, value) in values.iter_mut().enumerate().take(width) {
                *value = real(vertex, offset + index * 4);
            }
        }
    };

    Ok(bytes
        .chunks_exact(stride.max(1))
        .take(count)
        .map(|vertex| {
            let mut result = GrannyVertex {
                position: [0.0; 3],
                normal: [0.0; 3],
                texture_coordinates: [0.0; 2],
                bone_indices: [0; 4],
                bone_weights: [255, 0, 0, 0],
            };
            reals(vertex, position, &mut result.position);
            reals(vertex, normal, &mut result.normal);
            reals(vertex, texture_coordinates, &mut result.texture_coordinates);
            if let Some((offset, width)) = weights {
                result.bone_weights = [0; 4];
                result.bone_weights[..width].copy_from_slice(&vertex[offset..offset + width]);
            }
            if let Some((offset, width)) = indices {
                result.bone_indices[..width].copy_from_slice(&vertex[offset..offset + width]);
            }
            result
        })
        .collect())
}

fn read_curve(sections: &Sections, track: Object, name: &str) -> Result<GrannyCurve, GrannyError> {
    match sections.inline(track, name)? {
        Some(curve) => Ok(GrannyCurve {
            degree: sections.integer(curve, "Degree")?,
            knots: sections.reals_array(curve, "Knots")?,
            controls: sections.reals_array(curve, "Controls")?,
        }),
        None => Ok(GrannyCurve::default()),
    }
}

fn read_track_group(sections: &Sections, object: Object) -> Result<GrannyTrackGroup, GrannyError> {
    let transform_tracks = sections
        .array(object, "TransformTracks")?
        .into_iter()
        .map(|track| {
            Ok(GrannyTransformTrack {
                name: sections.string(track, "Name")?,
                position_curve: read_curve(sections, track, "PositionCurve")?,
                orientation_curve: read_curve(sections, track, "OrientationCurve")?,
                scale_shear_curve: read_curve(sections, track, "ScaleShearCurve")?,
            })
        })
        .collect::<Result<_, GrannyError>>()?;

    Ok(GrannyTrackGroup {
        name: sections.string(object, "Name")?,
        transform_tracks,
        initial_placement: sections.transform(object, "InitialPlacement")?,
        accumulation_flags: sections.integer(object, "AccumulationFlags")?,
        loop_translation: sections.reals::<3>(object, "LoopTranslation")?,
    })
}

impl GrannyFile {
    /// Parses a whole file. Malformed input returns an error, never panics.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, GrannyError> {
        let (sections, root_type, root_address) = Sections::load(bytes)?;
        let root = Object {
            type_address: root_type,
            address: root_address,
        };

        let texture_objects = non_null(sections.references(root, "Textures")?)?;
        let material_objects = non_null(sections.references(root, "Materials")?)?;
        let skeleton_objects = non_null(sections.references(root, "Skeletons")?)?;
        let mesh_objects = non_null(sections.references(root, "Meshes")?)?;
        let model_objects = non_null(sections.references(root, "Models")?)?;
        let animation_objects = non_null(sections.references(root, "Animations")?)?;

        let counts = GrannyCounts {
            textures: texture_objects.len(),
            materials: material_objects.len(),
            skeletons: skeleton_objects.len(),
            vertex_datas: sections.references(root, "VertexDatas")?.len(),
            tri_topologies: sections.references(root, "TriTopologies")?.len(),
            meshes: mesh_objects.len(),
            models: model_objects.len(),
            track_groups: sections.references(root, "TrackGroups")?.len(),
            animations: animation_objects.len(),
        };

        let texture_indices = index_map(&texture_objects);
        let material_indices = index_map(&material_objects);
        let skeleton_indices = index_map(&skeleton_objects);
        let mesh_indices = index_map(&mesh_objects);
        let material_index = |object: Option<Object>| object.and_then(|object| material_indices.get(&object.address).copied());

        let art_tool_info = sections
            .reference(root, "ArtToolInfo")?
            .map(|info| {
                Ok::<_, GrannyError>(GrannyArtToolInfo {
                    name: sections.string(info, "FromArtToolName")?,
                    units_per_meter: sections.real(info, "UnitsPerMeter")?,
                    origin: sections.reals::<3>(info, "Origin")?,
                    right_vector: sections.reals::<3>(info, "RightVector")?,
                    up_vector: sections.reals::<3>(info, "UpVector")?,
                    back_vector: sections.reals::<3>(info, "BackVector")?,
                })
            })
            .transpose()?;

        let textures = texture_objects
            .iter()
            .map(|object| read_texture(&sections, *object))
            .collect::<Result<_, _>>()?;

        let materials = material_objects
            .iter()
            .map(|object| {
                let maps = sections
                    .array(*object, "Maps")?
                    .into_iter()
                    .map(|map| {
                        Ok(GrannyMaterialMap {
                            usage: sections.string(map, "Usage")?,
                            material: material_index(sections.reference(map, "Map")?),
                        })
                    })
                    .collect::<Result<_, GrannyError>>()?;
                Ok(GrannyMaterial {
                    name: sections.string(*object, "Name")?,
                    maps,
                    texture: sections
                        .reference(*object, "Texture")?
                        .and_then(|texture| texture_indices.get(&texture.address).copied()),
                })
            })
            .collect::<Result<_, GrannyError>>()?;

        let skeletons = skeleton_objects
            .iter()
            .map(|object| {
                let bones = sections
                    .array(*object, "Bones")?
                    .into_iter()
                    .map(|bone| {
                        Ok(GrannyBone {
                            name: sections.string(bone, "Name")?,
                            parent_index: sections.integer(bone, "ParentIndex")?,
                            local_transform: sections.transform(bone, "Transform")?,
                            inverse_world_transform: sections.reals::<16>(bone, "InverseWorldTransform")?,
                        })
                    })
                    .collect::<Result<_, GrannyError>>()?;
                Ok(GrannySkeleton {
                    name: sections.string(*object, "Name")?,
                    bones,
                })
            })
            .collect::<Result<_, GrannyError>>()?;

        let meshes = mesh_objects
            .iter()
            .map(|object| {
                let vertices = match sections.reference(*object, "PrimaryVertexData")? {
                    Some(vertex_data) => read_vertices(&sections, vertex_data)?,
                    None => Vec::new(),
                };
                let (indices, triangle_groups) = match sections.reference(*object, "PrimaryTopology")? {
                    Some(topology) => {
                        // GetMeshIndexCount (granny2 0x1001A250): 32-bit indices first.
                        let mut indices = sections.indices_array(topology, "Indices")?;
                        if indices.is_empty() {
                            indices = sections.indices_array(topology, "Indices16")?;
                        }
                        let groups = sections
                            .array(topology, "Groups")?
                            .into_iter()
                            .map(|group| {
                                Ok(GrannyTriangleGroup {
                                    material_index: sections.integer(group, "MaterialIndex")?,
                                    first_triangle: sections.integer(group, "TriFirst")?,
                                    triangle_count: sections.integer(group, "TriCount")?,
                                })
                            })
                            .collect::<Result<_, GrannyError>>()?;
                        (indices, groups)
                    }
                    None => (Vec::new(), Vec::new()),
                };
                let material_bindings = sections
                    .array(*object, "MaterialBindings")?
                    .into_iter()
                    .map(|binding| Ok(material_index(sections.reference(binding, "Material")?)))
                    .collect::<Result<_, GrannyError>>()?;
                let bone_bindings = sections
                    .array(*object, "BoneBindings")?
                    .into_iter()
                    .map(|binding| sections.string(binding, "BoneName"))
                    .collect::<Result<_, GrannyError>>()?;

                Ok(GrannyMesh {
                    name: sections.string(*object, "Name")?,
                    vertices,
                    indices,
                    triangle_groups,
                    material_bindings,
                    bone_bindings,
                })
            })
            .collect::<Result<_, GrannyError>>()?;

        let models = model_objects
            .iter()
            .map(|object| {
                let mesh_bindings = sections
                    .array(*object, "MeshBindings")?
                    .into_iter()
                    .map(|binding| {
                        sections
                            .reference(binding, "Mesh")?
                            .and_then(|mesh| mesh_indices.get(&mesh.address).copied())
                            .ok_or(error("mesh binding without a mesh"))
                    })
                    .collect::<Result<_, GrannyError>>()?;
                Ok(GrannyModel {
                    name: sections.string(*object, "Name")?,
                    skeleton: sections
                        .reference(*object, "Skeleton")?
                        .and_then(|skeleton| skeleton_indices.get(&skeleton.address).copied()),
                    initial_placement: sections.transform(*object, "InitialPlacement")?,
                    mesh_bindings,
                })
            })
            .collect::<Result<_, GrannyError>>()?;

        let animations = animation_objects
            .iter()
            .map(|object| {
                let track_groups = non_null(sections.references(*object, "TrackGroups")?)?
                    .into_iter()
                    .map(|group| read_track_group(&sections, group))
                    .collect::<Result<_, GrannyError>>()?;
                Ok(GrannyAnimation {
                    name: sections.string(*object, "Name")?,
                    duration: sections.real(*object, "Duration")?,
                    time_step: sections.real(*object, "TimeStep")?,
                    track_groups,
                })
            })
            .collect::<Result<_, GrannyError>>()?;

        Ok(Self {
            from_file_name: sections.string(root, "FromFileName")?,
            art_tool_info,
            counts,
            textures,
            materials,
            skeletons,
            meshes,
            models,
            animations,
        })
    }

    /// `GrannyGetMaterialTextureByType` (granny2 `0x10001DE0`): the first map
    /// whose material resolves to a texture (`0x10001E80`) and whose usage
    /// names `texture_type` (ASCII case-insensitive, `0x10021AC0`).
    pub fn material_texture_by_type(&self, material: usize, texture_type: u32) -> Option<usize> {
        let usage_matches = |usage: &str| {
            MATERIAL_USAGES
                .iter()
                .any(|(kind, name)| *kind == texture_type && name.eq_ignore_ascii_case(usage))
        };
        self.materials.get(material)?.maps.iter().find_map(|map| {
            let texture = self.resolve_material_texture(map.material?, 0)?;
            usage_matches(&map.usage).then_some(texture)
        })
    }

    /// `0x10001E80`: the material's texture or the first one found through
    /// its maps, depth first.
    fn resolve_material_texture(&self, material: usize, depth: usize) -> Option<usize> {
        if depth > MAXIMUM_MATERIAL_DEPTH {
            return None;
        }
        let material = self.materials.get(material)?;
        material.texture.or_else(|| {
            material
                .maps
                .iter()
                .find_map(|map| self.resolve_material_texture(map.material?, depth + 1))
        })
    }
}
