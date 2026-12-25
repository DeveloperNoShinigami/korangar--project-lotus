//! Localization bridge for the strings the skin draws itself (labels that are not part of the baked art).
//!
//! Window titles and the strings of the windows keep using the Korangar localization; this table only holds the
//! skin-only labels. A language without an entry falls back to English, an unknown key is drawn as the key itself so
//! a missing translation is visible instead of blank.

use korangar_interface::prelude::ComputedSelector;
use ragnarok_packets::JobId;
use rust_state::{PathExt, Selector};

use crate::settings::InterfaceSettingsPathExt;
use crate::state::localization::Language;
use crate::state::{ClientState, ClientStatePathExt, client_state};

/// Original English MSI login rejection (R04 / login-char-40-login-unknown).
pub const LOGIN_UNREGISTERED_ID: &str =
    "Unregistered ID. Please make sure you have a registered account and you have correctly typed in the user ID.";

const TABLE: &[(&str, &str, &str)] = &[
    // key, English, German
    ("login.save_id", "Save ID", "ID speichern"),
    ("login.id", "ID", "ID"),
    ("login.password", "PASSWORD", "PASSWORT"),
    ("login.opening", "Opening", "Oeffnen"),
    ("login.sign_up", "Sign Up", "Anmelden"),
    ("wait.title", "Please wait", "Bitte warten"),
    ("wait.text", "Please wait...", "Bitte warten..."),
    ("select.list", "Character List", "Charakterliste"),
    (
        "select.return_login",
        "Do you want to return to the login screen?",
        "Zurueck zum Anmeldebildschirm?",
    ),
    ("select.delete", "Delete reservation", "Loeschen"),
    ("select.map", "Map", "Karte"),
    ("make.title", "Character Creation", "Charaktererstellung"),
    ("make.name", "Name", "Name"),
    ("make.create", "Create", "Erstellen"),
    ("make.return", "Return", "Zurueck"),
    ("make.hair_style", "Hair Style", "Frisur"),
    ("make.hair_color", "Hair Color", "Haarfarbe"),
    ("make.human", "Human", "Mensch"),
    ("make.doram", "Doram", "Doram"),
    (
        "make.human_text",
        "Dominant race of Rune Midgard. Unlimited potential. Excellent adaptability to solve problems.",
        "Vorherrschende Rasse von Rune Midgard. Unbegrenztes Potenzial. Hervorragende Anpassungsfaehigkeit.",
    ),
    (
        "make.doram_text",
        "Race of Pasta continent with natural born curiosity and sparkie character.",
        "Rasse des Pasta-Kontinents mit angeborener Neugier und lebhaftem Charakter.",
    ),
    ("input.delete_title", "Delete character", "Charakter loeschen"),
    (
        "input.delete_text",
        "Enter your e-mail or birth date (YYMMDD):",
        "E-Mail oder Geburtsdatum (JJMMTT) eingeben:",
    ),
    ("loading.text", "Loading...", "Laedt..."),
    ("inventory.items", "Items", "Items"),
];

/// Tips of the day: English translations of entries of the original `tipoftheday.txt`.
const TIPS: &[(&str, &str)] = &[
    (
        "/savechat saves the chat log to a file.",
        "/savechat speichert den Chatverlauf in eine Datei.",
    ),
    (
        "Hold shift and drag with the right mouse button to tilt the camera. Double-click the right button while holding shift to reset \
         it.",
        "Shift gedrueckt halten und mit der rechten Maustaste ziehen kippt die Kamera. Doppelklick mit der rechten Taste setzt sie \
         zurueck.",
    ),
    (
        "Hold ctrl and drag with the right mouse button to zoom the camera. The mouse wheel zooms as well.",
        "Strg gedrueckt halten und mit der rechten Maustaste ziehen zoomt die Kamera. Das Mausrad zoomt ebenfalls.",
    ),
    (
        "When the cursor is over a monster it turns into a sword. Click to attack.",
        "Ueber einem Monster wird der Zeiger zum Schwert. Klicke, um anzugreifen.",
    ),
    (
        "The experience you get from a monster is proportional to the damage you dealt to it.",
        "Die Erfahrung von einem Monster ist proportional zum zugefuegten Schaden.",
    ),
    (
        "To pick up an item on the ground, move the cursor over it and left-click. It goes into your inventory.",
        "Um einen Gegenstand vom Boden aufzuheben, Zeiger darueber bewegen und links klicken.",
    ),
    (
        "Right-click an item in the inventory to see its picture and description.",
        "Rechtsklick auf einen Gegenstand im Inventar zeigt Bild und Beschreibung.",
    ),
    (
        "The two bars under your character show your HP and SP. When HP falls to 25% or below the green bar turns red.",
        "Die zwei Balken unter dem Charakter zeigen LP und MP. Bei 25% LP oder weniger wird der gruene Balken rot.",
    ),
    (
        "When the EXP bar is full your character gains a level and status points.",
        "Ist die EXP-Leiste voll, steigt der Charakter auf und erhaelt Statuspunkte.",
    ),
    (
        "Standing still restores HP and SP over time, twice as fast while sitting.",
        "Stillstehen stellt LP und MP wieder her, im Sitzen doppelt so schnell.",
    ),
];

/// English job names by job id (`ragnarok_packets::JobId`), for the character select info panel.
const JOBS: &[(u16, &str)] = &[
    (0, "Novice"),
    (1, "Swordman"),
    (2, "Magician"),
    (3, "Archer"),
    (4, "Acolyte"),
    (5, "Merchant"),
    (6, "Thief"),
    (7, "Knight"),
    (8, "Priest"),
    (9, "Wizard"),
    (10, "Blacksmith"),
    (11, "Hunter"),
    (12, "Assassin"),
    (14, "Crusader"),
    (15, "Monk"),
    (16, "Sage"),
    (17, "Rogue"),
    (18, "Alchemist"),
    (19, "Bard"),
    (20, "Dancer"),
    (23, "Super Novice"),
    (24, "Gunslinger"),
    (25, "Ninja"),
    (4001, "High Novice"),
    (4002, "High Swordman"),
    (4003, "High Magician"),
    (4004, "High Archer"),
    (4005, "High Acolyte"),
    (4006, "High Merchant"),
    (4007, "High Thief"),
    (4008, "Lord Knight"),
    (4009, "High Priest"),
    (4010, "High Wizard"),
    (4011, "Whitesmith"),
    (4012, "Sniper"),
    (4013, "Assassin Cross"),
    (4015, "Paladin"),
    (4016, "Champion"),
    (4017, "Professor"),
    (4018, "Stalker"),
    (4019, "Creator"),
    (4020, "Clown"),
    (4021, "Gypsy"),
    (4046, "Taekwon"),
    (4047, "Star Gladiator"),
    (4049, "Soul Linker"),
    (4054, "Rune Knight"),
    (4055, "Warlock"),
    (4056, "Ranger"),
    (4057, "Arch Bishop"),
    (4058, "Mechanic"),
    (4059, "Guillotine Cross"),
    (4066, "Royal Guard"),
    (4067, "Sorcerer"),
    (4068, "Minstrel"),
    (4069, "Wanderer"),
    (4070, "Sura"),
    (4071, "Genetic"),
    (4072, "Shadow Chaser"),
    (4190, "Super Novice"),
    (4211, "Kagerou"),
    (4212, "Oboro"),
    (4215, "Rebellion"),
    (4218, "Summoner"),
    (4252, "Dragon Knight"),
    (4253, "Meister"),
    (4254, "Shadow Cross"),
    (4255, "Arch Mage"),
    (4256, "Cardinal"),
    (4257, "Windhawk"),
    (4258, "Imperial Guard"),
    (4259, "Biolo"),
    (4260, "Abyss Chaser"),
    (4261, "Elemental Master"),
    (4262, "Inquisitor"),
    (4263, "Troubadour"),
    (4264, "Trouvere"),
];

fn pick(language: Language, english: &str, german: &str) -> String {
    match language {
        Language::English => english.to_owned(),
        Language::German => german.to_owned(),
    }
}

/// Looks `key` up for `language`.
pub fn lookup(language: Language, key: &str) -> String {
    match TABLE.iter().find(|(entry, ..)| *entry == key) {
        Some((_, english, german)) => pick(language, english, german),
        None => key.to_owned(),
    }
}

/// Greedy word wrap at `max_chars` characters per line (the original client wraps its message and card texts by
/// characters: 37 in the message boxes, 40 in the race cards), padded with empty lines to `lines` entries.
pub fn wrap(text: &str, max_chars: usize, lines: usize) -> Vec<String> {
    let mut result: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match result.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= max_chars => {
                line.push(' ');
                line.push_str(word);
            }
            _ => result.push(word.to_owned()),
        }
    }
    result.resize(result.len().max(lines), String::new());
    result
}

/// A text selector for line `line` of `text` wrapped at `max_chars` (see [`wrap`]), in the interface language.
pub fn wrapped_text(key: &'static str, max_chars: usize, line: usize) -> impl Selector<ClientState, String> {
    ComputedSelector::new_default(move |state: &ClientState| {
        let text = lookup(*client_state().interface_settings().language().follow_safe(state), key);
        wrap(&text, max_chars, line + 1).swap_remove(line)
    })
}

/// A text selector for a skin label, in the language of the interface settings.
pub fn text(key: &'static str) -> impl Selector<ClientState, String> {
    ComputedSelector::new_default(move |state: &ClientState| {
        lookup(*client_state().interface_settings().language().follow_safe(state), key)
    })
}

/// A window title: `original` in the original skin, `flat(state)` in the flat look.
pub fn title(original: &'static str, flat: impl Fn(&ClientState) -> String + 'static) -> impl Selector<ClientState, String> {
    ComputedSelector::new_default(move |state: &ClientState| -> String {
        match super::selectors::original(state) {
            true => original.to_owned(),
            false => flat(state),
        }
    })
}

/// A text selector for tip number `index` (taken modulo the number of tips).
pub fn tip(index: usize) -> impl Selector<ClientState, String> {
    ComputedSelector::new_default(move |state: &ClientState| {
        let (english, german) = TIPS[index % TIPS.len()];
        pick(
            *client_state().interface_settings().language().follow_safe(state),
            english,
            german,
        )
    })
}

/// The English name of a job, `Job <id>` for ids that are not in the table.
pub fn job_name(job: JobId) -> String {
    JOBS.iter()
        .find(|(id, _)| *id == job.0)
        .map_or_else(|| format!("Job {}", job.0), |(_, name)| (*name).to_owned())
}

/// Map display names of `data\mapnametable.txt` (read from whichever archive layer provides it), keyed by the lower
/// case map name without extension. The GRF table is Korean, which the interface font cannot draw, so only ASCII
/// names are kept: they appear with the English table of the client data layer (package d0).
static MAP_NAMES: std::sync::OnceLock<std::collections::HashMap<String, String>> = std::sync::OnceLock::new();

/// Reads the map name table. Called once from the client constructor.
pub fn install_map_names(game_file_loader: &crate::loaders::GameFileLoader) {
    use korangar_loaders::FileLoader;

    MAP_NAMES.get_or_init(|| {
        let Ok(bytes) = game_file_loader.get("data\\mapnametable.txt") else {
            return Default::default();
        };
        let (text, ..) = encoding_rs::EUC_KR.decode(&bytes);
        text.lines()
            .filter_map(|line| {
                let mut parts = line.trim().split('#');
                let key = parts.next()?;
                let name = parts.next()?;
                let stem = key.rsplit_once('.').map_or(key, |(stem, _)| stem);
                (!stem.is_empty() && !name.is_empty() && name.is_ascii() && !stem.starts_with("//")).then(|| (stem.to_ascii_lowercase(), name.to_owned()))
            })
            .collect()
    });
}

/// The display name of a map (`lasa_fild01.gat` gives the table entry of `lasa_fild01`, else the name without the
/// extension).
pub fn map_name(map: &str) -> String {
    map_table_name(map).unwrap_or_else(|| map.rsplit_once('.').map_or(map, |(stem, _)| stem).to_owned())
}

/// The mapnametable entry of a map (`name.rsw` / `name.gat` / `name`), `None` when the table has none.
pub fn map_table_name(map: &str) -> Option<String> {
    let stem = map.rsplit_once('.').map_or(map, |(stem, _)| stem);
    MAP_NAMES.get().and_then(|names| names.get(&stem.to_ascii_lowercase())).cloned()
}
