use character_slot_preview::{CharacterSlotPreview, CharacterSlotPreviewHandler, OverlayHandler};
use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::layout::{Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::window::{CustomWindow, Window};
use korangar_networking::EntityLookData;
use ragnarok_packets::Sex;
use rust_state::{Path, PathExt, State};

use korangar_components::{skin_button, skin_character_preview, skin_image, skin_text};

use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::components::PageState;
use crate::interface::skin::preview::PreviewKey;
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors, strings};
use crate::features::char_delete;
use crate::interface::windows::WindowClass;
use crate::settings::InterfaceSettingsPathExt;
use crate::state::character_slots::{CharacterSlots, CharacterSlotsExt};
use crate::state::localization::LocalizationPathExt;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

mod character_slot_preview {
    use std::cell::{Cell, UnsafeCell};
    use std::fmt::Display;

    use korangar_interface::element::store::{ElementStore, ElementStoreMut};
    use korangar_interface::element::{BaseLayoutInfo, Element};
    use korangar_interface::event::{ClickHandler, EventQueue};
    use korangar_interface::layout::alignment::{HorizontalAlignment, VerticalAlignment};
    use korangar_interface::layout::tooltip::TooltipExt;
    use korangar_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
    use ragnarok_packets::{CharacterInformation, CharacterInformationPathExt};
    use rust_state::{ManuallyAssertExt, Path, State};

    use crate::graphics::{Color, CornerDiameter, ScreenPosition, ScreenSize, ShadowPadding};
    use crate::input::InputEvent;
    use crate::loaders::{FontSize, OverflowBehavior};
    use crate::state::ClientState;

    pub struct OverlayHandler<A, B> {
        position: ScreenPosition,
        size: ScreenSize,
        slot: usize,
        switch_request_path: A,
        character_information_path: B,
        window_id: u64,
    }

    impl<A, B> OverlayHandler<A, B> {
        pub fn new(slot: usize, switch_request_path: A, character_information_path: B) -> Self {
            Self {
                position: ScreenPosition { left: 0.0, top: 0.0 },
                size: ScreenSize { width: 0.0, height: 0.0 },
                slot,
                switch_request_path,
                character_information_path,
                window_id: 0,
            }
        }

        fn set_position_size(&mut self, position: ScreenPosition, size: ScreenSize, window_id: u64) {
            self.position = position;
            self.size = size;
            self.window_id = window_id;
        }
    }

    impl<A, B> ClickHandler<ClientState> for OverlayHandler<A, B>
    where
        A: Path<ClientState, Option<usize>>,
        B: Path<ClientState, CharacterInformation, false>,
    {
        fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
            use korangar_interface::prelude::*;

            let slot = self.slot;
            let switch_request_path = self.switch_request_path;
            let character_information_path = self.character_information_path;

            let element = ErasedElement::new(fragment! {
                gaps: 4.0,
                children: (
                    button! {
                        text: "Delete",
                        event: move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
                            // We should not be able to get here if the character is not present, so it's
                            // fine to unwrap.
                            let character_information = state.try_get(&character_information_path).unwrap();
                            let character_id = character_information.character_id;

                            queue.queue(InputEvent::OpenDeleteCharacterInput { character_id });
                            queue.queue(Event::CloseOverlay);
                        },
                    },
                    button! {
                        text: "Switch",
                        event: move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
                            state.update_value(switch_request_path, Some(slot));
                            queue.queue(Event::CloseOverlay);
                        },
                    },
                    button! {
                        text: "Cancel",
                        event: move |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
                            queue.queue(Event::CloseOverlay);
                        },
                    },
                ),
            });

            queue.queue(Event::OpenOverlay {
                element,
                position: self.position,
                size: self.size,
                window_id: self.window_id,
            });
        }
    }

    // #[derive(RustState)]
    // pub struct CharacterSlotPreviewTheme {
    //     pub background_color: ClientState,
    // }

    pub struct CharacterSlotPreview<P, M, B> {
        character_information: P,
        switch_request: M,
        click_handler: CharacterSlotPreviewHandler<B>,
        overlay_handler: OverlayHandler<M, P>,
        slot: usize,
    }

    impl<P, M, B> CharacterSlotPreview<P, M, B> {
        pub fn new(
            character_information: P,
            switch_request: M,
            click_handler: CharacterSlotPreviewHandler<B>,
            overlay_handler: OverlayHandler<M, P>,
            slot: usize,
        ) -> Self {
            Self {
                character_information,
                switch_request,
                click_handler,
                overlay_handler,
                slot,
            }
        }
    }

    impl<P, M, B> Element<ClientState> for CharacterSlotPreview<P, M, B>
    where
        P: Path<ClientState, CharacterInformation, false>,
        M: Path<ClientState, Option<usize>>,
        B: Path<ClientState, Option<usize>>,
    {
        type LayoutInfo = BaseLayoutInfo;

        fn create_layout_info(
            &mut self,
            _: &State<ClientState>,
            store: ElementStoreMut,
            resolvers: &mut dyn Resolvers<ClientState>,
        ) -> Self::LayoutInfo {
            with_single_resolver(resolvers, |resolver| {
                let area = resolver.with_height(180.0);

                self.overlay_handler.set_position_size(
                    ScreenPosition {
                        left: area.left,
                        top: area.top,
                    },
                    ScreenSize {
                        width: area.width,
                        height: area.height,
                    },
                    store.get_window_id(),
                );

                Self::LayoutInfo { area }
            })
        }

        fn lay_out<'a>(
            &'a self,
            state: &'a State<ClientState>,
            _: ElementStore<'a>,
            layout_info: &'a Self::LayoutInfo,
            layout: &mut WindowLayout<'a, ClientState>,
        ) {
            if let Some(switch_request) = state.get(&self.switch_request) {
                let is_hoverered = layout_info.area.check().run(layout);

                let background_color = match is_hoverered {
                    true => Color::monochrome_u8(80),
                    false => Color::monochrome_u8(60),
                };
                layout.add_rectangle(
                    layout_info.area,
                    CornerDiameter::uniform(25.0),
                    background_color,
                    Color::rgba_u8(0, 0, 0, 100),
                    ShadowPadding::diagonal(2.0, 5.0),
                );

                if *switch_request == self.slot {
                    layout.add_text(
                        layout_info.area,
                        "Cancel",
                        FontSize(14.0),
                        Color::WHITE,
                        Color::rgb_u8(255, 160, 60),
                        HorizontalAlignment::Center { offset: 0.0, border: 5.0 },
                        VerticalAlignment::Center { offset: 0.0 },
                        OverflowBehavior::Shrink,
                    );

                    if is_hoverered {
                        layout.register_click_handler(MouseButton::Left, &self.click_handler.cancel_switch);
                    }
                } else {
                    layout.add_text(
                        layout_info.area,
                        "Switch slots",
                        FontSize(14.0),
                        Color::WHITE,
                        Color::rgb_u8(255, 160, 60),
                        HorizontalAlignment::Center { offset: 0.0, border: 5.0 },
                        VerticalAlignment::Center { offset: 0.0 },
                        OverflowBehavior::Shrink,
                    );

                    if is_hoverered {
                        layout.register_click_handler(MouseButton::Left, &self.click_handler.request_switch);
                    }
                }

                return;
            }

            if let Some(character_information) = state.try_get(&self.character_information) {
                let is_hoverered = layout_info.area.check().run(layout);

                let background_color = match is_hoverered {
                    true => Color::monochrome_u8(110),
                    false => Color::monochrome_u8(90),
                };
                layout.add_rectangle(
                    layout_info.area,
                    CornerDiameter::uniform(25.0),
                    background_color,
                    Color::rgba_u8(0, 0, 0, 100),
                    ShadowPadding::diagonal(2.0, 5.0),
                );

                layout.add_text(
                    layout_info.area,
                    &character_information.name,
                    FontSize(18.0),
                    Color::rgb_u8(255, 200, 150),
                    Color::rgb_u8(255, 160, 60),
                    HorizontalAlignment::Center { offset: 0.0, border: 5.0 },
                    VerticalAlignment::Top { offset: 0.0 },
                    OverflowBehavior::Shrink,
                );

                layout.add_text(
                    layout_info.area,
                    "Base level",
                    FontSize(14.0),
                    Color::rgb_u8(200, 200, 150),
                    Color::rgb_u8(255, 160, 60),
                    HorizontalAlignment::Left { offset: 5.0, border: 3.0 },
                    VerticalAlignment::Top { offset: 30.0 },
                    OverflowBehavior::Shrink,
                );

                layout.add_text(
                    layout_info.area,
                    self.click_handler
                        .base_level_str
                        .get_str(self.character_information.manually_asserted().base_level(), state),
                    FontSize(14.0),
                    Color::rgb_u8(200, 200, 150),
                    Color::rgb_u8(255, 160, 60),
                    HorizontalAlignment::Left { offset: 5.0, border: 3.0 },
                    VerticalAlignment::Top { offset: 44.0 },
                    OverflowBehavior::Shrink,
                );

                layout.add_text(
                    layout_info.area,
                    "Job level",
                    FontSize(14.0),
                    Color::rgb_u8(200, 200, 150),
                    Color::rgb_u8(255, 160, 60),
                    HorizontalAlignment::Left { offset: 5.0, border: 3.0 },
                    VerticalAlignment::Top { offset: 66.0 },
                    OverflowBehavior::Shrink,
                );

                layout.add_text(
                    layout_info.area,
                    self.click_handler
                        .job_level_str
                        .get_str(self.character_information.manually_asserted().job_level(), state),
                    FontSize(14.0),
                    Color::rgb_u8(200, 200, 150),
                    Color::rgb_u8(255, 160, 60),
                    HorizontalAlignment::Left { offset: 5.0, border: 3.0 },
                    VerticalAlignment::Top { offset: 80.0 },
                    OverflowBehavior::Shrink,
                );

                layout.add_text(
                    layout_info.area,
                    "Map",
                    FontSize(14.0),
                    Color::rgb_u8(200, 200, 150),
                    Color::rgb_u8(255, 160, 60),
                    HorizontalAlignment::Left { offset: 5.0, border: 3.0 },
                    VerticalAlignment::Top { offset: 102.0 },
                    OverflowBehavior::Shrink,
                );

                layout.add_text(
                    layout_info.area,
                    // TODO: Replace with a map name lookup
                    character_information
                        .map_name
                        .strip_suffix(".gat")
                        .unwrap_or(&character_information.map_name),
                    FontSize(14.0),
                    Color::rgb_u8(200, 200, 150),
                    Color::rgb_u8(255, 160, 60),
                    HorizontalAlignment::Left { offset: 5.0, border: 3.0 },
                    VerticalAlignment::Top { offset: 116.0 },
                    OverflowBehavior::Shrink,
                );

                if is_hoverered {
                    layout.register_click_handler(MouseButton::Left, &self.click_handler.select_character);
                    layout.register_click_handler(MouseButton::Right, &self.overlay_handler);

                    {
                        struct PrivateTooltipId;
                        layout.add_tooltip(&character_information.name, PrivateTooltipId.tooltip_id());
                    }
                }
            } else {
                let is_hoverered = layout_info.area.check().run(layout);

                let background_color = match is_hoverered {
                    true => Color::monochrome_u8(55),
                    false => Color::monochrome_u8(40),
                };
                layout.add_rectangle(
                    layout_info.area,
                    CornerDiameter::uniform(25.0),
                    background_color,
                    Color::rgba_u8(0, 0, 0, 100),
                    ShadowPadding::diagonal(2.0, 5.0),
                );

                layout.add_text(
                    layout_info.area,
                    "Create Character",
                    FontSize(14.0),
                    Color::monochrome_u8(85),
                    Color::rgb_u8(255, 160, 60),
                    HorizontalAlignment::Center { offset: 0.0, border: 5.0 },
                    VerticalAlignment::Center { offset: 0.0 },
                    OverflowBehavior::Shrink,
                );

                if is_hoverered {
                    layout.register_click_handler(MouseButton::Left, &self.click_handler.create_character);
                }
            }
        }
    }

    struct PartialEqDisplayStr<T> {
        last_value: Cell<Option<T>>,
        text: UnsafeCell<String>,
    }

    impl<T> PartialEqDisplayStr<T> {
        pub fn new() -> Self {
            Self {
                last_value: Cell::default(),
                text: UnsafeCell::default(),
            }
        }
    }

    impl<T> PartialEqDisplayStr<T>
    where
        T: Copy + PartialEq + Display + 'static,
    {
        fn get_str<'a, P>(&'a self, path: P, state: &'a State<ClientState>) -> &'a str
        where
            P: Path<ClientState, T>,
        {
            let value = state.get(&path);

            let last_value = self.last_value.get();

            if last_value.is_none() || last_value.as_ref().is_some_and(|last| last != value) {
                unsafe { *self.text.get() = value.to_string() };
                self.last_value.set(Some(*value));
            }

            unsafe { self.text.as_ref_unchecked() }
        }
    }

    struct SelectCharacter {
        slot: usize,
    }

    impl ClickHandler<ClientState> for SelectCharacter {
        fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
            queue.queue(InputEvent::SelectCharacter { slot: self.slot });
        }
    }

    struct CreateCharacter {
        slot: usize,
    }

    impl ClickHandler<ClientState> for CreateCharacter {
        fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
            queue.queue(InputEvent::OpenCharacterCreationWindow { slot: self.slot });
        }
    }

    struct CancelSwitch<P> {
        switch_request: P,
    }

    impl<P> ClickHandler<ClientState> for CancelSwitch<P>
    where
        P: Path<ClientState, Option<usize>>,
    {
        fn handle_click(&self, state: &State<ClientState>, _: &mut EventQueue<ClientState>) {
            state.update_value(self.switch_request, None);
        }
    }

    struct RequestSwitch<P> {
        switch_request: P,
        slot: usize,
    }

    impl<P> ClickHandler<ClientState> for RequestSwitch<P>
    where
        P: Path<ClientState, Option<usize>>,
    {
        fn handle_click(&self, state: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
            // We should not be able to get here if there is no switch request, so it's
            // fine to unwrap.
            let origin_slot = state.get(&self.switch_request).unwrap();

            queue.queue(InputEvent::SwitchCharacterSlot {
                origin_slot,
                destination_slot: self.slot,
            });
        }
    }

    pub struct CharacterSlotPreviewHandler<P> {
        select_character: SelectCharacter,
        create_character: CreateCharacter,
        cancel_switch: CancelSwitch<P>,
        request_switch: RequestSwitch<P>,
        base_level_str: PartialEqDisplayStr<i16>,
        job_level_str: PartialEqDisplayStr<i32>,
    }

    impl<P> CharacterSlotPreviewHandler<P>
    where
        P: Path<ClientState, Option<usize>>,
    {
        pub fn new(switch_request: P, slot: usize) -> Self {
            Self {
                select_character: SelectCharacter { slot },
                create_character: CreateCharacter { slot },
                cancel_switch: CancelSwitch { switch_request },
                request_switch: RequestSwitch { switch_request, slot },
                base_level_str: PartialEqDisplayStr::new(),
                job_level_str: PartialEqDisplayStr::new(),
            }
        }
    }
}

/// The design size of the character select (`bg_back1.tga`).
const DESIGN: Design = (997.0, 626.0);
/// Slot cards per page.
const SLOTS_PER_PAGE: usize = 15;

pub struct CharacterSelectionWindow<C, M> {
    character_slots: C,
    switch_request: M,
}

impl<C, M> CharacterSelectionWindow<C, M> {
    pub fn new(characters: C, switch_request: M) -> Self {
        Self {
            character_slots: characters,
            switch_request,
        }
    }
}

impl<C, M> CustomWindow<ClientState> for CharacterSelectionWindow<C, M>
where
    C: Path<ClientState, CharacterSlots>,
    M: Path<ClientState, Option<usize>>,
{
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::CharacterSelection)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        type RowLayoutInfo = (BaseLayoutInfo, BaseLayoutInfo, BaseLayoutInfo, BaseLayoutInfo, BaseLayoutInfo);

        struct CharacterWrapper<C, M> {
            character_slots: C,
            switch_request: M,
            item_boxes: Vec<Box<dyn Element<ClientState, LayoutInfo = RowLayoutInfo>>>,
        }

        impl<C, M> CharacterWrapper<C, M>
        where
            C: Path<ClientState, CharacterSlots>,
            M: Path<ClientState, Option<usize>>,
        {
            fn new(character_slots: C, switch_request: M) -> Self {
                Self {
                    character_slots,
                    switch_request,
                    item_boxes: Vec::new(),
                }
            }

            fn correct_element_size(&mut self, state: &State<ClientState>) {
                let character_slots = state.get(&self.character_slots);
                let slot_count = character_slots.get_slot_count();

                // FIX: Very broken check
                if self.item_boxes.len() != slot_count / 5 {
                    self.item_boxes.clear();

                    for row in 0..slot_count / 5 {
                        let slot = row * 5;
                        let path = self.character_slots;

                        self.item_boxes.push(Box::new(split! {
                            gaps: 10.0,
                            children: (
                                CharacterSlotPreview::new(
                                    path.in_slot(slot),
                                    self.switch_request,
                                    CharacterSlotPreviewHandler::new(self.switch_request, slot),
                                    OverlayHandler::new(slot, self.switch_request, path.in_slot(slot)),
                                    slot,
                                ),
                                CharacterSlotPreview::new(
                                    path.in_slot(slot + 1),
                                    self.switch_request,
                                    CharacterSlotPreviewHandler::new(self.switch_request, slot + 1),
                                    OverlayHandler::new(slot + 1, self.switch_request, path.in_slot(slot + 1)),
                                    slot + 1,
                                ),
                                CharacterSlotPreview::new(
                                    path.in_slot(slot + 2),
                                    self.switch_request,
                                    CharacterSlotPreviewHandler::new(self.switch_request, slot + 2),
                                    OverlayHandler::new(slot + 2, self.switch_request, path.in_slot(slot + 2)),
                                    slot + 2,
                                ),
                                CharacterSlotPreview::new(
                                    path.in_slot(slot + 3),
                                    self.switch_request,
                                    CharacterSlotPreviewHandler::new(self.switch_request, slot + 3),
                                    OverlayHandler::new(slot + 3, self.switch_request, path.in_slot(slot + 3)),
                                    slot + 3,
                                ),
                                CharacterSlotPreview::new(
                                    path.in_slot(slot + 4),
                                    self.switch_request,
                                    CharacterSlotPreviewHandler::new(self.switch_request, slot + 4),
                                    OverlayHandler::new(slot + 4, self.switch_request, path.in_slot(slot + 4)),
                                    slot + 4,
                                ),
                            )
                        }));
                    }
                }
            }
        }

        impl<C, M> Element<ClientState> for CharacterWrapper<C, M>
        where
            C: Path<ClientState, CharacterSlots>,
            M: Path<ClientState, Option<usize>>,
        {
            type LayoutInfo = Vec<RowLayoutInfo>;

            fn create_layout_info(
                &mut self,
                state: &State<ClientState>,
                mut store: ElementStoreMut,
                resolvers: &mut dyn Resolvers<ClientState>,
            ) -> Self::LayoutInfo {
                with_single_resolver(resolvers, |resolver| {
                    self.correct_element_size(state);
                    let (_area, layout_info) = resolver.with_derived(10.0, 0.0, |resolver| {
                        self.item_boxes
                            .iter_mut()
                            .enumerate()
                            .map(|(index, item_box)| item_box.create_layout_info(state, store.child_store(index as u64), resolver))
                            .collect()
                    });

                    layout_info
                })
            }

            fn lay_out<'a>(
                &'a self,
                state: &'a State<ClientState>,
                store: ElementStore<'a>,
                layout_info: &'a Self::LayoutInfo,
                layout: &mut WindowLayout<'a, ClientState>,
            ) {
                layout.with_layer(|layout| {
                    for (index, item_box) in self.item_boxes.iter().enumerate() {
                        item_box.lay_out(state, store.child_store(index as u64), &layout_info[index], layout);
                    }
                });
            }
        }

        // The 2022 character select (select_character_ver3, 997x626): `bg_back1.tga` is the frame, up to 15 slot
        // cards in five columns, the info panel on the right with the Delete / Switch buttons, Game Start, the pager
        // and the close button. The character on each card is drawn from its sprites (`skin::preview`).
        let page = PageState::default();
        let selected = PageState::default();
        let slots = self.character_slots;

        // The slot the info panel and the buttons act on: the clicked one, else the first character.
        // An accepted reserve or cancel rebuilds the list in the exe (0x0081B55B / 0x00821B6B, login sub-mode 7), which
        // drops the selection back to the first character.
        let list_rebuilds = PageState::default();
        let effective = move |state: &ClientState| {
            let seen = client_state().char_delete().follow_safe(state).list_rebuilds;
            if list_rebuilds.get() != seen {
                list_rebuilds.set(seen);
                selected.set(0);
            }
            let count = slots.follow_safe(state).get_slot_count();
            effective_slot(selected.get(), count, |slot| slots.in_slot(slot).follow(state).is_some())
        };
        // The deletion deadline of the character in `slot` (the exe keeps it at character +0x9E).
        let deadline_of = move |state: &ClientState, slot: usize| {
            slots
                .in_slot(slot)
                .follow(state)
                .and_then(|info| client_state().char_delete().follow_safe(state).deadline(info.character_id.0))
        };
        let effective_in = move |state: &State<ClientState>| {
            let count = state.get(&slots).get_slot_count();
            effective_slot(selected.get(), count, |slot| state.try_get(&slots.in_slot(slot)).is_some())
        };

        let cards = std::array::from_fn::<_, SLOTS_PER_PAGE, _>(|index| {
            let x = 10.0 + 157.0 * (index % 5) as f32;
            let y = 21.0 + 195.0 * (index / 5) as f32;
            let slot_of = {
                move || page.get() * SLOTS_PER_PAGE + index
            };
            let exists = {
                move |state: &ClientState| slot_of() < slots.follow_safe(state).get_slot_count()
            };
            let click = {
                move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
                    let slot = slot_of();
                    if slot >= state.get(&slots).get_slot_count() {
                        return;
                    }
                    if state.try_get(&slots.in_slot(slot)).is_some() {
                        selected.set(slot);
                    } else {
                        queue.queue(InputEvent::OpenCharacterCreationWindow { slot });
                    }
                }
            };
            // Right click on a card (UISlotBmpButton OnRBtnUp 0x00560360 -> UINewSelectCharWnd::SendMsg 0x00AA51A0, val2 0xDA)
            // opens the popup: Moving Book / Move / Rename (the items and their gates are in `open_slot_menu`). The exe has no
            // other slot-switch gesture.
            let right_click = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
                let slot = slot_of();
                if slot >= state.get(&slots).get_slot_count() {
                    return;
                }
                if state.try_get(&slots.in_slot(slot)).is_some() {
                    selected.set(slot);
                }
                queue.queue(InputEvent::CharServer(crate::features::char_server::CharServerInput::SlotMenu { slot }));
            };            (
                at(x, y, 161.0, 197.0, skin_button! {
                    recipe: ComputedSelector::new_default({
                        move |state: &ClientState| match (exists(state), slots.in_slot(slot_of()).follow(state).is_some()) {
                            (_, true) => "slot",
                            (true, false) => "slot_empty",
                            _ => "none",
                        }
                    }),
                    event: click,
                    secondary_event: right_click,
                }),
                at(x + 5.0, y + 5.0, 157.0, 195.0, skin_image! {
                    texture: ComputedSelector::new_default({
                        move |state: &ClientState| match effective(state) == Some(slot_of()) {
                            true => "slot_select".to_owned(),
                            false => String::new(),
                        }
                    }),
                }),
                at(x + 5.0, y + 5.0, 157.0, 150.0, skin_character_preview! {
                    key: ComputedSelector::new_default(move |state: &ClientState| {
                        slots.in_slot(slot_of()).follow(state).map(|info| PreviewKey {
                            job: info.job_id.0,
                            female: info.sex == Sex::Female,
                            look: EntityLookData::from_character(info),
                            direction: 0,
                            motion: 0,
                            card: true,
                        })
                    }),
                    foot_margin: 17.0,
                }),
                at(x + 118.0, y + 14.0, 25.0, 25.0, skin_image! {
                    texture: ComputedSelector::new_default(move |state: &ClientState| {
                        slots.in_slot(slot_of()).follow(state).map(|info| format!("jobicon_{}", info.job_id.0)).unwrap_or_default()
                    }),
                }),
                at(x + 6.0, y + 163.5, 149.0, 20.0, skin_text! {
                    text: ComputedSelector::new_default(move |state: &ClientState| {
                        slots.in_slot(slot_of()).follow(state).map(|info| info.name.clone()).unwrap_or_default()
                    }),
                    color: Color::rgb_u8(30, 40, 90),
                    horizontal_alignment: HorizontalAlignment::Center { offset: 0.0, border: 0.0 },
                    font_size: 7.7,
                }),
                // The deletion countdown (0x0055CC3A): MSI 3349 centred on x 79, top y 52 of the card, small font,
                // red while running and blue once the delete is possible.
                at(x, y + 52.0, 158.0, 12.0, skin_text! {
                    text: ComputedSelector::new_default(move |state: &ClientState| {
                        deadline_of(state, slot_of()).map(|deadline| char_delete::countdown(deadline, std::time::Instant::now()).0).unwrap_or_default()
                    }),
                    color: ComputedSelector::new_default(move |state: &ClientState| {
                        match deadline_of(state, slot_of()).is_some_and(|deadline| char_delete::countdown(deadline, std::time::Instant::now()).1) {
                            true => Color::rgb_u8(0, 0, 255),
                            false => Color::rgb_u8(255, 0, 0),
                        }
                    }),
                    horizontal_alignment: HorizontalAlignment::Center { offset: 0.0, border: 0.0 },
                    font_size: 8.0,
                }),
            )
        });

        // The value column of the info panel: map, job, level, exp, hp, sp, str, agi, vit, int, dex, luk.
        let info_rows = std::array::from_fn::<_, 12, _>(|row| {
            at(867.0, 113.0 + 17.0 * row as f32, 112.0, 16.0, skin_text! {
                text: ComputedSelector::new_default(move |state: &ClientState| {
                    let Some(info) = effective(state).and_then(|slot| slots.in_slot(slot).follow(state)) else {
                        return String::new();
                    };
                    match row {
                        0 => strings::map_name(&info.map_name),
                        1 => strings::job_name(info.job_id),
                        2 => info.base_level.to_string(),
                        3 => info.experience.to_string(),
                        4 => info.health_points.to_string(),
                        5 => info.spell_points.to_string(),
                        6 => info.strength.to_string(),
                        7 => info.agility.to_string(),
                        8 => info.vitality.to_string(),
                        9 => info.intelligence.to_string(),
                        10 => info.dexterity.to_string(),
                        _ => info.luck.to_string(),
                    }
                }),
                font_size: 7.6,
            })
        });

        let pages = move |state: &ClientState| slots.follow_safe(state).get_slot_count().div_ceil(SLOTS_PER_PAGE).max(1);
        let previous = {
            move |_: &State<ClientState>, _: &mut EventQueue<ClientState>| page.set(page.get().saturating_sub(1))
        };
        let next = {
            move |state: &State<ClientState>, _: &mut EventQueue<ClientState>| {
                if page.get() + 1 < state.get(&slots).get_slot_count().div_ceil(SLOTS_PER_PAGE) {
                    page.set(page.get() + 1);
                }
            }
        };
        let selected_id = move |state: &State<ClientState>| {
            effective_in(state).and_then(|slot| state.try_get(&slots.in_slot(slot)).map(|info| info.character_id))
        };
        let reserved_in = move |state: &State<ClientState>| {
            selected_id(state).is_some_and(|id| state.get(&client_state().char_delete()).deadline(id.0).is_some())
        };
        // Reservation states of the selected character: none, running, expired (0x00AA6F98..0x00AA709E).
        let selected_deadline = move |state: &ClientState| effective(state).and_then(|slot| deadline_of(state, slot));
        // "Delete reservation" sends 0x0827 at once (0x00AA548C), "Cancel reservation" 0x082B (0x00AA54F3).
        let reserve_or_cancel = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            if let Some(character_id) = selected_id(state) {
                queue.queue(InputEvent::CharDelete(match reserved_in(state) {
                    true => char_delete::CharDeleteInput::Cancel { character_id },
                    false => char_delete::CharDeleteInput::Reserve { character_id },
                }));
            }
        };
        let delete = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            if let Some(character_id) = selected_id(state) {
                queue.queue(InputEvent::CharDelete(char_delete::CharDeleteInput::Delete { character_id }));
            }
        };
        let expired = move |state: &ClientState| selected_deadline(state).is_some_and(|deadline| std::time::Instant::now() > deadline);
        // A character with a reservation cannot enter the game (0x00AA5274).
        let start = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            if let Some(slot) = effective_in(state)
                && !reserved_in(state)
            {
                queue.queue(InputEvent::SelectCharacter { slot });
            }
        };
        let none_selected = ComputedSelector::new_default(move |state: &ClientState| effective(state).is_none());

        let skin_elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1,
            scale: selectors::scale_selector(DESIGN),
            children: (
                cards,
                at(809.0, 26.0, 173.0, 575.0, skin_image! { texture: String::from("slot_info") }),
                info_rows,
                // MSI 3339 "Delete reservation" (0x00AA357E) or, for a reserved character, MSI 3340 "Cancel
                // reservation" (0x00AA37A1), both at 830,322.
                at(830.0, 322.0, 131.0, 24.0, skin_button! {
                    recipe: "info",
                    text: ComputedSelector::new_default(move |state: &ClientState| match selected_deadline(state) {
                        Some(_) => char_delete::CANCEL_RESERVATION.to_owned(),
                        None => strings::lookup(*client_state().interface_settings().language().follow_safe(state), "select.delete"),
                    }),
                    disabled: none_selected,
                    event: reserve_or_cancel,
                }),
                // MSI 3342 "Delete" at 830,351 (0x00AA3B75), shown once the reservation has run out.
                at(830.0, 351.0, 131.0, 24.0, skin_button! {
                    recipe: ComputedSelector::new_default(move |state: &ClientState| if expired(state) { "info" } else { "none" }),
                    text: ComputedSelector::new_default(move |state: &ClientState| match expired(state) {
                        true => char_delete::DELETE.to_owned(),
                        false => String::new(),
                    }),
                    disabled: ComputedSelector::new_default(move |state: &ClientState| !expired(state)),
                    event: delete,
                }),
                at(816.0, 407.0, 165.0, 110.0, skin_button! {
                    recipe: ComputedSelector::new_default(move |state: &ClientState| {
                        if effective(state).is_some() { "gamestart_ready" } else { "gamestart" }
                    }),
                    disabled: ComputedSelector::new_default(move |state: &ClientState| effective(state).is_none()),
                    event: start,
                }),
                at(816.0, 536.0, 150.0, 16.0, skin_text! {
                    text: strings::text("select.list"),
                    color: Color::rgb_u8(40, 60, 90),
                    horizontal_alignment: HorizontalAlignment::Center { offset: 0.0, border: 0.0 },
                    font_size: 8.1,
                }),
                at(830.0, 558.0, 21.0, 28.0, skin_button! {
                    recipe: ComputedSelector::new_default({
                        move |_: &ClientState| if page.get() > 0 { "page_left" } else { "page_left_off" }
                    }),
                    event: previous,
                }),
                at(851.0, 558.0, 88.0, 28.0, skin_text! {
                    text: ComputedSelector::new_default({
                        move |state: &ClientState| format!("{} / {}", page.get() + 1, pages(state))
                    }),
                    horizontal_alignment: HorizontalAlignment::Center { offset: 0.0, border: 0.0 },
                }),
                at(939.0, 558.0, 21.0, 28.0, skin_button! {
                    recipe: ComputedSelector::new_default({
                        move |state: &ClientState| if page.get() + 1 < pages(state) { "page_right" } else { "page_right_off" }
                    }),
                    event: next,
                }),
                at(945.0, 5.0, 17.0, 18.0, skin_button! {
                    recipe: "select_close",
                    event: InputEvent::ConfirmLogOutCharacter,
                }),
            ),
        };

        window! {
            title: "Select Character",
            class: Self::window_class(),
            theme: InterfaceThemeType::Menu,
            frame: selectors::frame_unless(recipe::SELECT, |front_end| front_end.creation_open),
            title_height: selectors::sized(theme().window().title_height(), 0.0, DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, DESIGN),
            minimum_width: selectors::sized(900.0, DESIGN.0, DESIGN),
            maximum_width: selectors::sized(900.0, DESIGN.0, DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), DESIGN.1, DESIGN),
            // The first layout of a centered window uses this height.
            maximum_height: selectors::sized(theme().window().maximum_height(), DESIGN.1, DESIGN),
            elements: either! {
                selector: selectors::is_original(),
                on_true: either! {
                    selector: selectors::hidden(|front_end| front_end.creation_open),
                    on_true: (),
                    on_false: skin_elements,
                },
                on_false: (
                    fragment! {
                        gaps: 8.0,
                        children: (
                            CharacterWrapper::new(self.character_slots, self.switch_request),
                            button! {
                                text: client_state().localization().log_out_button_text(),
                                event: InputEvent::LogOutCharacter,
                            },
                        ),
                    },
                ),
            },
        }
    }
}

/// The slot the info panel acts on: `selected` when it has a character, else the first character.
fn effective_slot(selected: usize, count: usize, filled: impl Fn(usize) -> bool) -> Option<usize> {
    match filled(selected) {
        true => Some(selected),
        false => (0..count).find(|&slot| filled(slot)),
    }
}
