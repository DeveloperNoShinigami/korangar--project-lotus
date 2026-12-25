//! The chat-prohibit record store of the client (player-info singleton 0x1133C50, vector at +0x6F4 of 0x54-byte
//! records) and its file `ProhibitionLog.gd` (current directory). Exe facts: work/phase2/exe-facts/player-menu.md
//! (add 0x874590, erase 0x874F50, count 0x875630, loader 0x87F300).
//!
//! The file is read once at process start (0x859646 via WinMain), an add appends a record to the vector and rewrites the
//! file with the old tail kept, an erase touches the vector only (the record comes back at the next start), and the
//! record count of a target is keyed by the selected character-server name.

use std::path::Path;

/// One record: the vector element (0x54 bytes) without the stack garbage behind the two names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProhibitRecord {
    /// +0x00: the target account id the GM aligned (erase matches on this).
    pub gid: u32,
    /// +0x04: actor +0x110 of the target in view (the count matches on this); equal to `gid` for every record the client makes.
    pub actor_id: u32,
    /// +0x08: the typed minutes, not clamped.
    pub value: u32,
    /// +0x0C: (year << 16) | (month << 8) | day of the local clock.
    pub date: u32,
    /// +0x10: (hour << 16) | (minute << 8) | second of the local clock.
    pub time: u32,
    /// +0x14: the target's name.
    pub target_name: String,
    /// +0x34: the name of the character server selected at login.
    pub server_name: String,
}

/// The outcome of an erase (0x874F50): which of the three messages the exe shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Erase {
    /// 0x874F82: no record of this account.
    Missing,
    /// 0x874F86: the newest record has more minutes than the value taken off.
    Shorter,
    /// 0x874F95: the newest record was removed.
    Done,
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    /// 0x4F91C0: a read past the end fails and leaves the target as it was (the loader ignores that).
    fn u32(&mut self) -> Option<u32> {
        let (head, tail) = self.0.split_first_chunk::<4>()?;
        self.0 = tail;
        Some(u32::from_le_bytes(*head))
    }

    /// `length` bytes up to the first NUL, as text (the record fields are 32-byte C strings).
    fn string(&mut self, length: u32) -> Option<String> {
        let (head, tail) = self.0.split_at_checked(length as usize)?;
        self.0 = tail;
        let end = head.iter().position(|&byte| byte == 0).unwrap_or(head.len());
        Some(String::from_utf8_lossy(&head[..end]).into_owned())
    }
}

/// 0x87F300: the records of a file, in file order. A count <= 0 (signed) is empty; a file that ends early gives the
/// records read so far (the exe would carry stale stack values into the last one).
pub fn parse(bytes: &[u8]) -> Vec<ProhibitRecord> {
    let mut reader = Reader(bytes);
    let count = reader.u32().map_or(0, |count| count as i32);
    let mut records = Vec::new();
    for _ in 0..count.max(0) {
        let Some(record) = read_record(&mut reader) else {
            break;
        };
        records.push(record);
    }
    records
}

fn read_record(reader: &mut Reader) -> Option<ProhibitRecord> {
    let length = reader.u32()?;
    let target_name = reader.string(length)?;
    let length = reader.u32()?;
    let server_name = reader.string(length)?;
    Some(ProhibitRecord {
        gid: reader.u32()?,
        actor_id: reader.u32()?,
        value: reader.u32()?,
        date: reader.u32()?,
        time: reader.u32()?,
        target_name,
        server_name,
    })
}

/// One record as the file holds it (0x87489A-0x87498D): length + name + NUL twice, then gid, actor id, value, date, time.
pub fn encode(record: &ProhibitRecord) -> Vec<u8> {
    let mut bytes = Vec::new();
    for name in [&record.target_name, &record.server_name] {
        bytes.extend_from_slice(&(name.len() as u32 + 1).to_le_bytes());
        bytes.extend_from_slice(name.as_bytes());
        bytes.push(0);
    }
    for value in [record.gid, record.actor_id, record.value, record.date, record.time] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

/// The file after an add (0x87480C-0x87498D): `old` is the current content (empty when there is none), the count grows
/// by one and the old records stay byte for byte.
pub fn appended(old: &[u8], record: &ProhibitRecord) -> Vec<u8> {
    let (count, tail) = match old.split_first_chunk::<4>() {
        Some((head, tail)) => (u32::from_le_bytes(*head), tail),
        None => (0, &[][..]),
    };
    let mut bytes = (count.wrapping_add(1)).to_le_bytes().to_vec();
    bytes.extend_from_slice(tail);
    bytes.extend_from_slice(&encode(record));
    bytes
}

/// 0x8745FD..: (date, time) of the local clock in the packing of the record.
pub fn local_time_packed() -> (u32, u32) {
    use chrono::{Datelike, Timelike};

    let now = chrono::Local::now();
    (
        (now.year() as u32) << 16 | now.month() << 8 | now.day(),
        now.hour() << 16 | now.minute() << 8 | now.second(),
    )
}

/// 0x875630: the records of `actor_id` on this server; the caller answers -1 itself when the actor is not in view.
pub fn count(records: &[ProhibitRecord], server_name: &str, actor_id: u32) -> usize {
    records
        .iter()
        .filter(|record| record.server_name == server_name && record.actor_id == actor_id)
        .count()
}

/// 0x874F50: the newest record of `gid` (any server) goes when its value is not above `value` (unsigned).
pub fn erase(records: &mut Vec<ProhibitRecord>, gid: u32, value: u32) -> Erase {
    let Some(position) = records.iter().rposition(|record| record.gid == gid) else {
        return Erase::Missing;
    };
    match records[position].value <= value {
        true => {
            records.remove(position);
            Erase::Done
        }
        false => Erase::Shorter,
    }
}

/// `<current directory>` + the file name of the exe table (0x87476F GetCurrentDirectoryA, the "\data" step is a no-op).
pub fn path(file_name: &str) -> std::path::PathBuf {
    let mut path = std::env::current_dir().unwrap_or_default().into_os_string();
    path.push(file_name);
    path.into()
}

/// 0x87F300: the records of the file, none when it cannot be read.
pub fn load(path: &Path) -> Vec<ProhibitRecord> {
    std::fs::read(path).map(|bytes| parse(&bytes)).unwrap_or_default()
}

/// 0x874754-0x874929: the file after an add; a failed write is not noticed (0x87485A does not check the open).
pub fn append_to_file(path: &Path, record: &ProhibitRecord) {
    let old = std::fs::read(path).unwrap_or_default();
    let _ = std::fs::write(path, appended(&old, record));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(gid: u32, value: u32, server: &str) -> ProhibitRecord {
        ProhibitRecord {
            gid,
            actor_id: gid,
            value,
            date: 0x07EA_0A0E,
            time: 0x000D_0509,
            target_name: "Alice".to_owned(),
            server_name: server.to_owned(),
        }
    }

    #[test]
    fn file_bytes_are_the_documented_example() {
        // player-menu.md: one record (Alice, Lotus, 150000, value 30, 2026-10-14 13:05:09), 44 bytes.
        let mut alice = record(150000, 30, "Lotus");
        alice.date = (2026 << 16) | (10 << 8) | 14;
        alice.time = (13 << 16) | (5 << 8) | 9;
        let expected: Vec<u8> = [
            &[1, 0, 0, 0][..],
            &[6, 0, 0, 0, b'A', b'l', b'i', b'c', b'e', 0],
            &[6, 0, 0, 0, b'L', b'o', b't', b'u', b's', 0],
            &[0xF0, 0x49, 0x02, 0x00],
            &[0xF0, 0x49, 0x02, 0x00],
            &[0x1E, 0, 0, 0],
            &[0x0E, 0x0A, 0xEA, 0x07],
            &[0x09, 0x05, 0x0D, 0x00],
        ]
        .concat();
        assert_eq!(expected.len(), 44);
        assert_eq!(appended(&[], &alice), expected);
        assert_eq!(parse(&expected), vec![alice]);
    }

    #[test]
    fn an_add_keeps_the_old_tail_and_counts_one_more() {
        let first = appended(&[], &record(1, 5, "S"));
        let both = appended(&first, &record(2, 6, "S"));
        assert_eq!(both[..4], [2, 0, 0, 0]);
        assert_eq!(both[4..first.len()], first[4..]);
        assert_eq!(parse(&both).iter().map(|record| record.gid).collect::<Vec<_>>(), [1, 2]);
    }

    #[test]
    fn loader_edge_cases() {
        assert!(parse(&[]).is_empty());
        // count <= 0 (signed) is empty.
        assert!(parse(&[0xFF, 0xFF, 0xFF, 0xFF, 1, 2, 3]).is_empty());
        // a file that ends inside a record gives the records before it.
        let bytes = appended(&appended(&[], &record(1, 5, "S")), &record(2, 6, "S"));
        assert_eq!(parse(&bytes[..bytes.len() - 3]).len(), 1);
    }

    #[test]
    fn count_is_keyed_by_the_server_name_and_the_actor() {
        let records = vec![record(7, 1, "A"), record(7, 2, "A"), record(7, 3, "B"), record(8, 1, "A")];
        assert_eq!(count(&records, "A", 7), 2);
        assert_eq!(count(&records, "B", 7), 1);
        assert_eq!(count(&records, "C", 7), 0);
    }

    #[test]
    fn erase_takes_the_newest_record_of_any_server() {
        let mut records = vec![record(7, 30, "A"), record(8, 5, "A"), record(7, 10, "B")];
        // newest of gid 7 has 10 minutes: 5 is shorter, nothing goes.
        assert_eq!(erase(&mut records, 7, 5), Erase::Shorter);
        assert_eq!(records.len(), 3);
        assert_eq!(erase(&mut records, 7, 10), Erase::Done);
        assert_eq!(records.iter().map(|record| (record.gid, record.value)).collect::<Vec<_>>(), [(7, 30), (8, 5)]);
        assert_eq!(erase(&mut records, 9, 99), Erase::Missing);
    }

    #[test]
    fn packed_clock_fields() {
        let (date, time) = local_time_packed();
        let (month, day) = ((date >> 8) & 0xFF, date & 0xFF);
        assert!((1..=12).contains(&month) && (1..=31).contains(&day) && date >> 16 >= 2024);
        assert!((time >> 16) < 24 && ((time >> 8) & 0xFF) < 60 && (time & 0xFF) < 61);
    }
}
