mod receive;
mod v20220406;
pub mod version_20220406;

pub use self::receive::{PacketLength, UnhandledPacket, describe_unhandled_packet, packet_length};
pub(crate) use self::receive::{RECEIVE_BUFFER_SIZE, process_received};

/// All supported packet versions.
#[derive(Debug, Clone, Copy)]
pub enum SupportedPacketVersion {
    _20220406,
}
