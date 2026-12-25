//! The player's own RO client folder. The original game's files are not part of this repository: the files listed in
//! `archive\data\korangar\client_files.ron` are read (or made) from the client folder, and nothing else of it is served.
//!
//! The folder comes from the `KORANGAR_CLIENT_DIR` environment variable, else from the first line of
//! `client/client_dir.txt`.
mod derive;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use encoding_rs::{EUC_KR, UTF_8, WINDOWS_1252};
use serde::Deserialize;

use self::derive::Make;
use super::Archive;

pub(crate) const ENVIRONMENT_VARIABLE: &str = "KORANGAR_CLIENT_DIR";
pub(crate) const SETTINGS_FILE: &str = "client/client_dir.txt";
const MANIFEST: &str = include_str!("../../../../archive/data/korangar/client_files.ron");

/// Sources with this prefix are read from the GRFs (`data.grf` / `rdata.grf`), not from a loose file.
const GRF_PREFIX: &str = "grf:";

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Entry {
    /// The path the client asks for.
    pub path: String,
    /// How the bytes are made from the sources; without it they are the bytes of the one source.
    #[serde(default)]
    pub make: Option<Make>,
    /// The files of the client folder the bytes come from.
    #[serde(default)]
    pub from: Vec<Source>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Source {
    pub file: String,
    pub size: u64,
    pub sha256: String,
}

fn parse_manifest(text: &str) -> Result<Vec<Entry>, ron::error::SpannedError> {
    ron::Options::default()
        .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
        .from_str(text)
}

/// The client folder of the settings (it may not exist).
pub(crate) fn client_dir() -> Option<PathBuf> {
    let from_environment = std::env::var(ENVIRONMENT_VARIABLE).ok();
    let setting = from_environment
        .filter(|value| !value.trim().is_empty())
        .map(String::into_bytes)
        .or_else(|| std::fs::read(SETTINGS_FILE).ok())?;
    folder_setting(&setting)
}

/// The folder on the first line of a setting: UTF-8, or UTF-16 with a byte order mark (PowerShell's `echo >`).
fn folder_setting(bytes: &[u8]) -> Option<PathBuf> {
    // `decode` follows a byte order mark and removes it.
    let (text, ..) = UTF_8.decode(bytes);
    let folder = text.lines().next()?.trim().trim_matches('"');
    (!folder.is_empty()).then(|| PathBuf::from(folder))
}

/// The file of `relative` (backslash separated) below `folder`. The Korean folder names are either written as such or,
/// when the client was unpacked without the Korean code page, as their CP949 bytes read as Windows-1252 / Latin-1.
pub(crate) fn resolve(folder: &Path, relative: &str) -> Option<PathBuf> {
    let mut path = folder.to_path_buf();
    for name in relative.split('\\') {
        let mut candidate = path.join(name);
        if !candidate.exists() && !name.is_ascii() {
            let bytes = EUC_KR.encode(name).0;
            let latin1: String = bytes.iter().map(|&byte| char::from(byte)).collect();
            candidate = [WINDOWS_1252.decode(&bytes).0.into_owned(), latin1]
                .iter()
                .map(|alias| path.join(alias))
                .find(|alias| alias.exists())?;
        }
        path = candidate;
    }
    path.is_file().then_some(path)
}

pub struct ClientArchive {
    folder: Option<PathBuf>,
    /// Lowercase path to entry, only for entries whose sources are all present.
    entries: HashMap<String, Entry>,
    /// The sources read from the GRFs.
    grf_files: HashMap<String, Vec<u8>>,
    /// The sources that were not found, without duplicates, in manifest order.
    missing: Vec<String>,
    /// Sources already compared with the manifest.
    checked: Mutex<HashSet<String>>,
}

impl ClientArchive {
    pub(crate) fn new(folder: Option<PathBuf>, grf_lookup: impl Fn(&str) -> Option<Vec<u8>>) -> Self {
        match parse_manifest(MANIFEST) {
            Ok(manifest) => Self::from_entries(manifest, folder, grf_lookup),
            Err(error) => {
                eprintln!("[client files] client_files.ron is damaged: {error}");
                Self::from_entries(Vec::new(), folder, grf_lookup)
            }
        }
    }

    fn from_entries(manifest: Vec<Entry>, folder: Option<PathBuf>, grf_lookup: impl Fn(&str) -> Option<Vec<u8>>) -> Self {
        let mut archive = Self {
            folder,
            entries: HashMap::new(),
            grf_files: HashMap::new(),
            missing: Vec::new(),
            checked: Mutex::default(),
        };

        for entry in manifest {
            let mut complete = true;
            for source in &entry.from {
                let found = match source.file.strip_prefix(GRF_PREFIX) {
                    Some(path) => {
                        if !archive.grf_files.contains_key(&source.file)
                            && let Some(bytes) = grf_lookup(&path.to_lowercase())
                        {
                            archive.grf_files.insert(source.file.clone(), bytes);
                        }
                        archive.grf_files.contains_key(&source.file)
                    }
                    None => archive.folder.as_deref().and_then(|folder| resolve(folder, &source.file)).is_some(),
                };
                if !found {
                    complete = false;
                    if !archive.missing.contains(&source.file) {
                        archive.missing.push(source.file.clone());
                    }
                }
            }
            if complete {
                archive.entries.insert(entry.path.to_lowercase(), entry);
            }
        }

        archive
    }

    /// Adds a file the client needs that is not there (a GRF).
    pub(crate) fn report_missing(&mut self, file: String) {
        self.missing.insert(0, file);
    }

    /// The message for the player when listed files are not there.
    pub(crate) fn missing_message(&self) -> Option<String> {
        if self.missing.is_empty() {
            return None;
        }

        let folder = match &self.folder {
            None => "The Ragnarok Online client folder is not set.".to_owned(),
            Some(folder) if !folder.is_dir() => format!("The Ragnarok Online client folder does not exist:\n{}", folder.display()),
            Some(folder) => format!("Files are missing in the Ragnarok Online client folder:\n{}", folder.display()),
        };
        const SHOWN: usize = 12;
        let mut files: Vec<&str> = self.missing.iter().take(SHOWN).map(String::as_str).collect();
        let more = format!("... and {} more", self.missing.len().saturating_sub(SHOWN));
        if self.missing.len() > SHOWN {
            files.push(&more);
        }

        Some(format!(
            "{folder}\n\nSet it with the {ENVIRONMENT_VARIABLE} environment variable, or write the folder into {} (next to the \
             other client settings). The files needed, from a 2022 kRO client and the English translation project \
             github.com/llchrisll/ROenglishRE, are described in the README section \"Game files you need\".\n\nMissing ({}):\n{}",
            SETTINGS_FILE,
            self.missing.len(),
            files.join("\n")
        ))
    }

    /// The bytes of a source. A file that differs from the listed one is used, with a warning.
    fn read_source(&self, source: &Source) -> Option<Vec<u8>> {
        let bytes = match source.file.starts_with(GRF_PREFIX) {
            true => self.grf_files.get(&source.file)?.clone(),
            false => std::fs::read(resolve(self.folder.as_deref()?, &source.file)?).ok()?,
        };

        if self.checked.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(source.file.clone())
            && (bytes.len() as u64 != source.size || sha256(&bytes) != source.sha256)
        {
            eprintln!(
                "[client files] warning: {} differs from the client version Korangar was made with ({} bytes, expected {}); using it",
                source.file,
                bytes.len(),
                source.size
            );
        }

        Some(bytes)
    }
}

impl Archive for ClientArchive {
    /// Without GRF sources; the game file loader uses [`ClientArchive::new`].
    fn from_path(path: &Path) -> Self {
        Self::new(Some(path.to_path_buf()), |_| None)
    }

    fn file_exists(&self, asset_path: &str) -> bool {
        self.entries.contains_key(asset_path)
    }

    fn get_file_by_path(&self, asset_path: &str) -> Option<Vec<u8>> {
        let entry = self.entries.get(asset_path)?;
        let Some(make) = &entry.make else {
            return self.read_source(entry.from.first()?);
        };
        let sources = entry.from.iter().map(|source| self.read_source(source)).collect::<Option<Vec<_>>>()?;
        derive::make(make, sources)
    }

    fn get_files_with_extension(&self, files: &mut Vec<String>, extensions: &[&str]) {
        files.extend(
            self.entries
                .keys()
                .filter(|file_name| extensions.iter().any(|extension| file_name.ends_with(extension)))
                .cloned(),
        );
    }

    fn hash(&self, hasher: &mut blake3::Hasher) {
        let mut paths: Vec<&String> = self.entries.keys().collect();
        paths.sort();
        for path in paths {
            hasher.update(path.as_bytes());
            for source in &self.entries[path].from {
                hasher.update(source.sha256.as_bytes());
                // Size and time are enough to notice another file; its bytes are read when it is used.
                let metadata = self
                    .folder
                    .as_deref()
                    .and_then(|folder| resolve(folder, &source.file))
                    .and_then(|file| file.metadata().ok());
                if let Some(metadata) = metadata {
                    hasher.update(&metadata.len().to_le_bytes());
                    if let Ok(age) = metadata.modified().unwrap_or(std::time::UNIX_EPOCH).duration_since(std::time::UNIX_EPOCH) {
                        hasher.update(&age.as_nanos().to_le_bytes());
                    }
                }
            }
        }
    }
}

/// A file of the client folder outside the game file loader (fonts, the costume list): only loose sources, no GRF.
pub(crate) fn client_file(path: &str) -> Option<Vec<u8>> {
    static FILES: OnceLock<ClientArchive> = OnceLock::new();
    FILES
        .get_or_init(|| ClientArchive::new(client_dir(), |_| None))
        .get_file_by_path(path)
}

/// Shows the message of [`ClientArchive::missing_message`]; ends the program when it cannot run without the files.
pub(crate) fn show_client_files_problem(message: &str, fatal: bool) {
    eprintln!("[client files] {message}");
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK, MessageBoxW};

        let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
        // SAFETY: both strings are terminated and outlive the call.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                wide(message).as_ptr(),
                wide("Korangar: original client files").as_ptr(),
                MB_OK | MB_ICONWARNING,
            );
        }
    }
    if fatal {
        std::process::exit(1);
    }
}

/// The client folder of the tests that need original files; None (with a message) when it is not set.
#[cfg(test)]
pub(crate) fn test_client_dir() -> Option<PathBuf> {
    let folder = client_dir().filter(|folder| folder.is_dir());
    if folder.is_none() {
        eprintln!("SKIPPED: set {ENVIRONMENT_VARIABLE} to an RO client folder to run this test");
    }
    folder
}

/// A file of the GRFs of the tests' client folder.
#[cfg(test)]
pub(crate) fn test_grf_file(path: &str) -> Option<Vec<u8>> {
    use super::native::NativeArchive;

    static GRFS: OnceLock<Vec<NativeArchive>> = OnceLock::new();
    let folder = test_client_dir()?;
    GRFS.get_or_init(|| {
        ["data.grf", "rdata.grf"]
            .iter()
            .map(|name| folder.join(name))
            .filter(|file| file.is_file())
            .map(|file| NativeArchive::from_path(&file))
            .collect()
    })
    .iter()
    .find_map(|grf| grf.get_file_by_path(&path.to_lowercase()))
}

/// The client archive of the tests.
#[cfg(test)]
pub(crate) fn test_archive() -> Option<ClientArchive> {
    let folder = test_client_dir()?;
    Some(ClientArchive::new(Some(folder), test_grf_file))
}

/// SHA-256 (FIPS 180-4) as lowercase hex.
// ponytail: here because no dependency of the client has it; use the `sha2` crate if one ever does.
pub(crate) fn sha256(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01,
        0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc,
        0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147,
        0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08,
        0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
        0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let full = data.len() / 64 * 64;
    let mut tail = data[full..].to_vec();
    tail.push(0x80);
    tail.resize((tail.len() + 8).div_ceil(64) * 64 - 8, 0);
    tail.extend((data.len() as u64 * 8).to_be_bytes());

    for block in data[..full].chunks_exact(64).chain(tail.chunks_exact(64)) {
        let mut w = [0u32; 64];
        for (word, bytes) in w.iter_mut().zip(block.chunks_exact(4)) {
            *word = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let t1 = h.wrapping_add(s1).wrapping_add((e & f) ^ (!e & g)).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let t2 = s0.wrapping_add((a & b) ^ (a & c) ^ (b & c));
            [h, g, f, e, d, c, b, a] = [g, f, e, d.wrapping_add(t1), c, b, a, t1.wrapping_add(t2)];
        }
        for (value, add) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *value = value.wrapping_add(add);
        }
    }

    state.iter().map(|value| format!("{value:08x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder under the temporary directory, one per test.
    fn folder(tag: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("korangar-client-files-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn write(folder: &Path, relative: &str, bytes: &[u8]) {
        let path = folder.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    const LIST: &str = r#"[
        (path: "data\\A.txt", from: [(file: "data\\a.txt", size: 3, sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")]),
        (path: "data\\joined.lub", make: Appended("+more"), from: [(file: "System\\b.lub", size: 1, sha256: "00")]),
        (path: "data\\grf.txt", from: [(file: "grf:data\\c.txt", size: 3, sha256: "00")]),
    ]"#;

    fn archive(folder: Option<PathBuf>) -> ClientArchive {
        ClientArchive::from_entries(parse_manifest(LIST).unwrap(), folder, |path| {
            (path == "data\\c.txt").then(|| b"grf".to_vec())
        })
    }

    #[test]
    fn sha256_vectors() {
        assert_eq!(sha256(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(
            sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn the_shipped_manifest_parses() {
        let manifest = parse_manifest(MANIFEST).unwrap();
        let mut paths = HashSet::new();
        for entry in &manifest {
            assert!(paths.insert(entry.path.to_lowercase()), "{} twice", entry.path);
            assert!(entry.make.is_some() || entry.from.len() == 1, "{}", entry.path);
            for source in &entry.from {
                assert_eq!(source.sha256.len(), 64, "{}", source.file);
            }
        }
        assert!(manifest.len() > 80);
    }

    #[test]
    fn serves_listed_files_only() {
        let client = folder("listed");
        write(&client, "data/a.txt", b"abc");
        write(&client, "System/b.lub", b"b");
        write(&client, "data/unlisted.txt", b"no");
        let archive = archive(Some(client.clone()));

        assert_eq!(archive.get_file_by_path("data\\a.txt"), Some(b"abc".to_vec()));
        assert_eq!(archive.get_file_by_path("data\\joined.lub"), Some(b"b+more".to_vec()));
        assert_eq!(archive.get_file_by_path("data\\grf.txt"), Some(b"grf".to_vec()));
        assert!(!archive.file_exists("data\\unlisted.txt"));
        let mut files = Vec::new();
        archive.get_files_with_extension(&mut files, &[".lub"]);
        assert_eq!(files, ["data\\joined.lub"]);
        assert_eq!(archive.missing_message(), None);
        std::fs::remove_dir_all(client).unwrap();
    }

    #[test]
    fn a_missing_file_or_folder_is_reported() {
        let client = folder("missing");
        write(&client, "data/a.txt", b"abc");
        let message = archive(Some(client.clone())).missing_message().unwrap();
        assert!(message.contains("Files are missing") && message.contains("System\\b.lub") && !message.contains("data\\a.txt"));
        assert!(message.contains(ENVIRONMENT_VARIABLE) && message.contains(SETTINGS_FILE));
        std::fs::remove_dir_all(&client).unwrap();

        assert!(archive(Some(client)).missing_message().unwrap().contains("does not exist"));
        let unset = archive(None);
        assert!(unset.missing_message().unwrap().contains("is not set"));
        assert_eq!(unset.get_file_by_path("data\\a.txt"), None);
    }

    #[test]
    fn a_file_with_another_hash_is_used() {
        let client = folder("hash");
        write(&client, "data/a.txt", b"another version");
        assert_eq!(
            archive(Some(client.clone())).get_file_by_path("data\\a.txt"),
            Some(b"another version".to_vec())
        );
        std::fs::remove_dir_all(client).unwrap();
    }

    /// SHA-256 of the files Korangar shipped before it made them from the client folder.
    const DERIVED: [(&str, &str); 15] = [
        ("data\\luafiles514\\lua files\\msgstring_kr.lub", "4a10aa485f0207cb739586782ab336aa1404ecbcfef4e5ad62571adc3857777d"),
        ("data\\iteminfo_en.txt", "78b8e9a2648eed61227bf43a2578bb54e91bd5e8a2100a82919b17a9f7bb205f"),
        ("data\\korangar\\costume_ids.txt", "ef6b671a50e9419ac2ea3314767cb64f95f19b26ab4387698086f5a1ec909ee9"),
        ("data\\skillname_en.txt", "722d2f7c5d8fe781bc0084b36edd5a6a1d48ab3259a0bb2a1310e58bc181392e"),
        ("data\\texture\\유저인터페이스\\u0_english\\esc_blank_a.bmp", "bf02dd9f3cf4d393038c189ba55a2703caea7f7def5fad5f22e2ab9a7f958e15"),
        ("data\\texture\\유저인터페이스\\u0_english\\esc_blank_b.bmp", "45e0f4c21ebbfb5cb3ee25466f60ac55bf5d10a473e779ac156ad08f7ebdfe84"),
        ("data\\texture\\유저인터페이스\\u0_english\\esc_blank_c.bmp", "cd2ea037d500f67e0dccbf48e6eb8cab7ecf45da9121f2ed29d25c9f74300ce0"),
        ("data\\texture\\유저인터페이스\\w2_items\\inv_tab_1.bmp", "5996a8ec79c3f8e7957b91e7c2f2eb7eaa1bd1819f1ee23c3b3a7f13b5a68569"),
        ("data\\texture\\유저인터페이스\\w2_items\\inv_tab_2.bmp", "e9db40a36bf7da8dab4a2c22fc32baa0113f64ec7f015b86d0c94f10eeb3fa52"),
        ("data\\texture\\유저인터페이스\\w2_items\\inv_tab_3.bmp", "ddd3fc82f934ff2363ae25f2cb99b1417a50d53b696cd72e73472f9b528526cf"),
        ("data\\texture\\유저인터페이스\\w2_items\\inv_tab_4.bmp", "4d167d1b1dd5df84c88844da820aff19b08c2abe55f13d93253beddc54e659bd"),
        ("data\\texture\\유저인터페이스\\w2_items\\equip_tabs.bmp", "baa7fade93fb7c2e13023803277b61bd229b404b3ca69a25937edb1fd3dda0d4"),
        ("data\\texture\\유저인터페이스\\w2_items\\equip_tabs_1.bmp", "2e0ef9b9d2441dae926ad7e9913f9e98ea134b5dcacc1db282210e5cdac287f5"),
        ("data\\texture\\유저인터페이스\\w2_items\\equip_tabs_2.bmp", "12e1dec398c12268290dbc17e950ae88e1f1679f0b6972a533d584c9226846f1"),
        ("data\\texture\\유저인터페이스\\w2_items\\equip_footer.bmp", "ec8fcd3474229a471a376dd8213d729016a2d798ee926498e56a584dd95a5a7c"),
    ];

    #[test]
    fn the_derived_files_are_the_formerly_shipped_bytes() {
        let Some(archive) = test_archive() else {
            return;
        };
        let derived = parse_manifest(MANIFEST).unwrap().iter().filter(|entry| entry.make.is_some()).count();
        assert_eq!(derived, DERIVED.len(), "a derived file without a hash here");
        let differing: Vec<&str> = DERIVED
            .iter()
            .filter(|(path, hash)| archive.get_file_by_path(&path.to_lowercase()).map(|bytes| sha256(&bytes)).as_deref() != Some(*hash))
            .map(|(path, _)| *path)
            .collect();
        assert!(differing.is_empty(), "{differing:#?}");
    }

    #[test]
    fn the_folder_setting_may_be_utf16() {
        let expected = Some(PathBuf::from("C:\\RO 클라이언트"));
        // What `echo C:\... > client_dir.txt` writes in Windows PowerShell: UTF-16LE with a byte order mark.
        let line = "\u{FEFF}C:\\RO 클라이언트\r\n";
        let little: Vec<u8> = line.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let big: Vec<u8> = line.encode_utf16().flat_map(u16::to_be_bytes).collect();
        assert_eq!(folder_setting(&little), expected);
        assert_eq!(folder_setting(&big), expected);
        assert_eq!(folder_setting("\u{FEFF}\"C:\\RO 클라이언트\"\n".as_bytes()), expected);
        assert_eq!(folder_setting(b"\r\n"), None);
    }

    #[test]
    fn korean_folder_names_in_both_encodings() {
        for (tag, name) in [("hangul", "유저인터페이스"), ("mojibake", "À¯ÀúÀÎÅÍÆäÀÌ½º")] {
            let client = folder(tag);
            write(&client, &format!("data/texture/{name}/a.bmp"), b"a");
            let found = resolve(&client, "data\\texture\\유저인터페이스\\a.bmp").unwrap();
            assert_eq!(std::fs::read(found).unwrap(), b"a", "{tag}");
            assert_eq!(resolve(&client, "data\\texture\\유저인터페이스\\b.bmp"), None);
            std::fs::remove_dir_all(client).unwrap();
        }
    }
}
