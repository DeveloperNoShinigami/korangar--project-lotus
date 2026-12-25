//! Events of the styling shop and the dress room (`NetworkEvent::Stylist`).

#[derive(Debug)]
pub enum StylistEvent {
    /// 0x0A47: the answer to a style buy (`flag` 0 = success).
    Result { flag: u8 },
    /// 0x0A02: the dress room opens (`view` 1) or closes (0).
    DressRoom { view: u16 },
}
