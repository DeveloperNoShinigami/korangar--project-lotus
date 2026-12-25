#language slang 2026

import globals;
import interface;

[[vk::binding(0, 0)]] var global_uniforms: ConstantBuffer<GlobalUniforms>;
[[vk::binding(1, 0)]] var nearest_sampler: SamplerState;
[[vk::binding(2, 0)]] var linear_sampler: SamplerState;
[[vk::binding(0, 1)]] var instance_data: StructuredBuffer<RectangleInstanceData>;
[[vk::binding(1, 1)]] var msdf_font_map: Texture2D;
[[vk::binding(2, 1)]] var textures: Texture2D[];

[[shader("vertex")]]
func vs_main(input: RectangleVertexInput) -> RectangleVertexOutput {
    return rectangle_vertex_shader(input.vertex_index, input.instance_index, global_uniforms, instance_data);
}

// 8 bit sRGB values (0-255) of a linear colour.
func linear_to_srgb_bytes(value: float3) -> float3 {
    return float3(srgb_byte(value.r), srgb_byte(value.g), srgb_byte(value.b));
}

func srgb_byte(value: float) -> float {
    let v = saturate(value);
    return (v < 0.0031308 ? v * 12.92 : 1.055 * pow(v, 1.0 / 2.4) - 0.055) * 255.0;
}

func rectangle_color(input: RectangleVertexOutput) -> float4 {
    let instance = instance_data[input.instance_index];

    let clip_adjustment = any(instance.corner_diameter != float4(0.0)) ? float4(-0.5, -0.5, 0.5, 0.5) : float4(0.0);
    let adjusted_clip = instance.screen_clip + clip_adjustment;

    if (input.position.x < adjusted_clip.x || input.position.y < adjusted_clip.y ||
        input.position.x > adjusted_clip.z || input.position.y > adjusted_clip.w
    ) {
        return float4(0.0, 0.0, 0.0, 0.0);
    }

    var color = instance.color;

    switch (instance.rectangle_type) {
        case 1: {
            // Sprite (linear filtering)
            color *= textures[instance.texture_index].Sample(linear_sampler, input.texture_coordinates);
            break;
        }
        case 2: {
            // Sprite (nearest filtering)
            color *= textures[instance.texture_index].Sample(nearest_sampler, input.texture_coordinates);
            break;
        }
        case 5: {
            // Sprite (nearest filtering) in grey scale like the original client's bitmap mode 0 (0x9F3A60): on the
            // 8 bit sRGB values, grey = max((r + g + b) / 3, 120), then the 16 bit (555) upload.
            let texel = textures[instance.texture_index].Sample(nearest_sampler, input.texture_coordinates);
            let srgb = round(linear_to_srgb_bytes(texel.rgb));
            let grey = max(floor((srgb.r + srgb.g + srgb.b) / 3.0), 120.0);
            let q = floor(grey / 8.0);
            let value = (q * 8.0 + floor(q / 4.0)) / 255.0;
            let linear = value <= 0.04045 ? value / 12.92 : pow((value + 0.055) / 1.055, 2.4);
            color *= float4(linear, linear, linear, texel.a);
            break;
        }
        case 6: {
            // Bitmap mode 1 (0x9F3A60; the RODEX compose icon over the fee, 0xA4B460): grey = max((r + g + b) / 3, 100),
            // then red = 200, then the 16 bit (555) upload.
            let texel = textures[instance.texture_index].Sample(nearest_sampler, input.texture_coordinates);
            let srgb = round(linear_to_srgb_bytes(texel.rgb));
            let grey = max(floor((srgb.r + srgb.g + srgb.b) / 3.0), 100.0);
            let q = floor(float2(200.0, grey) / 8.0);
            let value = (q * 8.0 + floor(q / 4.0)) / 255.0;
            let red = value.x <= 0.04045 ? value.x / 12.92 : pow((value.x + 0.055) / 1.055, 2.4);
            let rest = value.y <= 0.04045 ? value.y / 12.92 : pow((value.y + 0.055) / 1.055, 2.4);
            color *= float4(red, rest, rest, texel.a);
            break;
        }
        case 3: {
            // SDF
            float distance = textures[instance.texture_index].Sample(linear_sampler, input.texture_coordinates).r;
            color *= float4(saturate((distance - 0.5) * 2.0 / fwidth(distance)));
            break;
        }
        case 4: {
            // Text
            let distances = msdf_font_map.Sample(linear_sampler, input.texture_coordinates);
            let distance = median(distances.r, distances.g, distances.b) - EDGE_VALUE;
            var texture_size: float2;
            msdf_font_map.GetDimensions(texture_size.x, texture_size.y);
            color = calculate_msdf(distance, texture_size, input.texture_coordinates, color);
            break;
        }
        default: {
            break;
        }
    }

    let interface_size = float2(global_uniforms.interface_size);

    if (instance.rectangle_type == 0 && any(instance.shadow_padding != float4(0.0))) {
        // Solid rectangle with shadow.
        return render_rectangle_with_shadow(
            instance.corner_diameter,
            instance.screen_position,
            instance.screen_size,
            input.fragment_position,
            color,
            instance.shadow_color,
            instance.shadow_padding,
            interface_size);
    } else {
        // All other shadowless rectangles.
        return rectangle_with_rounded_edges(
            instance.corner_diameter,
            instance.screen_position,
            instance.screen_size,
            input.fragment_position,
            color,
            interface_size);
    }
}

[[shader("pixel")]]
func fs_main(input: RectangleVertexOutput) -> InterfaceFragment {
    var output: InterfaceFragment;
    output.color = rectangle_color(input);
    output.depth = layer_depth(instance_data[input.instance_index].layer);
    return output;
}

/// The marker draw of a keyed window, before its colour draw: the last opaque write of the window decides each pixel,
/// a keyed one marks the window's depth, any other clears it.
[[shader("pixel")]]
func fs_mark(input: RectangleVertexOutput) -> MarkFragment {
    let color = rectangle_color(input);
    if (color.a < 0.5) {
        discard;
    }
    var output: MarkFragment;
    output.depth = is_color_key(color) ? layer_depth(instance_data[input.instance_index].layer) : 0.0;
    return output;
}
