//! Reads the real `data\resnametable.txt` of the official client data (`data.grf` and `rdata.grf`).
//!
//! Needs the official GRFs, so it is ignored by default:
//!
//! ```text
//! cargo test -p ragnarok-formats --test resource_name_table_official_data -- --ignored --nocapture
//! ```
//!
//! The GRFs are looked up in `$KORANGAR_GRF_DIR`, else in `../korangar`. The original client also finds a loose
//! `data\resnametable.txt` first; the install used for this check has one with 65 more rows (the `e*h/l/m`
//! episode maps, none of them a server map), which is not part of the archives.

mod common;

use common::Grf;
use ragnarok_formats::resource_name_table::ResourceNameTable;

const TABLE_FILE: &str = "data\\resnametable.txt";
const MAP_EXTENSIONS: [&str; 3] = ["rsw", "gnd", "gat"];

/// (maps, the map whose files they show in the client)
fn redirects() -> Vec<(String, &'static str)> {
    let mut rows = Vec::new();
    let mut add = |names: Vec<String>, target: &'static str| rows.extend(names.into_iter().map(|name| (name, target)));

    add(["a", "b", "c", "d"].map(|suffix| format!("izlude_{suffix}")).to_vec(), "izlude");
    add((2..=9).map(|number| format!("ma_zif0{number}")).collect(), "ma_zif01");
    add((1..=8).map(|number| format!("pvp_y_{number}-2")).collect(), "izlude");
    add((1..=8).map(|number| format!("pvp_y_{number}-5")).collect(), "morocc");
    add((1..=8).map(|number| format!("06guild_0{number}")).collect(), "guild_vs2");
    add((1..=4).map(|number| format!("bossnia_0{number}")).collect(), "gef_dun03");
    add(vec!["silk_lair".to_owned()], "1@cash");
    add(vec!["teg_dun01".to_owned()], "gld_dun03");
    add(vec!["airplane_01".to_owned(), "airplane_evt".to_owned()], "airplane");
    add(vec!["itemmall".to_owned()], "auction_01");
    add(vec!["force_1-1".to_owned(), "force_2-1".to_owned()], "force_map1");
    add(vec!["new_1-1".to_owned(), "new_2-1".to_owned(), "new_3-1".to_owned()], "new_zone01");
    add(vec!["arug_cas04".to_owned(), "arug_cas05".to_owned()], "arug_cas03");
    add(vec!["bat_c02".to_owned(), "bat_c03".to_owned()], "bat_c01");

    rows
}

fn read_table(archive: &str) -> ResourceNameTable {
    let bytes = Grf::open(archive)
        .read(TABLE_FILE)
        .unwrap_or_else(|| panic!("{archive} has no {TABLE_FILE}"));

    ResourceNameTable::parse(&bytes)
}

#[test]
#[ignore = "needs the official data.grf and rdata.grf"]
fn official_tables_parse_and_redirect_the_alias_maps() {
    let archives = [Grf::open("data.grf"), Grf::open("rdata.grf")];

    for (archive, expected_rows) in [("data.grf", 1848), ("rdata.grf", 1676)] {
        let table = read_table(archive);
        println!("{archive}: {} rows", table.len());
        assert_eq!(table.len(), expected_rows, "{archive} row count");

        let mut missing_targets = Vec::new();

        for (map, target) in redirects() {
            for extension in MAP_EXTENSIONS {
                // The 8 pvp_y_N-5 maps have a rsw and a gnd row and no gat row (they take the gat named in
                // the rsw of morocc).
                if map.starts_with("pvp_y_") && map.ends_with("-5") && extension == "gat" {
                    assert_eq!(table.resolve(&format!("{map}.gat")), format!("{map}.gat"), "{archive} {map}.gat has no row");
                    continue;
                }

                let resolved = table.resolve(&format!("{map}.{extension}"));
                assert_eq!(resolved, format!("{target}.{extension}"), "{archive} {map}.{extension}");

                let target_path = format!("data\\{resolved}");
                if !archives.iter().any(|grf| grf.contains(&target_path)) {
                    missing_targets.push(target_path);
                }
            }
        }

        assert!(missing_targets.is_empty(), "{archive}: redirect targets that are in no archive: {missing_targets:?}");

        // The exe looks a name up once; the shipped rows chain new_1-1_evt -> new_1-1 -> new_zone01.
        assert_eq!(table.resolve("new_1-1_evt.rsw"), "new_1-1.rsw");

        // Upper case and an unknown name.
        assert_eq!(table.resolve("IZLUDE_A.RSW"), "izlude.rsw");
        assert_eq!(table.resolve("prontera.rsw"), "prontera.rsw");

        // The minimap bitmaps are rows too (a Korean key, matched after the exe's lowercasing).
        assert_eq!(table.resolve("유저인터페이스\\map\\1@tre.bmp"), "유저인터페이스\\map\\treasure01.bmp");
    }
}
