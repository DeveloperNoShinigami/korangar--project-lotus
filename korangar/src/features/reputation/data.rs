//! The reputation tables of CReputeMgr (LoadReputeInfoData 0x8FC740): `data\contentdata\repute\reputeinfodata.bson`
//! (root "reputeInfo", parser 0x8F3BC0) and `reputegroupdata.bson` (root "ReputeGroup", parser 0x8F3320). The exe reads
//! only these two files (the ReputeData.lub loader has no callers).

use std::sync::OnceLock;

use korangar_loaders::FileLoader;

use crate::loaders::GameFileLoader;

/// One info map node (+0x18 Name, +0x30 MaxPoint_Positive, +0x38 MaxPoint_Negative, +0x40 Invisible).
#[derive(Clone, Debug, PartialEq)]
pub struct ReputeInfo {
    pub id: u64,
    pub name: String,
    pub max_positive: i64,
    pub max_negative: i64,
    /// 0x8FB750: "VISIBLE_TRUE" 0, "VISIBLE_FALSE" 1, anything else 2.
    pub invisible: u8,
}

/// One group map node (+0x18 Name, +0x30 ReputeList); the file's "ID" field is not read.
#[derive(Clone, Debug, PartialEq)]
pub struct ReputeGroup {
    pub id: u64,
    pub name: String,
    pub list: Vec<u64>,
}

/// Both maps in key order (std::map).
#[derive(Default, Debug)]
pub struct ReputeData {
    pub infos: Vec<ReputeInfo>,
    pub groups: Vec<ReputeGroup>,
}

impl ReputeData {
    pub fn info(&self, id: u64) -> Option<&ReputeInfo> {
        self.infos.iter().find(|info| info.id == id)
    }
}

static DATA: OnceLock<ReputeData> = OnceLock::new();

/// The tables, loaded on first use; a missing or broken file leaves both empty ("Failed : LoadReputeInfoData").
pub fn data(loader: &GameFileLoader) -> &'static ReputeData {
    DATA.get_or_init(|| {
        let file = |name: &str| loader.get(&format!("data\\contentdata\\repute\\{name}")).ok();
        let (Some(info), Some(group)) = (file("reputeinfodata.bson"), file("reputegroupdata.bson")) else {
            return ReputeData::default();
        };
        parse(&info, &group).unwrap_or_default()
    })
}

#[derive(Debug)]
enum Value {
    Text(String),
    Integer(i64),
    Document(Vec<(String, Value)>),
    Other,
}

impl Value {
    fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Document(entries) => entries.iter().find(|(name, _)| name == key).map(|(_, value)| value),
            _ => None,
        }
    }
}

fn read_document(bytes: &[u8]) -> Option<Vec<(String, Value)>> {
    let size = i32::from_le_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
    let body = bytes.get(4..size.checked_sub(1)?)?;
    let mut entries = Vec::new();
    let mut at = 0;
    while at < body.len() {
        let kind = body[at];
        let key_end = at + 1 + body[at + 1..].iter().position(|byte| *byte == 0)?;
        let key = String::from_utf8_lossy(&body[at + 1..key_end]).into_owned();
        let value = &body[key_end + 1..];
        let (value, length) = match kind {
            0x02 => {
                let length = i32::from_le_bytes(value.get(..4)?.try_into().ok()?) as usize;
                let text = value.get(4..4 + length.checked_sub(1)?)?;
                (Value::Text(String::from_utf8_lossy(text).into_owned()), 4 + length)
            }
            0x03 | 0x04 => {
                let length = i32::from_le_bytes(value.get(..4)?.try_into().ok()?) as usize;
                (Value::Document(read_document(value.get(..length)?)?), length)
            }
            0x10 => (Value::Integer(i32::from_le_bytes(value.get(..4)?.try_into().ok()?) as i64), 4),
            0x12 => (Value::Integer(i64::from_le_bytes(value.get(..8)?.try_into().ok()?)), 8),
            0x01 | 0x09 | 0x11 => (Value::Other, 8),
            0x08 => (Value::Other, 1),
            0x0A => (Value::Other, 0),
            _ => return None,
        };
        entries.push((key, value));
        at = key_end + 1 + length;
    }
    Some(entries)
}

/// Both files; any missing key, wrong type or duplicate fails the whole load like the exe.
fn parse(info: &[u8], group: &[u8]) -> Option<ReputeData> {
    let info = Value::Document(read_document(info)?);
    let group = Value::Document(read_document(group)?);
    let mut data = ReputeData::default();

    let Value::Document(entries) = info.get("reputeInfo")? else { return None };
    for (key, entry) in entries {
        let id = key.parse::<u64>().ok()?;
        let integer = |name| match entry.get(name)? {
            Value::Integer(value) => Some(*value),
            _ => None,
        };
        let Value::Text(name) = entry.get("Name")? else { return None };
        let Value::Text(invisible) = entry.get("Invisible")? else { return None };
        if data.info(id).is_some() {
            return None;
        }
        data.infos.push(ReputeInfo {
            id,
            name: name.clone(),
            max_positive: integer("MaxPoint_Positive")?,
            max_negative: integer("MaxPoint_Negative")?,
            invisible: match invisible.as_str() {
                "VISIBLE_TRUE" => 0,
                "VISIBLE_FALSE" => 1,
                _ => 2,
            },
        });
    }

    let Value::Document(entries) = group.get("ReputeGroup")? else { return None };
    for (key, entry) in entries {
        let id = key.parse::<u64>().ok()?;
        let Value::Text(name) = entry.get("Name")? else { return None };
        let Value::Document(list) = entry.get("ReputeList")? else { return None };
        let list = list
            .iter()
            .map(|(_, value)| match value {
                Value::Integer(value) => Some(*value as u64),
                _ => None,
            })
            .collect::<Option<Vec<u64>>>()?;
        if data.groups.iter().any(|group| group.name == *name || group.id == id) {
            return None;
        }
        data.groups.push(ReputeGroup { id, name: name.clone(), list });
    }

    data.infos.sort_by_key(|info| info.id);
    data.groups.sort_by_key(|group| group.id);
    Some(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document(entries: &[(u8, &str, Vec<u8>)]) -> Vec<u8> {
        let mut body = Vec::new();
        for (kind, key, value) in entries {
            body.push(*kind);
            body.extend_from_slice(key.as_bytes());
            body.push(0);
            body.extend_from_slice(value);
        }
        let mut out = ((body.len() + 5) as i32).to_le_bytes().to_vec();
        out.extend(body);
        out.push(0);
        out
    }

    fn text(value: &str) -> Vec<u8> {
        let mut out = ((value.len() + 1) as i32).to_le_bytes().to_vec();
        out.extend_from_slice(value.as_bytes());
        out.push(0);
        out
    }

    #[test]
    fn reads_the_shipped_layout() {
        let orc = document(&[
            (2, "Name", text("Orc Village")),
            (0x10, "MaxPoint_Positive", 3000i32.to_le_bytes().to_vec()),
            (0x10, "MaxPoint_Negative", 3000i32.to_le_bytes().to_vec()),
            (2, "Invisible", text("VISIBLE_EXIST")),
        ]);
        let info = document(&[(3, "reputeInfo", document(&[(3, "1", orc)]))]);
        let list = document(&[(0x10, "0", 1i32.to_le_bytes().to_vec())]);
        let friends = document(&[(2, "ID", text("MonsterGroup1")), (2, "Name", text("Friends")), (4, "ReputeList", list)]);
        let group = document(&[(3, "ReputeGroup", document(&[(3, "1", friends)]))]);

        let data = parse(&info, &group).unwrap();
        assert_eq!(data.infos, vec![ReputeInfo {
            id: 1,
            name: "Orc Village".into(),
            max_positive: 3000,
            max_negative: 3000,
            invisible: 2,
        }]);
        assert_eq!(data.groups, vec![ReputeGroup {
            id: 1,
            name: "Friends".into(),
            list: vec![1],
        }]);
        // A missing key fails the load.
        let broken = document(&[(3, "reputeInfo", document(&[(3, "1", document(&[(2, "Name", text("x"))]))]))]);
        assert!(parse(&broken, &group).is_none());
    }
}
