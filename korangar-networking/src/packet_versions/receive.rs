//! Framing of the incoming byte stream (R1, packet-length resilience).
//!
//! A TCP read can contain any number of packets, the last one possibly cut off. [`process_received`] hands the
//! packets to the packet handler one by one. When a packet has no handler (or its handler failed) the old code
//! threw away the *rest of the read*, so one unknown packet could swallow packets that matter (a death notice,
//! an inventory change). The packet length table makes the framing independent of the handlers: a packet that is
//! in the table is stepped over by its length, fixed or taken from the `u16` size at offset 2. Only a packet the
//! table does not know leaves the framing without a way forward, and then the rest of the read is dropped as before.

use ragnarok_bytes::ByteReader;
use ragnarok_bytes::encoding::UTF_8;
use ragnarok_packets::handler::{HandlerResult, PacketCallback, PacketHandler};

use crate::event::{NetworkEvent, NetworkEventList};
use crate::packet_lengths_20220406::LENGTHS;

/// Size of the receive buffer. A Ragnarok Online packet is at most `u16::MAX` bytes long, so one packet always
/// fits.
pub(crate) const RECEIVE_BUFFER_SIZE: usize = 1 << 16;

/// Length of a packet according to the length table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketLength {
    /// Total size in bytes, including the two header bytes.
    Fixed(usize),
    /// The total size is the little-endian `u16` at offset 2.
    Variable,
}

/// What can be said about a packet that has no handler, from the bytes that start with its header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnhandledPacket {
    /// The whole packet is in the buffer and can be skipped as `length` bytes.
    Skippable { header: u16, length: usize },
    /// The table knows the packet but the buffer holds only a part of it.
    Incomplete { header: u16 },
    /// The packet is not in the table (or announces an impossible size): the framing is lost.
    NoLength { header: u16 },
}

/// Why a read was (partly) dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DropReason {
    /// A packet that is not in the length table: the position of the next packet is unknown.
    NoLength,
    /// The buffer is full and still holds no complete packet.
    BufferFull,
}

/// Result of [`process_received`].
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Processed {
    /// Bytes kept at the start of the buffer (the tail of a cut-off packet), to be completed by the next read.
    pub carried: usize,
    /// Number of packets stepped over by length (no handler, or a handler that failed).
    pub skipped_packets: usize,
    /// Set when the rest of the read had to be dropped: header of the packet where this happened, how many bytes
    /// were dropped and why.
    pub dropped: Option<(u16, usize, DropReason)>,
}

fn lookup(table: &[(u16, i16)], header: u16) -> Option<PacketLength> {
    let index = table.binary_search_by_key(&header, |&(candidate, _)| candidate).ok()?;

    match table[index].1 {
        -1 => Some(PacketLength::Variable),
        length if length >= 2 => Some(PacketLength::Fixed(length as usize)),
        _ => None,
    }
}

/// Length of a server packet in the 20220406 table, if the table has it.
pub fn packet_length(header: u16) -> Option<PacketLength> {
    lookup(LENGTHS, header)
}

fn classify(table: &[(u16, i16)], bytes: &[u8]) -> UnhandledPacket {
    let &[low, high, ..] = bytes else {
        return UnhandledPacket::Incomplete { header: 0 };
    };
    let header = u16::from_le_bytes([low, high]);

    match lookup(table, header) {
        None => UnhandledPacket::NoLength { header },
        Some(PacketLength::Fixed(length)) => match bytes.len() >= length {
            true => UnhandledPacket::Skippable { header, length },
            false => UnhandledPacket::Incomplete { header },
        },
        Some(PacketLength::Variable) => match bytes {
            [_, _, size_low, size_high, ..] => {
                let length = usize::from(u16::from_le_bytes([*size_low, *size_high]));

                // A size below the 4 header bytes cannot be right.
                if length < 4 {
                    return UnhandledPacket::NoLength { header };
                }

                match bytes.len() >= length {
                    true => UnhandledPacket::Skippable { header, length },
                    false => UnhandledPacket::Incomplete { header },
                }
            }
            _ => UnhandledPacket::Incomplete { header },
        },
    }
}

/// Classifies a packet without handler, starting at `bytes[0]`, with the 20220406 length table. Used by the
/// packet callback to tell a skipped packet from an unknown one.
pub fn describe_unhandled_packet(bytes: &[u8]) -> UnhandledPacket {
    classify(LENGTHS, bytes)
}

enum Step {
    Advance(usize),
    CutOff,
    Unhandled,
}

/// Processes `buffer[..filled]`: every complete packet goes to the handler, the events are appended to
/// `events`. See the module documentation for what happens to packets without handler and to cut-off packets.
pub(crate) fn process_received<Callback>(
    packet_handler: &mut PacketHandler<NetworkEventList, Callback>,
    table: &[(u16, i16)],
    buffer: &mut [u8],
    filled: usize,
    events: &mut Vec<NetworkEvent>,
) -> Processed
where
    Callback: PacketCallback,
{
    let mut processed = Processed::default();
    let mut offset = 0;

    while offset < filled {
        let step = {
            let mut byte_reader = ByteReader::without_metadata(&buffer[offset..filled]);
            byte_reader.set_encoding(UTF_8);

            match packet_handler.process_one(&mut byte_reader) {
                HandlerResult::Ok(packet_events) => {
                    events.extend(packet_events.0);
                    Step::Advance(byte_reader.get_offset())
                }
                HandlerResult::PacketCutOff => Step::CutOff,
                // The handler already reported the packet to the packet callback.
                HandlerResult::UnhandledPacket | HandlerResult::InternalError(..) => Step::Unhandled,
            }
        };

        match step {
            Step::Advance(length) => offset += length,
            Step::CutOff => break,
            Step::Unhandled => match classify(table, &buffer[offset..filled]) {
                UnhandledPacket::Skippable { length, .. } => {
                    processed.skipped_packets += 1;
                    offset += length;
                }
                UnhandledPacket::Incomplete { .. } => break,
                UnhandledPacket::NoLength { header } => {
                    processed.dropped = Some((header, filled - offset, DropReason::NoLength));
                    return processed;
                }
            },
        }
    }

    // Everything before `offset` is done. What is left is the beginning of a packet that has not fully arrived.
    let tail = filled - offset;

    if tail == 0 {
        return processed;
    }

    if offset == 0 && filled == buffer.len() {
        // The buffer is full and holds no complete packet; waiting would block the connection.
        let header = classify(table, &buffer[..filled]);
        let header = match header {
            UnhandledPacket::Skippable { header, .. } | UnhandledPacket::Incomplete { header } | UnhandledPacket::NoLength { header } => header,
        };

        processed.dropped = Some((header, tail, DropReason::BufferFull));
        return processed;
    }

    buffer.copy_within(offset..filled, 0);
    processed.carried = tail;
    processed
}

#[cfg(test)]
mod tests {
    use ragnarok_packets::handler::{NoPacketCallback, PacketHandler};
    use ragnarok_packets::{DisplayEmotionPacket, EntityId, LoginFailedPacket};

    use super::*;

    /// Test table: header 0x7001 is 6 bytes, 0x7002 is variable, 0x7003 is 8 bytes, 0x0081 is 3 bytes.
    const TABLE: &[(u16, i16)] = &[(0x0081, 3), (0x7001, 6), (0x7002, -1), (0x7003, 8)];

    fn handler() -> PacketHandler<NetworkEventList, NoPacketCallback> {
        let mut handler = PacketHandler::<NetworkEventList, NoPacketCallback>::with_callback(NoPacketCallback);
        handler
            .register(|packet: DisplayEmotionPacket| NetworkEvent::DisplayEmotion {
                entity_id: packet.entity_id,
                emotion: packet.emotion,
            })
            .expect("emotion handler registers once");
        handler
            .register(|_: LoginFailedPacket| NetworkEvent::LoggedOut)
            .expect("login failed handler registers once");
        handler
    }

    /// `DisplayEmotionPacket` (0x00C0): 2 header + 4 entity + 1 emotion bytes.
    fn emotion(entity: u32, emotion: u8) -> Vec<u8> {
        let mut bytes = vec![0xC0, 0x00];
        bytes.extend(entity.to_le_bytes());
        bytes.push(emotion);
        bytes
    }

    fn fixed_unhandled() -> Vec<u8> {
        vec![0x01, 0x70, 1, 2, 3, 4]
    }

    fn variable_unhandled(payload: usize) -> Vec<u8> {
        let mut bytes = vec![0x02, 0x70];
        bytes.extend(((payload + 4) as u16).to_le_bytes());
        bytes.extend(std::iter::repeat_n(0xAB, payload));
        bytes
    }

    /// Copies `data` into a buffer of `capacity` bytes and runs [`process_received`].
    fn run(handler: &mut PacketHandler<NetworkEventList, NoPacketCallback>, capacity: usize, data: &[u8]) -> (Processed, Vec<NetworkEvent>, Vec<u8>) {
        let mut buffer = vec![0u8; capacity];
        buffer[..data.len()].copy_from_slice(data);
        let mut events = Vec::new();
        let processed = process_received(handler, TABLE, &mut buffer, data.len(), &mut events);
        (processed, events, buffer)
    }

    fn emotions(events: &[NetworkEvent]) -> Vec<(u32, u8)> {
        events
            .iter()
            .filter_map(|event| match event {
                NetworkEvent::DisplayEmotion { entity_id, emotion } => Some((entity_id.0, *emotion)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn fixed_length_packet_without_handler_is_skipped() {
        let mut data = fixed_unhandled();
        data.extend(emotion(7, 3));

        let (processed, events, _) = run(&mut handler(), 64, &data);

        assert_eq!(processed, Processed {
            carried: 0,
            skipped_packets: 1,
            dropped: None
        });
        assert_eq!(emotions(&events), vec![(7, 3)]);
    }

    #[test]
    fn variable_length_packet_is_skipped_by_its_size_field() {
        let mut data = variable_unhandled(10);
        data.extend(emotion(8, 4));

        let (processed, events, _) = run(&mut handler(), 64, &data);

        assert_eq!(processed.skipped_packets, 1);
        assert_eq!(processed.dropped, None);
        assert_eq!(processed.carried, 0);
        assert_eq!(emotions(&events), vec![(8, 4)]);
    }

    #[test]
    fn packets_back_to_back_are_all_processed() {
        let mut data = emotion(1, 1);
        data.extend(fixed_unhandled());
        data.extend(variable_unhandled(0));
        data.extend(emotion(2, 2));
        data.extend(variable_unhandled(30));
        data.extend(emotion(3, 3));

        let (processed, events, _) = run(&mut handler(), 256, &data);

        assert_eq!(processed.skipped_packets, 3);
        assert_eq!(processed.dropped, None);
        assert_eq!(processed.carried, 0);
        assert_eq!(emotions(&events), vec![(1, 1), (2, 2), (3, 3)]);
    }

    #[test]
    fn cut_off_fixed_packet_keeps_its_tail_until_it_is_completed() {
        let mut handler = handler();
        let packet = fixed_unhandled();

        // The first read ends in the middle of the unhandled packet.
        let (processed, events, buffer) = run(&mut handler, 64, &packet[..4]);
        assert_eq!(processed, Processed {
            carried: 4,
            skipped_packets: 0,
            dropped: None
        });
        assert!(events.is_empty());
        assert_eq!(&buffer[..4], &packet[..4]);

        // The next read completes it and brings a packet that has a handler.
        let mut data = packet.clone();
        data.extend(emotion(9, 5));
        let (processed, events, _) = run(&mut handler, 64, &data);
        assert_eq!(processed.skipped_packets, 1);
        assert_eq!(processed.carried, 0);
        assert_eq!(emotions(&events), vec![(9, 5)]);
    }

    #[test]
    fn cut_off_after_complete_packets_moves_the_tail_to_the_front() {
        let mut data = emotion(1, 1);
        let tail_start = data.len();
        data.extend(variable_unhandled(20));
        let cut = data.len() - 5;

        let (processed, events, buffer) = run(&mut handler(), 128, &data[..cut]);

        assert_eq!(processed.carried, cut - tail_start);
        assert_eq!(processed.dropped, None);
        assert_eq!(emotions(&events), vec![(1, 1)]);
        assert_eq!(&buffer[..processed.carried], &data[tail_start..cut]);
    }

    #[test]
    fn header_or_size_field_cut_off_is_kept() {
        let data = [0x02, 0x70, 0x20];

        let (processed, events, _) = run(&mut handler(), 16, &data);
        assert_eq!(processed.carried, 3);
        assert!(events.is_empty());

        let (processed, _, _) = run(&mut handler(), 16, &[0x02]);
        assert_eq!(processed.carried, 1);
    }

    #[test]
    fn cut_off_handled_packet_is_completed_by_the_next_read() {
        let mut handler = handler();
        let packet = emotion(5, 6);

        let (processed, events, buffer) = run(&mut handler, 64, &packet[..4]);
        assert_eq!(processed.carried, 4);
        assert!(events.is_empty());

        // The caller continues reading behind the carried bytes. The state of the previous read must not leak
        // into this one: after the packet is complete nothing is carried any more.
        let mut data = buffer[..4].to_vec();
        data.extend(&packet[4..]);
        data.extend(emotion(6, 7));
        let (processed, events, _) = run(&mut handler, 64, &data);

        assert_eq!(processed, Processed::default());
        assert_eq!(emotions(&events), vec![(5, 6), (6, 7)]);
    }

    #[test]
    fn packet_missing_from_the_table_drops_the_rest_but_keeps_earlier_events() {
        let mut data = emotion(1, 1);
        // 0x7FFF is neither handled nor in the table.
        data.extend([0xFF, 0x7F, 0, 0, 0, 0]);
        // A packet that would be skippable, and one with a handler, behind the unknown one.
        data.extend(fixed_unhandled());
        data.extend(emotion(2, 2));

        let (processed, events, _) = run(&mut handler(), 128, &data);

        assert_eq!(processed.carried, 0);
        assert_eq!(processed.skipped_packets, 0);
        assert_eq!(processed.dropped, Some((0x7FFF, data.len() - 7, DropReason::NoLength)));
        assert_eq!(emotions(&events), vec![(1, 1)]);
    }

    #[test]
    fn variable_packet_with_impossible_size_drops_the_rest() {
        let mut data = vec![0x02, 0x70, 0x02, 0x00];
        data.extend(emotion(1, 1));

        let (processed, events, _) = run(&mut handler(), 64, &data);

        assert_eq!(processed.dropped, Some((0x7002, data.len(), DropReason::NoLength)));
        assert_eq!(processed.carried, 0);
        assert!(events.is_empty());
    }

    #[test]
    fn packet_whose_handler_fails_is_skipped_by_length() {
        // 0x0081 with a reason value that does not exist: the handler reports an error. The table says the
        // packet is 3 bytes long, so the packet behind it survives.
        let mut data = vec![0x81, 0x00, 0x77];
        data.extend(emotion(4, 8));

        let (processed, events, _) = run(&mut handler(), 64, &data);

        assert_eq!(processed.skipped_packets, 1);
        assert_eq!(processed.dropped, None);
        assert_eq!(emotions(&events), vec![(4, 8)]);
    }

    #[test]
    fn full_buffer_without_a_complete_packet_is_dropped() {
        // The size field announces 100 bytes but the whole buffer (16 bytes) is already full.
        let mut data = vec![0x02, 0x70, 100, 0];
        data.extend([0u8; 12]);

        let (processed, _, _) = run(&mut handler(), 16, &data);

        assert_eq!(processed.dropped, Some((0x7002, 16, DropReason::BufferFull)));
        assert_eq!(processed.carried, 0);
    }

    #[test]
    fn classify_reports_skippable_incomplete_and_unknown() {
        assert_eq!(classify(TABLE, &[0x01, 0x70, 0, 0, 0, 0, 9]), UnhandledPacket::Skippable { header: 0x7001, length: 6 });
        assert_eq!(classify(TABLE, &[0x01, 0x70, 0, 0]), UnhandledPacket::Incomplete { header: 0x7001 });
        assert_eq!(classify(TABLE, &[0x02, 0x70, 5, 0, 1]), UnhandledPacket::Skippable { header: 0x7002, length: 5 });
        assert_eq!(classify(TABLE, &[0x02, 0x70, 9, 0, 1]), UnhandledPacket::Incomplete { header: 0x7002 });
        assert_eq!(classify(TABLE, &[0x34, 0x12, 0, 0]), UnhandledPacket::NoLength { header: 0x1234 });
        assert_eq!(classify(TABLE, &[0x01]), UnhandledPacket::Incomplete { header: 0 });
    }

    #[test]
    fn length_table_is_sorted_and_usable() {
        assert!(LENGTHS.windows(2).all(|pair| pair[0].0 < pair[1].0), "table must be sorted by header without duplicates");
        assert!(LENGTHS.iter().all(|&(_, length)| length == -1 || length >= 2), "invalid length in the table");
    }

    #[test]
    fn length_table_knows_the_ids_of_the_k003_report() {
        // Item throw acknowledgement, party member health, the account id packet, accessible map names.
        assert_eq!(packet_length(0x00AF), Some(PacketLength::Fixed(6)));
        assert_eq!(packet_length(0x080E), Some(PacketLength::Fixed(14)));
        assert_eq!(packet_length(0x0283), Some(PacketLength::Fixed(6)));
        assert_eq!(packet_length(0x0840), Some(PacketLength::Variable));
        assert_eq!(packet_length(0xFFFF), None);
        assert_eq!(describe_unhandled_packet(&[0xAF, 0x00, 1, 0, 2, 0]), UnhandledPacket::Skippable { header: 0x00AF, length: 6 });
    }

    #[test]
    fn entity_id_roundtrip_of_the_test_packet() {
        // Guards the helper above against an accidental change of the packet layout.
        let mut handler = handler();
        let (_, events, _) = run(&mut handler, 32, &emotion(0x0102_0304, 9));

        assert!(matches!(events.as_slice(), [NetworkEvent::DisplayEmotion { entity_id: EntityId(0x0102_0304), emotion: 9 }]));
    }

    // ------------------------------------------------------------------ real handlers and the real length table

    use crate::{NetworkingSystem, SupportedPacketVersion};

    #[derive(Clone, Copy, Debug)]
    enum Server {
        Login,
        Character,
        Map,
    }

    fn real_handler(server: Server) -> PacketHandler<NetworkEventList, NoPacketCallback> {
        let result = match server {
            Server::Login => NetworkingSystem::create_login_server_packet_handler(NoPacketCallback, SupportedPacketVersion::_20220406),
            Server::Character => NetworkingSystem::create_character_server_packet_handler(NoPacketCallback, SupportedPacketVersion::_20220406),
            Server::Map => NetworkingSystem::create_map_server_packet_handler(NoPacketCallback, SupportedPacketVersion::_20220406),
        };
        result.expect("the handlers register without duplicates")
    }

    fn run_real(server: Server, data: &[u8]) -> (Processed, Vec<NetworkEvent>) {
        let mut handler = real_handler(server);
        let mut buffer = vec![0u8; 4096];
        buffer[..data.len()].copy_from_slice(data);
        let mut events = Vec::new();
        let processed = process_received(&mut handler, LENGTHS, &mut buffer, data.len(), &mut events);
        (processed, events)
    }

    #[test]
    fn item_throw_ack_removes_the_item_and_the_rest_of_the_read_survives() {
        // 0x00AF <index>.W <amount>.W, followed by an emotion packet.
        let mut data = vec![0xAF, 0x00, 0x07, 0x00, 0x05, 0x00];
        data.extend(emotion(11, 2));

        let (processed, events) = run_real(Server::Map, &data);

        assert_eq!(processed, Processed::default());
        assert!(matches!(&events[..], [
            NetworkEvent::InventoryItemRemoved { amount: 5, index, .. },
            NetworkEvent::DisplayEmotion { emotion: 2, .. },
        ] if index.0 == 5));
    }

    #[test]
    fn party_health_and_account_id_packets_are_parsed_without_events() {
        // 0x080E <account id>.L <hp>.L <max hp>.L and 0x0283 <account id>.L, then an emotion packet.
        let mut data = vec![0x0E, 0x08];
        data.extend([1, 0, 0, 0, 10, 0, 0, 0, 20, 0, 0, 0]);
        data.extend([0x83, 0x02, 1, 0, 0, 0]);
        data.extend(emotion(12, 3));

        let (processed, events) = run_real(Server::Map, &data);

        assert_eq!(processed, Processed::default(), "both packets must have a handler (not be skipped)");
        assert_eq!(emotions(&events), vec![(12, 3)]);
    }

    /// Packets whose handler cannot be fed with a zeroed payload because the payload itself decides how long the
    /// packet is, so the check below does not apply to them.
    const ZERO_PAYLOAD_EXCEPTIONS: &[(u16, &str)] = &[(0x00BE, "the status id selects the width of the value (`UpdateStatPacket3` reads it as `#[length(3)]`)")];

    /// Total sizes tried for variable length packets: handlers of variable packets either consume the size field's
    /// worth of bytes or are a fixed struct (or driven by a count in the payload) that only fits one exact size.
    fn variable_sizes() -> impl Iterator<Item = usize> {
        (8..=160).chain([200, 300, 500])
    }

    /// For every packet of the length table, on each server: a packet of the length the table gives (fixed), or of
    /// some plausible size (variable), with a zeroed payload, must be consumed completely (by its handler or by the
    /// length table), so a sentinel packet behind it is still read. This catches a packet struct that is shorter or
    /// longer than the packet the server sends (found 0x013B this way).
    #[test]
    fn every_packet_of_the_length_table_keeps_the_stream_aligned() {
        let mut misaligned = Vec::new();

        for server in [Server::Login, Server::Character, Server::Map] {
            let (sentinel, sentinel_header): (Vec<u8>, u16) = match server {
                Server::Map => (emotion(99, 1), 0x00C0),
                _ => (vec![0x81, 0x00, 0x01], 0x0081),
            };

            for &(header, length) in LENGTHS {
                if header == sentinel_header || ZERO_PAYLOAD_EXCEPTIONS.iter().any(|&(excepted, _)| excepted == header) {
                    continue;
                }

                let sizes: Vec<usize> = if length == -1 { variable_sizes().collect() } else { vec![length as usize] };
                let mut last = None;

                let aligned = sizes.iter().any(|&total| {
                    let mut data = vec![0u8; total];
                    data[..2].copy_from_slice(&header.to_le_bytes());
                    if length == -1 {
                        data[2..4].copy_from_slice(&(total as u16).to_le_bytes());
                    }
                    data.extend(&sentinel);

                    // A size field below the fixed part of a packet makes the generated reader of some packets
                    // underflow (ragnarok-macros `repeating_remaining`); such a size is no alignment evidence.
                    let Ok((processed, events)) = std::panic::catch_unwind(|| run_real(server, &data)) else {
                        last = Some((total, "panicked".to_owned()));
                        return false;
                    };
                    let sentinel_seen = match server {
                        Server::Map => events.iter().any(|event| matches!(event, NetworkEvent::DisplayEmotion { emotion: 1, .. })),
                        Server::Login => events.iter().any(|event| matches!(event, NetworkEvent::LoginServerConnectionFailed { .. })),
                        Server::Character => events.iter().any(|event| matches!(event, NetworkEvent::CharacterServerConnectionFailed { .. })),
                    };
                    last = Some((total, format!("{processed:?}")));

                    sentinel_seen && processed.dropped.is_none() && processed.carried == 0
                });

                if !aligned {
                    misaligned.push(format!("{server:?} 0x{header:04X} (table length {length}), last try {last:?}"));
                }
            }
        }

        assert!(misaligned.is_empty(), "packets that leave the stream misaligned:
{}", misaligned.join("
"));
    }
}
