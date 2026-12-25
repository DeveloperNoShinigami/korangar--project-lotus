//! Parses every `.rsw` of the official client data (`data.grf` and `rdata.grf`) with `MapData`.
//!
//! Needs the official GRFs, so it is ignored by default:
//!
//! ```text
//! cargo test -p ragnarok-formats --test rsw_official_data -- --ignored --nocapture
//! ```
//!
//! The GRFs are looked up in `$KORANGAR_GRF_DIR`, else in `../korangar` (the client working directory).
//! Every entry of every archive is parsed (an RSW that is in both archives counts twice), and each one
//! must be consumed to its last byte, exactly as the exe's CWorld::LoadRsw (0xA09540) walks it.

mod common;

use common::{Grf, grf_dir};
use ragnarok_bytes::ByteReader;
use ragnarok_bytes::FromBytes;
use ragnarok_formats::map::MapData;
use ragnarok_formats::version::MapFormatMetadata;

#[test]
#[ignore = "needs the official data.grf and rdata.grf"]
fn every_official_rsw_parses_to_its_last_byte() {
    let mut parsed = 0usize;
    let mut failures = Vec::new();
    let mut non_finite = std::collections::BTreeSet::new();

    for archive in ["data.grf", "rdata.grf"] {
        let mut grf = Grf::open(archive);
        let names: Vec<String> = grf
            .file_names()
            .filter(|name| name.to_ascii_lowercase().ends_with(".rsw"))
            .map(str::to_owned)
            .collect();

        for name in &names {
            let bytes = grf.read(name).unwrap();
            let mut byte_reader = ByteReader::with_default_metadata::<MapFormatMetadata>(&bytes);

            match MapData::from_bytes(&mut byte_reader) {
                Err(error) => failures.push(format!("{archive}: {name}: {error:?}")),
                Ok(_) if !byte_reader.is_empty() => {
                    failures.push(format!("{archive}: {name}: {} bytes left", byte_reader.remaining_bytes().len()))
                }
                Ok(map_data) => {
                    let resources = &map_data.resources;
                    let kept = resources.objects.len()
                        + resources.light_sources.len()
                        + resources.sound_sources.len()
                        + resources.effect_sources.len();

                    // An unknown resource type would be skipped; the shipped files have none.
                    if kept != resources.resources_amount as usize {
                        failures.push(format!("{archive}: {name}: {} of {} resources kept", kept, resources.resources_amount));
                    }
                    let finite = |transform: &ragnarok_formats::transform::Transform| {
                        let (position, rotation, scale) = (transform.position, transform.rotation, transform.scale);
                        [position.x, position.y, position.z, rotation.x.0, rotation.y.0, rotation.z.0, scale.x, scale.y, scale.z]
                            .iter()
                            .all(|value| value.is_finite())
                    };
                    if !resources.objects.iter().all(|object| finite(&object.transform)) {
                        non_finite.insert(name.to_ascii_lowercase().replace('\\', "/"));
                    }
                    parsed += 1;
                }
            }
        }

        println!("{archive}: {} .rsw entries", names.len());
    }

    // The original data itself holds a model with a NaN transform in these maps; the map loader leaves such an object
    // out of the KD-tree (it draws nothing).
    println!("RSW_NAN_TRANSFORMS={non_finite:?}");
    assert_eq!(
        non_finite.into_iter().collect::<Vec<_>>(),
        ["data/1@slug.rsw", "data/jor_back5.rsw", "data/jor_twice.rsw"].map(str::to_owned)
    );

    println!("RSW_PARSED={parsed} failures={}", failures.len());
    assert!(failures.is_empty(), "{} .rsw failed:\n{}", failures.len(), failures.join("\n"));
    assert!(parsed > 0, "no .rsw found in {}", grf_dir().display());
}
