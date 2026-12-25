#language slang 2026

import depth_texture;
import postprocessing;

public struct EffectVertexOutput {
    public float4 position : SV_Position;
    [[vk::location(0)]] public var texture_coordinates: float2;
    [[vk::location(1)]] public var color: float4;
    [[vk::location(2)]] public var screen_uv: float2;
    [[vk::location(3)]] public var depth: float;
    [[vk::location(4)]] public var depth_test: uint;
    [[vk::location(5)]] public var texture_index: int;
}

[[vk::binding(2, 0)]] var linear_sampler: SamplerState;
[[vk::binding(0, 1)]] var instance_data: StructuredBuffer<EffectInstanceData>;
// Binding 1, before the bindless texture array: placed after it, DX12 read an empty descriptor (every Load and GetDimensions gave 0, w5-fix-3).
[[vk::binding(1, 1)]] var depth_texture: DepthTexture2DMS;
[[vk::binding(2, 1)]] var textures: Texture2D[];

[[shader("vertex")]]
func vs_main(input: PostprocessingVertexInput) -> EffectVertexOutput {
    let instance = instance_data[input.instance_index];

    let positions = effect_position_data(instance, input.vertex_index);

    var output: EffectVertexOutput;
    output.position = float4(positions.xy, 0.0, 1.0);
    output.texture_coordinates = positions.zw;
    output.color = float4(instance.color0, instance.color1);
    output.screen_uv = clip_to_uv(positions.xy);
    output.depth = effect_depth(instance, input.vertex_index);
    output.depth_test = instance.depth_test;
    output.texture_index = instance.texture_index;
    return output;
}

[[shader("pixel")]]
func fs_main(input: EffectVertexOutput) -> float4 {
    if (input.depth_test != 0) {
        // The forward pass may render at another size (supersampling), so the depth texel comes from the screen position.
        uint width;
        uint height;
        uint samples;
        depth_texture.GetDimensions(width, height, samples);
        let coordinates = int2(clamp(input.screen_uv, float2(0.0), float2(0.999999)) * float2(float(width), float(height)));
        // Reverse Z: the scene is in front where its depth is greater.
        if (depth_texture.Load(coordinates, 0) > input.depth) {
            discard;
        }
    }
    return textures[input.texture_index].Sample(linear_sampler, input.texture_coordinates) * input.color;
}