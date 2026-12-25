//! Animation playback of granny2.dll 2.1.0.5 as kro_c1 drives it: control
//! clock, B-spline curve sampling, local and world pose and the PWNT3432 to
//! PNT332 deformer. Every operation is single precision in the order of the
//! disassembly (the exe runs x87 at 24 bit, `0x8A8463`), so results match
//! the DLL up to its rounding of denormals.

use super::{GrannyAnimation, GrannySkeleton, GrannyTransform, GrannyVertex};

/// Row-major 4x4 matrix for row vectors (translation in row 3).
pub type Matrix = [[f32; 4]; 4];

/// Weight below which a control is skipped (`0x1002A0C4`).
const MINIMUM_CONTROL_WEIGHT: f32 = 0.001;
/// `GetLocalPoseFillThreshold` (`0x10017CE0`).
const FILL_THRESHOLD: f32 = 0.2;

/// `granny_control` of one played animation (`CreateControl` `0x1000F030`,
/// speed 1, no easing, weight 1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionControl {
    duration: f32,
    /// 0 loops forever.
    loop_count: i32,
    loop_index: i32,
    local_clock: f32,
    current_clock: f32,
}

impl MotionControl {
    /// `PlayControlledAnimation(StartTime, ...)` + `SetControlLoopCount`.
    pub fn new(duration: f32, start_time: f32, loop_count: i32) -> Self {
        Self {
            duration,
            loop_count,
            loop_index: 0,
            local_clock: 0.0,
            current_clock: start_time,
        }
    }

    /// `SetControlClock` (`0x1000F190`), speed 1.
    pub fn set_clock(&mut self, clock: f32) {
        let duration = self.duration;
        let time = (clock - self.current_clock) * 1.0 + self.local_clock;
        self.local_clock = time;

        let finite_loops = self.loop_count != 0;
        let wrap = match time >= 0.0 {
            true => !(time <= duration) && !(finite_loops && self.loop_index >= self.loop_count - 1),
            false => !(finite_loops && self.loop_index <= 0),
        };
        if wrap && duration > 0.0 {
            // fistp in chop mode.
            let loops = (time / duration) as i32;
            self.loop_index = self.loop_index.saturating_add(loops);
            let mut remainder = time - loops as f32 * duration;
            if remainder < 0.0 {
                remainder += duration;
            }
            self.local_clock = remainder;
        }
        self.current_clock = clock;
    }

    /// `GetControlDurationLeft` (`0x1000F6D0`), speed 1.
    pub fn duration_left(&self) -> f32 {
        if self.loop_count == 0 {
            return f32::INFINITY;
        }
        if self.loop_index >= self.loop_count {
            return 0.0;
        }
        (self.loop_count - self.loop_index - 1) as f32 * (1.0 * self.duration) + (self.duration - self.local_clock) * 1.0
    }

    /// Sampling time (`0x1000F760`).
    fn clamped_clock(&self) -> f32 {
        self.local_clock.max(0.0).min(self.duration)
    }

    /// (underflow, overflow) of `0x1000F610`: whether the curves wrap.
    fn loop_state(&self) -> (bool, bool) {
        match self.loop_count {
            0 => (true, true),
            count => (self.loop_index > 0, self.loop_index < count - 1),
        }
    }
}

/// An animation bound to a skeleton: the track group named like the model
/// (`FindTrackGroupForModel` `0x10003EE0`) and the bone of every track
/// (`FindBoneByName` `0x10021080`), both ASCII case-insensitive.
#[derive(Debug, Clone)]
pub struct AnimationBinding {
    track_group: usize,
    bones: Vec<Option<usize>>,
}

/// `FindBoneByName` (`0x10021080`).
pub fn find_bone(skeleton: &GrannySkeleton, name: &str) -> Option<usize> {
    skeleton.bones.iter().position(|bone| bone.name.eq_ignore_ascii_case(name))
}

impl AnimationBinding {
    pub fn new(animation: &GrannyAnimation, model_name: &str, skeleton: &GrannySkeleton) -> Option<Self> {
        let track_group = animation
            .track_groups
            .iter()
            .position(|group| group.name.eq_ignore_ascii_case(model_name))?;
        let bones = animation.track_groups[track_group]
            .transform_tracks
            .iter()
            .map(|track| find_bone(skeleton, &track.name))
            .collect();
        Some(Self { track_group, bones })
    }
}

/// `FindKnot` (`0x1000ADC0`): the smallest `k >= 1` with `time <= knots[k]`.
fn find_knot(knots: &[f32], time: f32) -> usize {
    let (mut base, mut count) = (0usize, knots.len());
    let knot = |index: usize| knots.get(index).copied().unwrap_or(f32::INFINITY);
    while count > 1 {
        let half = count / 2;
        if count & 1 == 1 {
            if time > knot(base + half) {
                base += half;
            }
            count = half + 1;
        } else if time <= knot(base + half) || knot(base + half).is_nan() {
            count = half;
        } else if time <= knot(base + half + 1) {
            return base + half + 1;
        } else {
            base += half + 1;
            count = half - 1;
        }
    }
    base + 1
}

/// One curve component (`0x1000FEF0`): `controls` holds `knots.len()`
/// values of `dimension` floats.
fn sample_curve<const N: usize>(degree: usize, knots: &[f32], controls: &[f32], time: f32, underflow: bool, overflow: bool) -> [f32; N] {
    let count = knots.len();
    let control = |index: usize| -> [f32; N] {
        let index = index.min(count - 1) * N;
        std::array::from_fn(|component| controls[index + component])
    };
    if count <= 1 {
        return control(0);
    }

    let k = find_knot(knots, time).min(count);
    // ConstructBSplineBuffers (0x1000AEB0) with the curve as its own
    // neighbour when looping.
    let last = if overflow { count - 1 } else { count };
    let start = k as isize - degree as isize;
    let size = 2 * degree;
    let (buffer_knots, buffer_controls, base) = if start >= 0 && start as usize + size <= last {
        let range = start as usize..start as usize + size.max(1);
        let knots = range.clone().map(|index| knots[index.min(count - 1)]).collect::<Vec<_>>();
        let controls = range.map(control).collect::<Vec<_>>();
        (knots, controls, degree)
    } else {
        let mut buffer_knots = Vec::with_capacity(size);
        let mut buffer_controls = Vec::with_capacity(size);
        let mut index = start;
        if underflow {
            let offset = -knots[count - 1];
            let mut previous = (start + count as isize - 1).max(0) as usize;
            while buffer_knots.len() < size && index < 0 {
                buffer_knots.push(offset + knots[previous.min(count - 1)]);
                buffer_controls.push(control(previous));
                previous += 1;
                index += 1;
            }
        } else {
            while buffer_knots.len() < size && index < 0 {
                buffer_knots.push(knots[0]);
                buffer_controls.push(control(0));
                index += 1;
            }
        }
        let mut middle = index.max(0) as usize;
        while middle < last && buffer_knots.len() < size {
            buffer_knots.push(knots[middle]);
            buffer_controls.push(control(middle));
            middle += 1;
        }
        if overflow {
            let offset = knots[last.min(count - 1)];
            let mut next = 0;
            while buffer_knots.len() < size {
                buffer_knots.push(offset + knots[next.min(count - 1)]);
                buffer_controls.push(control(next));
                next += 1;
            }
        } else {
            while buffer_knots.len() < size {
                buffer_knots.push(knots[last.saturating_sub(1)]);
                buffer_controls.push(control(last.saturating_sub(1)));
            }
        }
        // EnsureQuaternionContinuity (0x10018D90), buffered path only.
        if N == 4 {
            let mut previous = [0.0f32; 4];
            for quaternion in buffer_controls.iter_mut().take(degree + 1) {
                let [x, y, z, w] = [quaternion[0], quaternion[1], quaternion[2], quaternion[3]];
                if w * previous[3] + z * previous[2] + y * previous[1] + x * previous[0] < 0.0 {
                    quaternion.iter_mut().for_each(|value| *value = -*value);
                }
                previous = [quaternion[0], quaternion[1], quaternion[2], quaternion[3]];
            }
        }
        (buffer_knots, buffer_controls, degree)
    };

    // In the direct case the buffers start at knot `k - degree`, so `base`
    // is the position of knot `k` in both.
    sample_bspline(degree, &buffer_knots, &buffer_controls, base, time)
}

/// `SampleBSpline` (`0x1000AD10`, table `0x10030EA0`).
fn sample_bspline<const N: usize>(degree: usize, knots: &[f32], controls: &[[f32; N]], base: usize, time: f32) -> [f32; N] {
    // Degree 0 past the last knot fills no buffer (the DLL reads stale
    // static buffers there, 0x1000AEB0).
    if knots.is_empty() || controls.is_empty() {
        return [0.0; N];
    }
    let knot = |offset: isize| knots[(base as isize + offset).clamp(0, knots.len() as isize - 1) as usize];
    let control = |offset: isize| controls[(base as isize + offset).clamp(0, controls.len() as isize - 1) as usize];

    let mut result: [f32; N] = match degree {
        0 => return control(0),
        1 => {
            let (b, c) = (knot(-1), knot(0));
            let u = (time - b) / (c - b);
            let (p0, p1) = (control(-1), control(0));
            std::array::from_fn(|j| (1.0 - u) * p0[j] + u * p1[j])
        }
        2 => {
            let (a, b, c, d) = (knot(-2), knot(-1), knot(0), knot(1));
            let l0 = time - b;
            let u = l0 / (c - b);
            let v = (time - a) / (c - a);
            let wt = (u + v) - v * u;
            let w2 = (l0 / (d - b)) * u;
            let w1 = wt - w2;
            let w0 = 1.0 - wt;
            let (p0, p1, p2) = (control(-2), control(-1), control(0));
            std::array::from_fn(|j| w0 * p0[j] + w1 * p1[j] + w2 * p2[j])
        }
        _ => {
            let (e, a, b, c, d, f) = (knot(-3), knot(-2), knot(-1), knot(0), knot(1), knot(2));
            let (tb, ta) = (time - b, time - a);
            let (u1, u2, u3, u4, u5) = (tb / (c - b), ta / (c - a), tb / (d - b), ta / (d - a), tb / (f - b));
            let big_a = (1.0 - u2) * (1.0 - u1);
            let big_b = u3 * u1;
            let s = (time - e) / (c - e);
            let big_c = (1.0 - s) * big_a;
            let dv = (1.0 - u3) * u1 + (1.0 - u1) * u2;
            let w1 = (1.0 - u4) * dv + big_a * s;
            let w2 = (1.0 - u5) * big_b + dv * u4;
            let w3 = big_b * u5;
            let (p0, p1, p2, p3) = (control(-3), control(-2), control(-1), control(0));
            std::array::from_fn(|j| big_c * p0[j] + w1 * p1[j] + w2 * p2[j] + w3 * p3[j])
        }
    };

    if N == 4 {
        // One Newton step toward unit length (0x1002A34C, 0x1002A348).
        let length = result[0] * result[0] + result[1] * result[1] + result[2] * result[2] + result[3] * result[3];
        let factor = (3.0 - length) * 0.5;
        result.iter_mut().for_each(|value| *value *= factor);
    }
    result
}

/// A curve component, or `None` when it has no knots or is malformed.
fn curve<const N: usize>(curve: &super::GrannyCurve, time: f32, underflow: bool, overflow: bool) -> Option<[f32; N]> {
    let degree = usize::try_from(curve.degree).ok().filter(|degree| *degree <= 3)?;
    if curve.knots.is_empty() || curve.controls.len() < curve.knots.len() * N {
        return None;
    }
    Some(sample_curve(degree, &curve.knots, &curve.controls, time, underflow, overflow))
}

/// Local transform under accumulation (`0x10017880`, entry layout
/// `0x10017AA0`).
#[derive(Clone, Copy)]
struct Accumulator {
    weight: f32,
    count: u32,
    transform: GrannyTransform,
}

/// `SampleModelAnimations` (`0x100022A0`): the local pose of every bone for
/// the given controls (all weight 1). Bones without a track use their rest
/// transform.
pub fn local_pose(skeleton: &GrannySkeleton, controls: &[(&GrannyAnimation, &AnimationBinding, &MotionControl)]) -> Vec<GrannyTransform> {
    let mut pose: Vec<Option<Accumulator>> = vec![None; skeleton.bones.len()];
    let weight = 1.0f32;

    for (animation, binding, control) in controls {
        if !(weight > MINIMUM_CONTROL_WEIGHT) {
            continue;
        }
        let Some(group) = animation.track_groups.get(binding.track_group) else {
            continue;
        };
        let time = control.clamped_clock();
        let (underflow, overflow) = control.loop_state();

        for (track, bone) in group.transform_tracks.iter().zip(&binding.bones) {
            let Some(entry) = bone.and_then(|bone| pose.get_mut(bone)) else {
                continue;
            };
            let mut transform = GrannyTransform::IDENTITY;
            if let Some(position) = curve::<3>(&track.position_curve, time, underflow, overflow) {
                transform.flags |= 1;
                transform.position = position;
            }
            if let Some(orientation) = curve::<4>(&track.orientation_curve, time, underflow, overflow) {
                transform.flags |= 2;
                transform.orientation = orientation;
            }
            if let Some(scale_shear) = curve::<9>(&track.scale_shear_curve, time, underflow, overflow) {
                transform.flags |= 4;
                transform.scale_shear = scale_shear;
            }
            accumulate(entry, weight, &transform);
        }
    }

    // EndLocalPoseAccumulation (0x10017AA0).
    pose.into_iter()
        .zip(&skeleton.bones)
        .map(|(entry, bone)| match entry {
            None => bone.local_transform,
            Some(mut entry) => {
                if entry.weight < FILL_THRESHOLD {
                    let mut filled = Some(entry);
                    accumulate(&mut filled, FILL_THRESHOLD - entry.weight, &bone.local_transform);
                    entry = filled.unwrap_or(entry);
                }
                if entry.count == 1 && entry.weight == 1.0 {
                    return entry.transform;
                }
                let inverse = 1.0 / entry.weight;
                let transform = &mut entry.transform;
                transform.position.iter_mut().for_each(|value| *value *= inverse);
                let [x, y, z, w] = transform.orientation;
                let normal = 1.0 / (w * w + z * z + y * y + x * x).sqrt();
                transform.orientation.iter_mut().for_each(|value| *value *= normal);
                transform.scale_shear.iter_mut().for_each(|value| *value *= inverse);
                entry.transform
            }
        })
        .collect()
}

/// `AccumulateLocalTransform` (`0x10017880`). The order of the later
/// contributions is not traced (the exe's own single control never needs
/// it).
fn accumulate(entry: &mut Option<Accumulator>, weight: f32, transform: &GrannyTransform) {
    match entry {
        None => {
            let mut transform = *transform;
            if weight != 1.0 {
                transform.position.iter_mut().for_each(|value| *value *= weight);
                transform.orientation.iter_mut().for_each(|value| *value *= weight);
                transform.scale_shear.iter_mut().for_each(|value| *value *= weight);
            }
            *entry = Some(Accumulator {
                weight,
                count: 1,
                transform,
            });
        }
        Some(accumulator) => {
            let target = &mut accumulator.transform;
            target.flags |= transform.flags;
            for (value, add) in target.position.iter_mut().zip(transform.position) {
                *value += weight * add;
            }
            let [x, y, z, w] = transform.orientation;
            let [ax, ay, az, aw] = target.orientation;
            let sign = if w * aw + z * az + y * ay + x * ax < 0.0 { -weight } else { weight };
            for (value, add) in target.orientation.iter_mut().zip(transform.orientation) {
                *value += sign * add;
            }
            for (value, add) in target.scale_shear.iter_mut().zip(transform.scale_shear) {
                *value += weight * add;
            }
            accumulator.weight += weight;
            accumulator.count += 1;
        }
    }
}

/// `QuatTo3x3` (`0x100189A0`), quaternion (x, y, z, w), column vectors.
fn quaternion_to_matrix([x, y, z, w]: [f32; 4]) -> [[f32; 3]; 3] {
    let double = |value: f32| value + value;
    [
        [
            1.0 - double(z * z + y * y),
            double(y * x - z * w),
            double(y * w + z * x),
        ],
        [
            double(z * w + y * x),
            1.0 - double(z * z + x * x),
            double(z * y - w * x),
        ],
        [
            double(z * x - y * w),
            double(w * x + z * y),
            1.0 - double(y * y + x * x),
        ],
    ]
}

/// Summation order of `Mul3x3` (`0x10018450`) per destination element.
const MULTIPLY_ORDER: [[[usize; 3]; 3]; 3] = [
    [[0, 2, 1], [1, 0, 2], [2, 1, 0]],
    [[2, 1, 0], [1, 2, 0], [2, 0, 1]],
    [[2, 1, 0], [1, 2, 0], [2, 0, 1]],
];
/// Summation order of the translation row of `Mul4x3` (`0x10018630`).
const TRANSLATION_ORDER: [[usize; 3]; 3] = [[2, 0, 1], [2, 0, 1], [1, 2, 0]];

fn multiply_3x3(a: &[[f32; 3]; 3], b: &[[f32; 3]; 3]) -> [[f32; 3]; 3] {
    std::array::from_fn(|row| {
        std::array::from_fn(|column| {
            let [i, j, k] = MULTIPLY_ORDER[row][column];
            a[row][i] * b[i][column] + a[row][j] * b[j][column] + a[row][k] * b[k][column]
        })
    })
}

/// `Mul4x3` (`0x10018630`): `a * b` for affine row-vector matrices.
fn multiply_4x3(a: &Matrix, b: &Matrix) -> Matrix {
    let upper = |matrix: &Matrix| -> [[f32; 3]; 3] { std::array::from_fn(|row| std::array::from_fn(|column| matrix[row][column])) };
    let rotation = multiply_3x3(&upper(a), &upper(b));
    let mut result = [[0.0; 4]; 4];
    for row in 0..3 {
        result[row][..3].copy_from_slice(&rotation[row]);
    }
    for column in 0..3 {
        let [i, j, k] = TRANSLATION_ORDER[column];
        result[3][column] = a[3][i] * b[i][column] + a[3][j] * b[j][column] + a[3][k] * b[k][column] + b[3][column];
    }
    result[3][3] = 1.0;
    result
}

/// `BuildCompositeTransform4x4` (`0x100018D0`).
fn composite_transform(transform: &GrannyTransform) -> Matrix {
    let mut matrix = quaternion_to_matrix(transform.orientation);
    if transform.flags & 4 != 0 {
        let s = &transform.scale_shear;
        matrix = multiply_3x3(&matrix, &[[s[0], s[1], s[2]], [s[3], s[4], s[5]], [s[6], s[7], s[8]]]);
    }
    let [px, py, pz] = transform.position;
    [
        [matrix[0][0], matrix[1][0], matrix[2][0], 0.0],
        [matrix[0][1], matrix[1][1], matrix[2][1], 0.0],
        [matrix[0][2], matrix[1][2], matrix[2][2], 0.0],
        [px, py, pz, 1.0],
    ]
}

/// `BuildWorldPose` (`0x10025C80`) with a NULL offset: the composite
/// (inverse rest world times world) matrix of every bone.
pub fn composite_pose(skeleton: &GrannySkeleton, local_pose: &[GrannyTransform]) -> Vec<Matrix> {
    let mut world: Vec<Matrix> = Vec::with_capacity(local_pose.len());
    for (index, (bone, local)) in skeleton.bones.iter().zip(local_pose).enumerate() {
        let local = composite_transform(local);
        // Parents always come first in the data; anything else is treated
        // as a root instead of reading outside the pose.
        let matrix = match usize::try_from(bone.parent_index).ok().filter(|parent| *parent < index) {
            Some(parent) => multiply_4x3(&local, &world[parent]),
            None => local,
        };
        world.push(matrix);
    }

    skeleton
        .bones
        .iter()
        .zip(&world)
        .map(|(bone, world)| {
            let inverse: Matrix = std::array::from_fn(|row| std::array::from_fn(|column| bone.inverse_world_transform[row * 4 + column]));
            multiply_4x3(&inverse, world)
        })
        .collect()
}

/// A deformed vertex (PNT332).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeformedVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub texture_coordinates: [f32; 2],
}

/// The generic x87 deformer (`0x10015670`): all four influences, weight
/// `byte * (1/255)`, no renormalisation. Rigid meshes (one bone binding,
/// drawn with `Composite[ToBoneIndices[0]]` at `0xA04B01`) go through the
/// same path with bone 0 at weight 255.
pub fn deform(vertices: &[GrannyVertex], to_bone_indices: &[usize], composites: &[Matrix], output: &mut Vec<DeformedVertex>) {
    const INVERSE_255: f32 = f32::from_bits(0x3B808081);
    const IDENTITY: Matrix = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];

    output.clear();
    output.extend(vertices.iter().map(|vertex| {
        let [px, py, pz] = vertex.position;
        let [nx, ny, nz] = vertex.normal;
        let mut position = [0.0f32; 3];
        let mut normal = [0.0f32; 3];
        for influence in 0..4 {
            let bone = to_bone_indices.get(vertex.bone_indices[influence] as usize).copied().unwrap_or(0);
            let m = composites.get(bone).unwrap_or(&IDENTITY);
            let w = vertex.bone_weights[influence] as f32 * INVERSE_255;
            let p = [
                (((px * m[0][0] + pz * m[2][0]) + py * m[1][0]) + m[3][0]) * w,
                (((pz * m[2][1] + py * m[1][1]) + px * m[0][1]) + m[3][1]) * w,
                (((px * m[0][2] + pz * m[2][2]) + py * m[1][2]) + m[3][2]) * w,
            ];
            let n = [
                ((nx * m[0][0] + nz * m[2][0]) + ny * m[1][0]) * w,
                ((nz * m[2][1] + ny * m[1][1]) + nx * m[0][1]) * w,
                ((nx * m[0][2] + nz * m[2][2]) + ny * m[1][2]) * w,
            ];
            for axis in 0..3 {
                position[axis] = if influence == 0 { p[axis] } else { p[axis] + position[axis] };
                normal[axis] = if influence == 0 { n[axis] } else { n[axis] + normal[axis] };
            }
        }
        DeformedVertex {
            position,
            normal,
            texture_coordinates: vertex.texture_coordinates,
        }
    }));
}
