use ragnarok_packets::{EquipPosition, HotbarSlot};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ItemSource {
    Inventory,
    Equipment { position: EquipPosition },
    /// A row of the NPC shop list (`buy`: the dealer's items, else the own items it buys).
    ShopList { buy: bool, row: usize },
    /// A row of the shop basket.
    ShopCart { buy: bool, row: usize },
    /// A slot of the swap equipment panel (equip switch, 0x0A97..0x0A9D).
    EquipSwitch { position: EquipPosition },
    /// A row of the Kafra storage window (`UIItemStoreWnd`).
    Storage,
    /// A cell of the cart window (`UIMerchantItemWnd`, window 0x28).
    Cart,
    /// A cell of the vending item list (`UIMerchantMirrorItemWnd` 0x2A / 0xAF / 0xB3).
    VendMirror,
    /// The stall setup window (`UIMerchantShopMakeWnd` 0x29 / 0xAE).
    VendMake,
    /// A row of another player's shop (`UIMerchantItemShopWnd` 0x2B / 0xB1).
    VendShop { row: usize },
    /// A row of the purchase / sell list (`UIMerchantItemPurchaseWnd` 0x2C / 0xB2).
    VendPurchase { row: usize },
    /// A cell of the own shop (`UIMerchantItemMyShopWnd` 0x2D / 0xB0).
    VendMyShop,
    /// The RODEX compose window: its item slots, or the window as a drop target (`UIRodexComposeWnd`).
    Rodex,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkillSource {
    SkillTree,
    Hotbar { slot: HotbarSlot },
}
