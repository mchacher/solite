//! What a restore reads before it commits: each staged file of the home that a start parses, with
//! the types the start reads it with, one element at a time (nothing is kept, so the check costs
//! one element and the read buffer, whatever the file's size). An archive of a newer release with a
//! value this one does not know (an equipment type) is refused while the home is still whole.

use std::fmt;
use std::io::{BufReader, Read};
use std::marker::PhantomData;

use serde::de::{Deserializer as _, IgnoredAny, MapAccess, SeqAccess, Visitor};

use super::CHUNK_BYTES;
use crate::engine::{
    DEVICES_FILE, EQUIPMENTS_FILE, MODES_FILE, RECIPES_FILE, SETTINGS_FILE, ZONES_FILE,
};

/// Whether a start parses this file of the archive, and the restore so checks it (`auth.json` is
/// checked as it passes).
pub(super) fn is_checked(name: &str) -> bool {
    matches!(
        name,
        DEVICES_FILE | ZONES_FILE | EQUIPMENTS_FILE | MODES_FILE | RECIPES_FILE | SETTINGS_FILE
    )
}

/// Reads a checked file as a start would; the error is serde's (`is_io` tells a failed read).
pub(super) fn check(name: &str, source: impl Read) -> Result<(), serde_json::Error> {
    let reader = BufReader::with_capacity(CHUNK_BYTES, source);
    let mut de = serde_json::Deserializer::from_reader(reader);
    match name {
        DEVICES_FILE => crate::devices::check_list(&mut de)?,
        ZONES_FILE => de.deserialize_seq(Each::<crate::zones::Zone>(PhantomData))?,
        EQUIPMENTS_FILE => {
            de.deserialize_seq(Each::<crate::equipments::StoredEquipment>(PhantomData))?;
        }
        MODES_FILE => de.deserialize_seq(Each::<crate::modes::Mode>(PhantomData))?,
        RECIPES_FILE => de.deserialize_seq(Each::<crate::recipes::RecipeInstance>(PhantomData))?,
        SETTINGS_FILE => de.deserialize_map(Strings)?,
        _ => return Ok(()),
    }
    de.end()
}

/// A list read one element at a time, each dropped.
pub(crate) struct Each<T>(pub(crate) PhantomData<T>);

impl<'de, T: serde::Deserialize<'de>> Visitor<'de> for Each<T> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a list")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        while seq.next_element::<T>()?.is_some() {}
        Ok(())
    }
}

/// `settings.json`: an object of strings, as `Settings::parse_file` wants it.
struct Strings;

impl<'de> Visitor<'de> for Strings {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an object of strings")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while map.next_entry::<IgnoredAny, String>()?.is_some() {}
        Ok(())
    }
}
