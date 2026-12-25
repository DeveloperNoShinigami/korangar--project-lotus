//! Events of the bank (`NetworkEvent::Bank`).

#[derive(Debug)]
pub enum BankEvent {
    /// 0x09B7: the bank window opens.
    Opened,
    /// 0x09B9: the bank window closes.
    Closed,
    /// 0x09A6: the bank balance.
    Balance { money: i64, reason: u16 },
    /// 0x09A8: the result of a deposit (`reason` 0 = success); `zeny` is the zeny left on the character.
    Deposit { reason: u16, money: i64, zeny: i32 },
    /// 0x09AA: the result of a withdrawal (`reason` 0 = success).
    Withdraw { reason: u16, money: i64, zeny: i32 },
}
