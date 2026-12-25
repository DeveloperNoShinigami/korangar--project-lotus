//! The cart sprite of the push cart status (EFST 673 ON_PUSH_CART, upstream korangar #60). The server tells the cart type
//! (val1 of the status, 1..=13) and the exe maps it with a baked table to a sprite (exe facts in
//! `work\phase2\exe-facts\pushcart.md`). The table is read from `data\korangar\exe\cart.ron` through the game file loader, so
//! any archive layer can replace it; a missing or malformed file falls back to the shipped original values.

use std::collections::HashMap;
use std::sync::OnceLock;

use korangar_loaders::FileLoader;
use serde::Deserialize;

use crate::loaders::GameFileLoader;

const PATH: &str = "data\\korangar\\exe\\cart.ron";
const ORIGINAL: &str = include_str!("../../../archive/data/korangar/exe/cart.ron");

/// EFST_ON_PUSH_CART: the status whose val1 is the cart type.
pub const EFST_ON_PUSH_CART: u16 = 673;

#[derive(Default, Deserialize)]
struct CartFile {
    super_novice_jobs: Vec<u32>,
    super_novice: (String, String),
    carts: Vec<(u32, String, String)>,
}

#[derive(Default)]
struct CartTable {
    super_novice_jobs: Vec<u32>,
    /// (adult, baby) sprite of the Super Novice family, which draws this cart whatever the type is.
    super_novice: (String, String),
    /// Cart type -> (adult, baby) sprite.
    carts: HashMap<u32, (String, String)>,
}

static TABLE: OnceLock<CartTable> = OnceLock::new();

fn parse(text: &str) -> Option<CartTable> {
    let file: CartFile = ron::from_str(text).ok()?;
    Some(CartTable {
        super_novice_jobs: file.super_novice_jobs,
        super_novice: file.super_novice,
        carts: file.carts.into_iter().map(|(cart_type, adult, baby)| (cart_type, (adult, baby))).collect(),
    })
}

/// Loads the table once (startup): the file when it parses, else the original values.
pub fn load(loader: &GameFileLoader) {
    TABLE.get_or_init(|| {
        loader
            .get(PATH)
            .ok()
            .and_then(|bytes| parse(&String::from_utf8_lossy(&bytes)))
            .unwrap_or_else(original)
    });
}

fn original() -> CartTable {
    parse(ORIGINAL).unwrap_or_default()
}

fn table() -> &'static CartTable {
    TABLE.get_or_init(original)
}

/// Sprite (path without extension) of the cart of a job and cart type, `None` for no cart (type 0) or a type the table does
/// not know.
pub fn cart_sprite(job: u32, cart_type: u32, baby: bool) -> Option<&'static str> {
    if cart_type == 0 {
        return None;
    }
    let table = table();
    let (adult, small) = if table.super_novice_jobs.contains(&job) {
        &table.super_novice
    } else {
        table.carts.get(&cart_type)?
    };
    Some(if baby { small } else { adult })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cart_types_pick_the_exe_sprites() {
        // 0x75C484 table via 0x775F3C: type 1 = basic cart, 2..5 = carts 1..4, 6..9 = carts 5..8, 10..13 = special carts.
        assert_eq!(cart_sprite(5, 1, false), Some("이팩트\\손수레"));
        assert_eq!(cart_sprite(5, 2, false), Some("이팩트\\손수레1"));
        assert_eq!(cart_sprite(5, 9, false), Some("이팩트\\손수레8"));
        assert_eq!(cart_sprite(5, 11, false), Some("이팩트\\포링싣은카트"));
        assert_eq!(cart_sprite(5, 13, false), Some("이팩트\\마도카트"));
        assert_eq!(cart_sprite(4023, 7, true), Some("이팩트\\손수레6베이비"));
        assert_eq!(cart_sprite(4023, 12, true), Some("이팩트\\포링카트_미니"));
    }

    #[test]
    fn no_cart_and_unknown_types_draw_nothing() {
        assert_eq!(cart_sprite(5, 0, false), None);
        assert_eq!(cart_sprite(5, 14, false), None);
        assert_eq!(cart_sprite(5, u32::MAX, false), None);
    }

    #[test]
    fn super_novice_family_draws_its_own_cart_for_every_type() {
        // 0x884100 forces table index 0 (21 / 30 = 슈노손수레) for these jobs.
        for job in [23, 4045, 4128, 4314] {
            assert_eq!(cart_sprite(job, 3, false), Some("이팩트\\슈노손수레"));
        }
        assert_eq!(cart_sprite(23, 0, false), None);
    }

    #[test]
    fn a_malformed_table_is_rejected_not_a_panic() {
        assert!(parse("(carts: [").is_none());
        assert!(parse("").is_none());
        assert!(parse(ORIGINAL).is_some());
    }
}
