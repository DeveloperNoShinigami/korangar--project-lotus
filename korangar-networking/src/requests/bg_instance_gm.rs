//! Senders of the battleground / instance / GM packets (w4-r27-bg-instance-gm). The GM senders exist so the packets can be
//! sent; rAthena answers them only for accounts with the matching permission.

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::*;

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

macro_rules! sender {
    ($(#[$meta:meta])* $name:ident($($arg:ident: $type:ty),*) => $packet:expr) => {
        $(#[$meta])*
        pub fn $name(&mut self, $($arg: $type),*) -> Result<(), NotConnectedError> {
            match self.map_server_packet_version()? {
                SupportedPacketVersion::_20220406 => self.send_map_server_packet($packet),
            }
        }
    };
}

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    sender!(/// 0x00C1 (`/who`).
        request_user_count() => UserCountRequestPacket::default());
    sender!(/// 0x020F (`/pvpinfo`).
        request_pvp_info(character_id: u32, account_id: u32) => PvpInfoRequestPacket::new(character_id, account_id));
    sender!(/// 0x02CF command 3 (the exe's destroy button): destroys the memorial dungeon of the party.
        destroy_instance(command: u32) => MemorialDungeonCommandPacket::new(command));
    sender!(/// 0x08D7: applies for the battleground queue (1 solo, 2 party, 4 guild).
        bg_queue_apply(queue_type: u16, battleground: String) => BattlegroundQueueApplyPacket::new(queue_type, battleground));
    sender!(/// 0x08DA: leaves the battleground queue.
        bg_queue_cancel(battleground: String) => BattlegroundQueueCancelPacket::new(battleground));
    sender!(/// 0x08E0: accepts (1) or declines (0) the ready battle.
        bg_queue_begin_ack(result: u8, battleground: String, game_name: String) => BattlegroundBeginAckPacket::new(result, battleground, game_name));
    sender!(/// 0x090A: asks the queue position.
        bg_queue_state(battleground: String) => BattlegroundQueueStatePacket::new(battleground));
    sender!(/// 0x0A6C: asks the account ids of the players around a cell.
        request_players_in_range(position: TilePosition, radius: i8) => PlayersInRangeRequestPacket::new(position, radius));
    sender!(/// 0x0A56: reports one account id (macro reporter OK button).
        macro_report(account_id: u32) => MacroReportRequestPacket::new(account_id));
    sender!(/// 0x0254: the Star Gladiator feel place (0 sun, 1 moon, 2 star).
        feel_save_ok(place: u8) => FeelSaveOkPacket::new(place));
    sender!(/// 0x01F7: answer to the adoption confirmation.
        adopt_answer(account_id: u32, character_id: u32, accepted: bool) => JoinBabyPacket::new(account_id, character_id, accepted as u32));
    sender!(/// 0x00CE (`/killall`, GM).
        gm_kick_all() => GmKickAllPacket::default());
    sender!(/// 0x0198 (`/changemaptype`, GM).
        gm_change_map_type(position: TilePosition, cell_type: u16) => GmChangeMapTypePacket::new(position, cell_type));
    sender!(/// 0x019D (`/hide`, GM).
        gm_hide() => GmHidePacket::new(0));
    sender!(/// 0x01BB (`/shift`, GM).
        gm_shift(name: String) => GmShiftPacket::new(name));
    sender!(/// 0x01BA (`/remove`, GM).
        gm_remove(name: String) => GmRemovePacket::new(name));
    sender!(/// 0x01BD (`/recall`, GM).
        gm_recall(name: String) => GmRecallPacket::new(name));
    sender!(/// 0x01BC (`/recall`, GM, by account name).
        gm_recall_by_account(name: String) => GmRecallByAccountPacket::new(name));
    sender!(/// 0x0842 (GM menu recall).
        gm_recall_sso(account_id: u32) => GmRecallSsoPacket::new(account_id));
    sender!(/// 0x0843 (GM menu remove).
        gm_remove_sso(account_id: u32) => GmRemoveSsoPacket::new(account_id));
    sender!(/// 0x01DF: asks the account name of an account id (GM menu).
        gm_request_account_name(account_id: u32) => GmRequestAccountNamePacket::new(account_id));
    sender!(/// 0x0212 (`/rc`, GM).
        gm_rc(name: String) => GmRcPacket::new(name));
    sender!(/// 0x0213 (`/check`, GM).
        gm_check(name: String) => GmCheckPacket::new(name));
    sender!(/// 0x09CE (`/item`, `/monster`, GM).
        gm_item_monster(name: String) => GmItemMonsterPacket::new(name));
}

