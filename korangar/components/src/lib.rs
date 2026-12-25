use korangar_interface::prelude::create_component_macro;
use proc_macro::TokenStream;

#[proc_macro]
pub fn item_box(token_stream: TokenStream) -> TokenStream {
    create_component_macro!(crate::interface::components::item_box::ItemBox, {
        item_path: !,
        source: !,
    });

    macro_impl(token_stream.into()).into()
}

#[proc_macro]
pub fn skill_box(token_stream: TokenStream) -> TokenStream {
    create_component_macro!(crate::interface::components::skill_box::SkillBox, {
        learnable_skill_path: !,
        learned_skill_path: !,
        source: !,
        skin: { false },
    });

    macro_impl(token_stream.into()).into()
}

#[proc_macro]
pub fn skin_image(token_stream: TokenStream) -> TokenStream {
    create_component_macro!(crate::interface::skin::components::SkinImage, {
        texture: !,
        stretch: { false },
    });

    macro_impl(token_stream.into()).into()
}

#[proc_macro]
pub fn skin_text(token_stream: TokenStream) -> TokenStream {
    create_component_macro!(crate::interface::skin::components::SkinText, {
        text: !,
        color: { crate::graphics::Color::BLACK },
        horizontal_alignment: { korangar_interface::prelude::HorizontalAlignment::Left { offset: 0.0, border: 0.0 } },
        font_size: { 12.0f32 },
    });

    macro_impl(token_stream.into()).into()
}

#[proc_macro]
pub fn skin_button(token_stream: TokenStream) -> TokenStream {
    create_component_macro!(crate::interface::skin::components::SkinButton, {
        recipe: !,
        text: { String::new() },
        event: !,
        disabled: { false },
        selected: { false },
        icon: { String::new() },
        secondary_event: { crate::interface::skin::components::NoClick },
        text_size: { 12.0f32 },
    });

    macro_impl(token_stream.into()).into()
}

#[proc_macro]
pub fn skin_gauge(token_stream: TokenStream) -> TokenStream {
    create_component_macro!(crate::interface::skin::components::SkinGauge, {
        value: !,
        recipe: { "loading" },
    });

    macro_impl(token_stream.into()).into()
}

#[proc_macro]
pub fn skin_checkbox(token_stream: TokenStream) -> TokenStream {
    create_component_macro!(crate::interface::skin::components::SkinCheckbox, {
        checked: !,
        recipe: { "default" },
    });

    macro_impl(token_stream.into()).into()
}

#[proc_macro]
pub fn skin_tabs(token_stream: TokenStream) -> TokenStream {
    create_component_macro!(crate::interface::skin::components::SkinTabs, {
        selected: !,
        recipe: { "inventory" },
    });

    macro_impl(token_stream.into()).into()
}

#[proc_macro]
pub fn skin_scroll(token_stream: TokenStream) -> TokenStream {
    create_component_macro!(crate::interface::skin::components::SkinScroll, {
        offset: !,
        rows: !,
        visible: !,
        recipe: { "vertical" },
    });

    macro_impl(token_stream.into()).into()
}

#[proc_macro]
pub fn skin_slot_grid(token_stream: TokenStream) -> TokenStream {
    create_component_macro!(crate::interface::skin::components::SkinSlotGrid, {
        tile: { "itemwin_mid" },
    });

    macro_impl(token_stream.into()).into()
}

#[proc_macro]
pub fn skin_item_slot(token_stream: TokenStream) -> TokenStream {
    create_component_macro!(crate::interface::skin::components::SkinItemSlot, {
        items: !,
        index: !,
        tab: !,
        skip: !,
    });

    macro_impl(token_stream.into()).into()
}

#[proc_macro]
pub fn skin_equip_slot(token_stream: TokenStream) -> TokenStream {
    create_component_macro!(crate::interface::skin::components::SkinEquipSlot, {
        item_path: !,
        source: !,
        right: { false },
        passive: { false },
    });

    macro_impl(token_stream.into()).into()
}

#[proc_macro]
pub fn skin_character_preview(token_stream: TokenStream) -> TokenStream {
    create_component_macro!(crate::interface::skin::preview::SkinCharacterPreview, {
        key: !,
        foot_margin: { 0.0f32 },
    });

    macro_impl(token_stream.into()).into()
}

#[proc_macro]
pub fn skin_track(token_stream: TokenStream) -> TokenStream {
    create_component_macro!(crate::interface::skin::components::SkinTrack, {
        value: !,
    });

    macro_impl(token_stream.into()).into()
}
