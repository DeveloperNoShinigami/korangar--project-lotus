//! The original client's resource manager (kro_c1.exe CResMgr): which files are resources, the `data\resnametable.txt`
//! lookup every resource goes through (CResMgr::Get 0x500D00), and the load-failure report (0x5008E0). The exe values are
//! read from `data\korangar\exe\map_load.ron`; the file next to the sources holds the originals and their addresses.

use std::collections::{HashMap, HashSet};

use ragnarok_formats::resource_name_table::ResourceNameTable;
use serde::Deserialize;

pub(super) const EXE_PATH: &str = "data\\korangar\\exe\\map_load.ron";
const ORIGINAL: &str = include_str!("../../../archive/data/korangar/exe/map_load.ron");

#[derive(Debug, Deserialize)]
pub struct ResourceExe {
    /// Extension (lowercase, without the dot) -> directory below `data\`.
    pub resource_types: HashMap<String, String>,
    pub report_skip_extension: String,
    pub report_title: String,
    pub report_color: (u8, u8, u8),
}

impl ResourceExe {
    pub fn original() -> Self {
        ron::from_str(ORIGINAL).expect("data/korangar/exe/map_load.ron parses")
    }

    /// The file when it parses, else the original values.
    pub fn parse_or_original(bytes: Option<Vec<u8>>) -> Self {
        bytes
            .and_then(|bytes| ron::from_str(&String::from_utf8_lossy(&bytes)).ok())
            .unwrap_or_else(Self::original)
    }
}

/// `resnametable.txt` and the exe table, read once the archives are loaded.
pub(super) struct Resources {
    pub names: ResourceNameTable,
    pub exe: ResourceExe,
}

impl Resources {
    /// The requested name and its type directory of `data\<directory><name>`, when the extension is a resource type
    /// (the text after the last `.`, 0x506FB0, looked up at 0x500B60).
    fn split<'a>(&'a self, path: &'a str) -> Option<(&'a str, &'a str)> {
        let rest = strip_prefix_ignore_case(path, "data\\")?;
        let (_, extension) = rest.rsplit_once('.')?;
        let directory = self.exe.resource_types.get(&extension.to_ascii_lowercase())?;
        let name = strip_prefix_ignore_case(rest, directory)?;
        Some((name, directory))
    }

    /// The directory in front of the name the client opens, unless it already starts with it (0x5016F0, strncmp).
    fn full_name(directory: &str, name: &str) -> String {
        match name.starts_with(directory) {
            true => name.to_owned(),
            false => format!("{directory}{name}"),
        }
    }

    /// The `data\` path the client opens for `path` when `resnametable.txt` has a row for its name.
    pub fn resolve(&self, path: &str) -> Option<String> {
        let (name, directory) = self.split(path)?;
        let target = self.names.redirect(name)?;
        Some(format!("data\\{}", Self::full_name(directory, target)))
    }

    /// (requested name, full path below `data\`) of the report for `path`; `None` when the exe gives none (no resource
    /// type, or a `.ebm` full path).
    pub fn report(&self, path: &str) -> Option<(String, String)> {
        let (name, directory) = self.split(path)?;
        let full = Self::full_name(directory, &self.names.resolve(name));
        let skipped = full
            .rfind('.')
            .is_some_and(|dot| full[dot..].eq_ignore_ascii_case(&self.exe.report_skip_extension));
        (!skipped).then(|| (name.to_owned(), full))
    }
}

/// Reports not shown yet, and the full paths reported so far (0x5008E0 keeps them in a tree: once per full path).
#[derive(Default)]
pub(super) struct Reports {
    pub reported: HashSet<String>,
    pub lines: Vec<String>,
}

fn strip_prefix_ignore_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    text.get(..prefix.len())
        .filter(|head| head.eq_ignore_ascii_case(prefix))
        .map(|_| &text[prefix.len()..])
}

#[cfg(test)]
mod tests {
    use super::ResourceExe;

    /// The shipped file holds the exe's values.
    #[test]
    fn original_values() {
        let exe = ResourceExe::original();

        assert_eq!(exe.report_title, "Resource File Loading fail");
        assert_eq!(exe.report_skip_extension, ".ebm");
        assert_eq!(exe.report_color, (255, 0, 0));

        let types = [
            ("act", "sprite\\"),
            ("rma", "model\\"),
            ("gat", ""),
            ("tga", "texture\\"),
            ("jpg", "texture\\"),
            ("png", "texture\\"),
            ("bmp", "texture\\"),
            ("gif", "texture\\"),
            ("ebm", "..\\_tmpEmblem\\"),
            ("str", "texture\\effect\\"),
            ("gnd", ""),
            ("imf", "imf\\"),
            ("rsx", "model\\"),
            ("gr2", "model\\3dmob\\"),
            ("rsm", "model\\"),
            ("rsm2", "model\\"),
            ("pal", "palette\\"),
            ("spr", "sprite\\"),
            ("wav", "wav\\"),
            ("rsw", ""),
        ];
        assert_eq!(exe.resource_types.len(), types.len());
        for (extension, directory) in types {
            assert_eq!(exe.resource_types.get(extension).map(String::as_str), Some(directory), "{extension}");
        }
    }
}
