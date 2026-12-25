#language slang 2026

import globals;

// Unlit, alpha-blended textured quad on the ground (navigation arrows / marker, w3-r25-minimap).
// The depth offset toward the camera is already applied to the corners on the CPU.
// The exe flushes its alpha list (0x4E9B80) in two passes over the same quads: pixels of alpha >= 0xF0 with depth
// write (0x4EA5CF: ALPHATESTENABLE 1, ZWRITEENABLE 1, ALPHAREF 0xF0, ALPHAFUNC GREATEREQUAL), then the rest without
// (0x4EA613: ZWRITEENABLE 0, ALPHAFUNC LESS). fs_depth and fs_blend are those two alpha tests. The two passes are taken only
// when the map's RSW byte is 1 (0x4EA558); otherwise the list is drawn once without depth write (0x4EA770, fs_single).

struct GroundQuadInstanceData {
    var corners: float4[4];
    var color: float4;
};

struct GroundQuadVertexInput {
    uint vertex_index : SV_VulkanVertexID;
    uint instance_index : SV_VulkanInstanceID;
};

struct GroundQuadVertexOutput {
    float4 position : SV_Position;
    [[vk::location(0)]] var texture_coordinates: float2;
    [[vk::location(1)]] var color: float4;
};

[[vk::binding(0, 0)]] var global_uniforms: ConstantBuffer<GlobalUniforms>;
[[vk::binding(2, 0)]] var linear_sampler: SamplerState;
[[vk::binding(0, 2)]] var instance_data: StructuredBuffer<GroundQuadInstanceData>;
[[vk::binding(0, 3)]] var texture: Texture2D;

[[shader("vertex")]]
func vs_main(input: GroundQuadVertexInput) -> GroundQuadVertexOutput {
    let instance = instance_data[input.instance_index];

    // Two triangles (0, 1, 2) and (2, 1, 3) over the corners with uv (0,0), (1,0), (0,1), (1,1).
    var corner_index: uint;
    switch (input.vertex_index) {
        case 0: corner_index = 0; break;
        case 1: corner_index = 1; break;
        case 2: corner_index = 2; break;
        case 3: corner_index = 2; break;
        case 4: corner_index = 1; break;
        default: corner_index = 3; break;
    }

    var output: GroundQuadVertexOutput;
    output.position = mul(global_uniforms.view_projection, instance.corners[corner_index]);
    output.texture_coordinates = float2(float(corner_index & 1), float(corner_index >> 1));
    output.color = instance.color;
    return output;
}

func shade(input: GroundQuadVertexOutput) -> float4 {
    // The global samplers repeat, so clamp to the outer texel centres to get clamp-to-edge addressing.
    uint width, height;
    texture.GetDimensions(width, height);
    let half_texel = float2(0.5) / float2(width, height);
    let texture_coordinates = clamp(input.texture_coordinates, half_texel, float2(1.0) - half_texel);

    // Texture and colour are both premultiplied, so the product is premultiplied too.
    return texture.Sample(linear_sampler, texture_coordinates) * input.color;
}

// Pass 1: the 8 bit alpha >= 0xF0, drawn with depth write.
[[shader("pixel")]]
func fs_depth(input: GroundQuadVertexOutput) -> float4 {
    let color = shade(input);
    if (round(color.a * 255.0) < 240.0) {
        discard;
    }
    return color;
}

// Pass 2: the 8 bit alpha < 0xF0, drawn without depth write.
[[shader("pixel")]]
func fs_blend(input: GroundQuadVertexOutput) -> float4 {
    let color = shade(input);
    if (round(color.a * 255.0) >= 240.0) {
        discard;
    }
    return color;
}

// One pass without depth write (0x4EA770), on maps whose RSW byte is not 1 (0x4EA558).
[[shader("pixel")]]
func fs_single(input: GroundQuadVertexOutput) -> float4 {
    return shade(input);
}
