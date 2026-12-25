//! Manages archives where game assets are stored and provides convenient
//! methods to retrieve each of them individually. The archives implement the
//! [`Archive`] trait.

mod cache;
mod list;
mod resource;

use core::panic;
use std::path::Path;
use std::sync::{Mutex, OnceLock, RwLock};

use blake3::Hash;
#[cfg(feature = "debug")]
use korangar_debug::logging::{Colorize, Timer, print_debug};
use korangar_loaders::{FileLoader, FileNotFoundError};
use ragnarok_formats::resource_name_table::ResourceNameTable;

pub use self::cache::{sync_cache_archive, texture_file_dds_name};
use self::list::GameArchiveList;
use self::resource::{Reports, ResourceExe, Resources};
use super::archive::client::{ClientArchive, client_dir};
use super::archive::folder::FolderArchive;
use super::archive::native::{NativeArchive, NativeArchiveBuilder};
use super::archive::{Archive, ArchiveType, Compression, Writable};
use crate::loaders::archive::seven_zip::{SevenZipArchive, SevenZipArchiveBuilder};

pub(crate) const CACHE_FILE_NAME: &str = "cache.7z";
pub(crate) const LUA_ARCHIVE_FILE_NAME: &str = "lua_files.7z";

pub(crate) const TEMPORARY_CACHE_FILE_NAME: &str = "cache.7z.tmp";
pub(crate) const HASH_FILE_PATH: &str = "game_file_hash.txt";

const RESOURCE_NAME_TABLE_PATH: &str = "data\\resnametable.txt";

/// This string is used to derive an initialization vector for the game file
/// hash calculation. We can use this to trigger a de-sync of the cache files of
/// users.
const GAME_FILE_DERIVE_KEY: &str = "korangar 2025-03-09 14:17:23 game file key v1";

struct LoaderArchive {
    archive: Box<dyn Archive>,
    is_game_archive: bool,
    /// Loose files of a folder archive (e.g. `archive/`) win over the patched Lua cache, like the original client's
    /// loose `data\` folder (R5: English `stateicon\*.lub` over the cached Korean bytecode).
    is_folder: bool,
}

/// Type implementing the game file loader.
///
/// Currently, there are two types implementing
/// [`Archive`]:
/// - [`NativeArchive`] - Retrieve assets from GRF files.
/// - [`FolderArchive`] - Retrieve assets from an OS folder.
/// - [`SevenZipArchive`] - Retrieve assets from ZIP files.
#[derive(Default)]
pub struct GameFileLoader {
    archives: RwLock<Vec<LoaderArchive>>,
    /// `data\resnametable.txt` and the resource manager values of the exe, read once the archives are loaded.
    resources: OnceLock<Resources>,
    /// Load failures to show in the chat window (CResMgr 0x5008E0).
    reports: Mutex<Reports>,
}

impl FileLoader for GameFileLoader {
    /// Every resource (a file whose extension the original client registers as a resource type) is looked up in
    /// `data\resnametable.txt` first, as CResMgr::Get (kro_c1.exe 0x500D00) does for every load: a row makes the
    /// client open another file (`izlude_a.rsw` -> `izlude.rsw`, `몬스터\poring.spr` -> `몬스터\drops.spr`).
    fn get(&self, path: &str) -> Result<Vec<u8>, FileNotFoundError> {
        self.get_unresolved(&self.resolve_path(path))
    }

    /// CResMgr::Get reports a resource it could not load (0x5008E0): three red chat lines, "Resource File Loading
    /// fail", the requested name and the full path below `data\` (after resnametable.txt), once per full path.
    fn report_load_failure(&self, path: &str) {
        let Some((name, full_path)) = self.resources().and_then(|resources| resources.report(path)) else {
            return;
        };

        let mut reports = self.reports.lock().unwrap();

        if reports.reported.insert(full_path.clone()) {
            #[cfg(feature = "debug")]
            print_debug!("[{}] resource file loading fail: {} ({})", "error".red(), name.magenta(), full_path.magenta());

            let title = self.resources().map(|resources| resources.exe.report_title.clone()).unwrap_or_default();
            reports.lines.extend([title, name, full_path]);
        }
    }
}

impl GameFileLoader {
    /// The file as it is stored, without the resnametable.txt lookup.
    fn get_unresolved(&self, path: &str) -> Result<Vec<u8>, FileNotFoundError> {
        let lowercase_path = path.to_lowercase();
        self.archives
            .read()
            .unwrap()
            .iter()
            .find_map(|archive| archive.archive.get_file_by_path(&lowercase_path))
            .ok_or_else(|| FileNotFoundError::new(path.to_owned()))
    }

    fn resources(&self) -> Option<&Resources> {
        self.resources.get()
    }

    /// Reads `data\resnametable.txt` and `data\korangar\exe\map_load.ron` from the loaded archives. Like any other
    /// game file, a mod's loose copy replaces the one of the GRFs. Until this runs, no name is resolved.
    pub(crate) fn load_resources(&self) {
        let names = self
            .get_unresolved(RESOURCE_NAME_TABLE_PATH)
            .map(|bytes| ResourceNameTable::parse(&bytes))
            .unwrap_or_default();
        let exe = ResourceExe::parse_or_original(self.get_unresolved(resource::EXE_PATH).ok());

        let _ = self.resources.set(Resources { names, exe });
    }

    /// The path of the file the original client opens for `path` (`data\<type directory><name>`): the name's row of
    /// `data\resnametable.txt` with the type directory in front, unless the row already starts with it (0x5016F0).
    /// Paths that are no resource, or have no row, stay as they are.
    pub fn resolve_path(&self, path: &str) -> String {
        match self.resources().and_then(|resources| resources.resolve(path)) {
            Some(resolved) => {
                #[cfg(feature = "debug")]
                print_debug!("resnametable.txt: {} -> {}", path.magenta(), resolved.magenta());

                resolved
            }
            None => path.to_owned(),
        }
    }

    /// True when a file is stored under exactly this path. Like CResMgr::IsExist (kro_c1.exe 0x5013D0), this does not
    /// look in resnametable.txt.
    pub fn exists_unresolved(&self, path: &str) -> bool {
        self.get_unresolved(path).is_ok()
    }

    /// The chat lines of the load failures since the last call (three per failure).
    pub fn take_load_failure_lines(&self) -> Vec<String> {
        std::mem::take(&mut self.reports.lock().unwrap().lines)
    }

    /// The colour of the load-failure lines (red, the colour argument of the 0x642FB0 calls in 0x5008E0).
    pub fn load_failure_color(&self) -> (u8, u8, u8) {
        self.resources()
            .map_or_else(|| ResourceExe::original().report_color, |resources| resources.exe.report_color)
    }

    pub fn file_exists(&self, path: &str) -> bool {
        self.archives
            .read()
            .unwrap()
            .iter()
            .any(|archive| archive.archive.file_exists(path))
    }

    /// Whether the file is served by a folder layer (a loose file such as a mod or the install folder).
    pub fn is_loose_file(&self, path: &str) -> bool {
        let lowercase_path = path.to_lowercase();
        self.archives
            .read()
            .unwrap()
            .iter()
            .any(|archive| archive.is_folder && archive.archive.file_exists(&lowercase_path))
    }

    fn add_archive(&self, archive: Box<dyn Archive>, is_game_archive: bool) {
        self.archives.write().unwrap().insert(0, LoaderArchive {
            archive,
            is_game_archive,
            is_folder: false,
        });
    }

    fn get_archive_type_by_path(path: &Path) -> ArchiveType {
        if path.is_dir() || path.display().to_string().ends_with('/') {
            ArchiveType::Folder
        } else if let Some(extension) = path.extension()
            && let Some("grf") = extension.to_str()
        {
            ArchiveType::Native
        } else if let Some(extension) = path.extension()
            && let Some("7z") = extension.to_str()
        {
            ArchiveType::SevenZip
        } else {
            panic!("Provided archive must be a directory or have a .grf extension")
        }
    }

    fn load_archive_from_path(path: &str) -> Box<dyn Archive> {
        let path = Path::new(path);

        match GameFileLoader::get_archive_type_by_path(path) {
            ArchiveType::Folder => Box::new(FolderArchive::from_path(path)),
            ArchiveType::Native => Box::new(NativeArchive::from_path(path)),
            ArchiveType::SevenZip => Box::new(SevenZipArchive::from_path(path)),
        }
    }

    /// Where the listed archive is: a missing GRF is taken from the client folder. Err names a GRF that is not there or
    /// that cannot be loaded, for the message to the player.
    fn locate_archive(listed: &str, client: Option<&Path>) -> Result<String, String> {
        if !matches!(Self::get_archive_type_by_path(Path::new(listed)), ArchiveType::Native) {
            return Ok(listed.to_owned());
        }
        let path = match Path::new(listed).exists() {
            true => listed.to_owned(),
            false => client
                .map(|folder| folder.join(listed))
                .filter(|file| file.is_file())
                .ok_or_else(|| listed.to_owned())?
                .display()
                .to_string(),
        };
        match NativeArchive::header_problem(Path::new(&path)) {
            Some(problem) => Err(format!("{path} ({problem})")),
            None => Ok(path),
        }
    }

    /// Loads the archives of the settings and the listed files of the player's client folder. A missing GRF is read from
    /// that folder. Returns the message for missing files and whether the client cannot start without them.
    pub fn load_archives_from_settings(&self) -> Option<(String, bool)> {
        #[cfg(feature = "debug")]
        let timer = Timer::new("load game archives");

        let game_archive_list = GameArchiveList::load();

        let client = client_dir();
        let mut missing_grfs = Vec::new();

        game_archive_list.archives.iter().for_each(|listed| {
            let path = &match Self::locate_archive(listed, client.as_deref()) {
                Ok(path) => path,
                Err(problem) => return missing_grfs.push(problem),
            };
            let archive = Self::load_archive_from_path(path);
            let is_folder = matches!(Self::get_archive_type_by_path(Path::new(path)), ArchiveType::Folder);
            self.archives.write().unwrap().insert(0, LoaderArchive {
                archive,
                is_game_archive: true,
                is_folder,
            });
        });

        // Only the listed files; like a folder archive they win over the patched Lua cache and the GRFs, and `archive/`
        // (mods) wins over them.
        let mut client_files = ClientArchive::new(client, |path| {
            self.archives
                .read()
                .unwrap()
                .iter()
                .filter(|archive| !archive.is_folder)
                .find_map(|archive| archive.archive.get_file_by_path(path))
        });
        let fatal = !missing_grfs.is_empty();
        missing_grfs.into_iter().for_each(|grf| client_files.report_missing(grf));
        let problem = client_files.missing_message().map(|message| (message, fatal));
        self.insert_after_folders(LoaderArchive {
            archive: Box::new(client_files),
            is_game_archive: true,
            is_folder: true,
        });

        self.load_resources();

        #[cfg(feature = "debug")]
        timer.stop();

        problem
    }

    pub fn calculate_hash(&self) -> Hash {
        let mut hasher = blake3::Hasher::new_derive_key(GAME_FILE_DERIVE_KEY);
        self.archives
            .read()
            .unwrap()
            .iter()
            .filter(|archive| archive.is_game_archive)
            .for_each(|archive| archive.archive.hash(&mut hasher));
        hasher.finalize()
    }

    /// Rebuilds the patched Lua cache. The new file replaces the old one atomically (see `patch_lua_files`), so
    /// clients sharing the working directory never read a half-written or deleted cache.
    pub fn remove_patched_lua_files(&self) {
        self.patch_lua_files();
    }

    pub fn load_patched_lua_files(&self) {
        if !Path::new(LUA_ARCHIVE_FILE_NAME).exists() {
            self.patch_lua_files();
        }

        // A cache that can't be read (damaged, or a partial write) is rebuilt instead of crashing the start.
        let archive = std::panic::catch_unwind(|| Self::load_archive_from_path(LUA_ARCHIVE_FILE_NAME)).unwrap_or_else(|_| {
            self.patch_lua_files();
            Self::load_archive_from_path(LUA_ARCHIVE_FILE_NAME)
        });
        self.insert_after_folders(LoaderArchive {
            archive,
            is_game_archive: false,
            is_folder: false,
        });
    }

    /// Below the leading folder archives (rchive/, mods), above everything else.
    fn insert_after_folders(&self, archive: LoaderArchive) {
        let mut archives = self.archives.write().unwrap();
        let position = archives.iter().take_while(|archive| archive.is_folder).count();
        archives.insert(position, archive);
    }

    pub fn get_files_with_extension(&self, extensions: &[&str]) -> Vec<String> {
        let mut files = Vec::new();
        self.archives
            .read()
            .unwrap()
            .iter()
            .for_each(|archive| archive.archive.get_files_with_extension(&mut files, extensions));

        files.sort();
        files.dedup();

        files
    }

    fn patch_lua_files(&self) {
        use lunify::{Format, Settings, unify};

        const LUA_BYTECODE_EXTENSION: &str = ".lub";
        let lua_files = self.get_files_with_extension(&[LUA_BYTECODE_EXTENSION]);

        // Written next to the cache under a private name and renamed over it when finished: clients that share the
        // working directory (and a client reading while another one patches) never see a partial file.
        let final_path = Path::new(LUA_ARCHIVE_FILE_NAME);
        let temporary_name = format!("lua_files.{}.tmp.7z", std::process::id());
        let path = Path::new(&temporary_name);
        let mut lua_archive: Box<dyn Writable> = match GameFileLoader::get_archive_type_by_path(path) {
            ArchiveType::Folder => Box::new(FolderArchive::from_path(path)),
            ArchiveType::Native => Box::new(NativeArchiveBuilder::from_path(path)),
            ArchiveType::SevenZip => Box::new(SevenZipArchiveBuilder::from_path(path)),
        };

        let bytecode_format = Format::default();
        let settings = Settings::default();

        #[cfg(feature = "debug")]
        let mut total_count = lua_files.len();
        #[cfg(feature = "debug")]
        let mut failed_count = 0;

        for file_name in lua_files {
            let bytes = match self.get(&file_name) {
                Ok(bytes) => bytes,
                Err(_error) => {
                    #[cfg(feature = "debug")]
                    {
                        print_debug!(
                            "[{}] failed to extract file {} from the grf: {:?}",
                            "warning".yellow(),
                            file_name.magenta(),
                            _error
                        );
                        failed_count += 1;
                    }

                    continue;
                }
            };

            // Try to unify all bytecode to Lua 5.1 and possibly 64 bit.
            match unify(&bytes, &bytecode_format, &settings) {
                Ok(bytes) => lua_archive.add_file(&file_name, bytes, Compression::Default),
                // If the operation fails the file with this error, the Lua file is not actually a
                // pre-compiled binary but rather a source file, so we can safely ignore it.
                #[cfg(feature = "debug")]
                Err(lunify::LunifyError::IncorrectSignature) => total_count -= 1,
                Err(_error) => {
                    #[cfg(feature = "debug")]
                    {
                        print_debug!("[{}] error upcasting {}: {:?}", "warning".yellow(), file_name.magenta(), _error,);
                        failed_count += 1;
                    }
                }
            }
        }

        #[cfg(feature = "debug")]
        print_debug!(
            "converted a total of {} files of which {} failed.",
            total_count.yellow(),
            failed_count.red(),
        );

        lua_archive.finish().expect("can't save lua archive");
        drop(lua_archive);

        // ponytail: if another client holds the old cache open without delete sharing the rename fails; that cache is
        // still a complete file, so keep it and drop ours.
        if std::fs::rename(path, final_path).is_err() {
            let _ = std::fs::remove_file(path);
        }
    }

    #[allow(unused_variables)]
    pub fn load_cache_archive(&self, game_file_hash: Hash) {
        let path = Path::new(CACHE_FILE_NAME);

        if !path.exists() && !path.is_dir() {
            return;
        }

        let archive = Box::new(SevenZipArchive::from_path(path));

        let Some(hash_file) = archive.get_file_by_path(HASH_FILE_PATH) else {
            #[cfg(feature = "debug")]
            print_debug!("Can't find game hash file. Using empty cache");
            return;
        };

        let Ok(_hash) = Hash::from_hex(hash_file) else {
            #[cfg(feature = "debug")]
            print_debug!("Can't read game hash file. Using empty cache");
            return;
        };

        #[cfg(feature = "debug")]
        if _hash != game_file_hash {
            print_debug!("[{}] Cache is out of sync. Please re-sync or delete the cache", "error".red());
        }

        self.add_archive(archive, false);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::Path;

    use korangar_loaders::FileLoader;

    use super::GameFileLoader;
    use crate::loaders::archive::Archive;

    #[test]
    fn an_unusable_grf_is_reported_instead_of_opened() {
        // A GRF header with an empty file table behind it.
        let grf = |version: u32, table_offset: u32| {
            let mut bytes = b"Master of Magic\0".to_vec();
            bytes.resize(30, 0);
            for value in [table_offset, 0, 7, version] {
                bytes.extend(value.to_le_bytes());
            }
            bytes.extend([0; 8]);
            bytes
        };
        let folder = std::env::temp_dir().join(format!("korangar-bad-grf-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let locate = |bytes: &[u8]| {
            std::fs::write(folder.join("made-up.grf"), bytes).unwrap();
            GameFileLoader::locate_archive("made-up.grf", Some(&folder))
        };

        assert!(locate(&grf(0x200, 0)).unwrap().ends_with("made-up.grf"));
        for (bytes, problem) in [
            (grf(0x300, 0), "version 0x300"),
            (grf(0x200, 1000), "incomplete"),
            (vec![0; 54], "not a GRF"),
            (Vec::new(), "cannot be read"),
        ] {
            let message = locate(&bytes).unwrap_err();
            assert!(message.contains("made-up.grf") && message.contains(problem), "{message}");
        }
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(GameFileLoader::locate_archive("made-up.grf", Some(&folder)), Err("made-up.grf".to_owned()));
    }

    /// A mod layer held in memory (lowercase path, bytes).
    struct MemoryArchive(HashMap<String, Vec<u8>>);

    impl Archive for MemoryArchive {
        fn from_path(_: &Path) -> Self {
            unreachable!()
        }

        fn file_exists(&self, asset_path: &str) -> bool {
            self.0.contains_key(asset_path)
        }

        fn get_file_by_path(&self, asset_path: &str) -> Option<Vec<u8>> {
            self.0.get(asset_path).cloned()
        }

        fn get_files_with_extension(&self, _: &mut Vec<String>, _: &[&str]) {}

        fn hash(&self, _: &mut blake3::Hasher) {}
    }

    fn loader<const N: usize>(files: [(&str, &[u8]); N]) -> GameFileLoader {
        loader_from(files.iter().map(|(path, bytes)| (path.to_string(), bytes.to_vec())).collect())
    }

    fn loader_from(files: Vec<(String, Vec<u8>)>) -> GameFileLoader {
        let loader = GameFileLoader::default();
        let files = files.into_iter().map(|(path, bytes)| (path.to_lowercase(), bytes)).collect();
        loader.add_archive(Box::new(MemoryArchive(files)), true);
        loader.load_resources();
        loader
    }

    /// A mod's resnametable.txt row applies to every resource type, not only to maps: CResMgr::Get (kro_c1.exe
    /// 0x500D00) looks every name up (GetResName 0x501210) and puts the type directory in front of the row's name
    /// unless it already starts with it (0x5016F0).
    #[test]
    fn mod_rows_apply_to_every_resource_type() {
        // CP949 "몬스터\poring.spr#몬스터\drops.spr#"
        let monster: &[u8] = b"\xb8\xf3\xbd\xba\xc5\xcd";
        let mut table = Vec::new();
        for row in [
            [monster, &b"\\poring.spr#"[..], monster, &b"\\drops.spr#\r\n"[..]].concat(),
            b"hit.wav#effect\\hit2.wav#\r\n".to_vec(),
            b"prt\\a.rsm#model\\prt\\b.rsm#\r\n".to_vec(),
            b"a.bmp#b.bmp#\r\n".to_vec(),
            b"izlude_a.rsw#izlude.rsw#\r\n".to_vec(),
        ] {
            table.extend(row);
        }
        let loader = loader([
            ("data\\resnametable.txt", &table),
            ("data\\sprite\\몬스터\\drops.spr", b"drops"),
            ("data\\wav\\effect\\hit2.wav", b"hit2"),
            ("data\\model\\prt\\b.rsm", b"b.rsm"),
            ("data\\texture\\b.bmp", b"b.bmp"),
            ("data\\izlude.rsw", b"izlude"),
        ]);

        assert_eq!(loader.get("data\\sprite\\몬스터\\Poring.spr").ok().as_deref(), Some(&b"drops"[..]));
        assert_eq!(loader.get("data\\wav\\hit.wav").ok().as_deref(), Some(&b"hit2"[..]));
        assert_eq!(loader.get("data\\model\\prt\\a.rsm").ok().as_deref(), Some(&b"b.rsm"[..]));
        assert_eq!(loader.get("data\\texture\\a.bmp").ok().as_deref(), Some(&b"b.bmp"[..]));
        assert_eq!(loader.get("data\\izlude_a.rsw").ok().as_deref(), Some(&b"izlude"[..]));
    }

    /// One mod row for each of the 20 types the exe registers (CResMgr::RegisterType 0x501C50, called at
    /// 0x44D61D-0x44F89A): `data\<directory>Mod_Old.<ext>` opens `data\<directory>mod_new.<ext>`. This covers every
    /// loader that reads through the game file loader (sprite, action, model, texture incl. load_texture_data, palette,
    /// wav, imf, str, ...). A name without a row opens itself.
    #[test]
    fn a_mod_row_applies_to_each_registered_type() {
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
        let mut table = Vec::new();
        let mut files = Vec::new();
        for (extension, directory) in types {
            table.extend(format!("mod_old.{extension}#mod_new.{extension}#\r\n").into_bytes());
            files.push((format!("data\\{directory}mod_new.{extension}"), format!("new {extension}").into_bytes()));
            files.push((format!("data\\{directory}plain.{extension}"), format!("plain {extension}").into_bytes()));
        }
        files.push(("data\\resnametable.txt".to_owned(), table));
        let loader = loader_from(files);

        for (extension, directory) in types {
            let requested = format!("data\\{directory}Mod_Old.{extension}");
            let expected = format!("new {extension}").into_bytes();
            assert_eq!(loader.get(&requested).ok(), Some(expected), "{requested}");

            let plain = format!("data\\{directory}plain.{extension}");
            assert_eq!(loader.get(&plain).ok(), Some(format!("plain {extension}").into_bytes()), "{plain}");
        }
    }

    /// 0x5008E0: "Resource File Loading fail", the requested name and the full path, once per full path. A `.ebm`
    /// full path and a name without a resource type (no or unknown extension, 0x500B60) give no lines.
    #[test]
    fn load_failures_are_reported_once_per_full_path() {
        let loader = loader([("data\\resnametable.txt", b"old.wav#new.wav#\r\n")]);

        loader.report_load_failure("data\\sprite\\몬스터\\.spr");
        loader.report_load_failure("data\\sprite\\몬스터\\.spr");
        loader.report_load_failure("data\\sprite\\몬스터\\.act");
        loader.report_load_failure("data\\wav\\Old.wav");
        loader.report_load_failure("data\\..\\_tmpEmblem\\1_2.ebm");
        loader.report_load_failure("data\\sprite\\noextension");
        loader.report_load_failure("data\\korangar\\exe\\map_load.ron");

        assert_eq!(loader.take_load_failure_lines(), [
            "Resource File Loading fail",
            "몬스터\\.spr",
            "sprite\\몬스터\\.spr",
            "Resource File Loading fail",
            "몬스터\\.act",
            "sprite\\몬스터\\.act",
            "Resource File Loading fail",
            "Old.wav",
            "wav\\new.wav",
        ]);
        assert!(loader.take_load_failure_lines().is_empty());
    }
}

pub fn fix_broken_texture_file_endings(path: &str) -> String {
    let mut path = path.to_string();

    if path.ends_with(".bm") {
        path.push('p');
    }

    if path.ends_with(".jp") {
        path.push('g');
    }

    if path.ends_with(".pn") {
        path.push('g');
    }

    if path.ends_with(".tg") {
        path.push('a');
    }

    path
}

#[cfg(test)]
mod client_files_tests {
    use super::*;

    /// `archive/` (mods) over the listed client files over the GRFs; of the client folder only listed files are seen.
    #[test]
    fn precedence_of_the_client_files() {
        let root = std::env::temp_dir().join(format!("korangar-client-precedence-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let layer = |name: &str, files: &[&str]| {
            let folder = root.join(name);
            for file in files {
                std::fs::create_dir_all(folder.join("data")).unwrap();
                std::fs::write(folder.join("data").join(file), name).unwrap();
            }
            folder
        };
        // Listed in client_files.ron: msgstringtable.txt and carditemnametable.txt; resnametable.txt is not.
        let mods = layer("mods", &["msgstringtable.txt"]);
        let client = layer("client", &["msgstringtable.txt", "carditemnametable.txt", "resnametable.txt"]);
        let grf = layer("grf", &["msgstringtable.txt", "carditemnametable.txt", "resnametable.txt"]);

        let loader = GameFileLoader::default();
        let archive = |folder: &Path, is_folder| LoaderArchive {
            archive: Box::new(FolderArchive::from_path(folder)) as Box<dyn Archive>,
            is_game_archive: true,
            is_folder,
        };
        loader.archives.write().unwrap().extend([archive(&mods, true), archive(&grf, false)]);
        loader.insert_after_folders(LoaderArchive {
            archive: Box::new(ClientArchive::from_path(&client)),
            is_game_archive: true,
            is_folder: true,
        });
        let read = |name: &str| loader.get_unresolved(&format!("data\\{name}")).unwrap();

        assert_eq!(read("msgstringtable.txt"), b"mods");
        assert_eq!(read("carditemnametable.txt"), b"client");
        assert_eq!(read("resnametable.txt"), b"grf");
        std::fs::remove_dir_all(root).unwrap();
    }
}
