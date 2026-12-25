//! Bank packets of the map server (w4-r23-cash-bank-misc).

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::NetworkEvent;

use crate::BankEvent;

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|_: BankOpenedPacket| NetworkEvent::Bank(BankEvent::Opened))?;
    packet_handler.register(|_: BankClosedPacket| NetworkEvent::Bank(BankEvent::Closed))?;
    packet_handler.register(|packet: BankBalancePacket| {
        NetworkEvent::Bank(BankEvent::Balance {
            money: packet.money,
            reason: packet.reason,
        })
    })?;
    packet_handler.register(|packet: BankDepositResultPacket| {
        NetworkEvent::Bank(BankEvent::Deposit {
            reason: packet.reason,
            money: packet.money,
            zeny: packet.balance,
        })
    })?;
    packet_handler.register(|packet: BankWithdrawResultPacket| {
        NetworkEvent::Bank(BankEvent::Withdraw {
            reason: packet.reason,
            money: packet.money,
            zeny: packet.balance,
        })
    })?;

    Ok(())
}
