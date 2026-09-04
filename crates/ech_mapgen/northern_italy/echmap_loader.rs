//! Minimal ECHMAP01 loader for the Northern Italy MVP asset.
//!
//! The Python compiler writes explicit little-endian fields, so this loader
//! does not transmute bytes into repr(C) structs and is portable across Rust
//! compilers/architectures.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

pub const GLOBAL_COLS: u32 = 4_952;

#[derive(Debug, Clone)]
pub struct EchMapHeader {
    pub version: u32,
    pub header_size: u32,
    pub record_size: u32,
    pub global_cols: u32,
    pub global_rows: u32,
    pub active_micro_count: u32,
    pub macro_multiplier: u32,
    pub macro_cols: u32,
    pub macro_rows: u32,
    pub centre_lat_deg: f64,
    pub centre_lon_deg: f64,
    pub width_m: f64,
    pub height_m: f64,
    pub projected_micro_side_m: f64,
    pub true_scale_lat_deg: f64,
    pub min_lat_deg: f64,
    pub max_lat_deg: f64,
    pub earth_radius_m: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct HexCell {
    pub global_id: u32,
    pub macro_id: u32,

    pub elev_mean_m: i16,
    pub elev_min_m: i16,
    pub elev_max_m: i16,
    pub relief_m: u16,

    pub built_q: u8,
    pub cropland_q: u8,
    pub forest_q: u8,
    pub grass_shrub_q: u8,
    pub wetland_q: u8,
    pub water_q: u8,
    pub bare_q: u8,
    pub snow_q: u8,

    pub road_class: u8,
    pub rail_class: u8,
    pub river_class: u8,

    pub flags: u16,
}

impl HexCell {
    #[inline]
    pub fn row(self, global_cols: u32) -> u32 {
        self.global_id / global_cols
    }

    #[inline]
    pub fn col(self, global_cols: u32) -> u32 {
        self.global_id % global_cols
    }
}

fn take<const N: usize>(bytes: &[u8], p: &mut usize) -> io::Result<[u8; N]> {
    if *p + N > bytes.len() {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "truncated .echmap",
        ));
    }
    let mut out = [0u8; N];
    out.copy_from_slice(&bytes[*p..*p + N]);
    *p += N;
    Ok(out)
}

fn u16_le(bytes: &[u8], p: &mut usize) -> io::Result<u16> {
    Ok(u16::from_le_bytes(take::<2>(bytes, p)?))
}

fn i16_le(bytes: &[u8], p: &mut usize) -> io::Result<i16> {
    Ok(i16::from_le_bytes(take::<2>(bytes, p)?))
}

fn u32_le(bytes: &[u8], p: &mut usize) -> io::Result<u32> {
    Ok(u32::from_le_bytes(take::<4>(bytes, p)?))
}

fn f64_le(bytes: &[u8], p: &mut usize) -> io::Result<f64> {
    Ok(f64::from_le_bytes(take::<8>(bytes, p)?))
}

pub fn load_echmap(path: impl AsRef<Path>) -> io::Result<(EchMapHeader, Vec<HexCell>)> {
    let mut bytes = Vec::new();
    File::open(path)?.read_to_end(&mut bytes)?;

    let mut p = 0usize;
    let magic = take::<8>(&bytes, &mut p)?;
    if &magic != b"ECHMAP01" {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not an ECHMAP01 file",
        ));
    }

    let version = u32_le(&bytes, &mut p)?;
    let header_size = u32_le(&bytes, &mut p)?;
    let record_size = u32_le(&bytes, &mut p)?;
    let global_cols = u32_le(&bytes, &mut p)?;
    let global_rows = u32_le(&bytes, &mut p)?;
    let active_micro_count = u32_le(&bytes, &mut p)?;
    let macro_multiplier = u32_le(&bytes, &mut p)?;
    let macro_cols = u32_le(&bytes, &mut p)?;
    let macro_rows = u32_le(&bytes, &mut p)?;

    let header = EchMapHeader {
        version,
        header_size,
        record_size,
        global_cols,
        global_rows,
        active_micro_count,
        macro_multiplier,
        macro_cols,
        macro_rows,
        centre_lat_deg: f64_le(&bytes, &mut p)?,
        centre_lon_deg: f64_le(&bytes, &mut p)?,
        width_m: f64_le(&bytes, &mut p)?,
        height_m: f64_le(&bytes, &mut p)?,
        projected_micro_side_m: f64_le(&bytes, &mut p)?,
        true_scale_lat_deg: f64_le(&bytes, &mut p)?,
        min_lat_deg: f64_le(&bytes, &mut p)?,
        max_lat_deg: f64_le(&bytes, &mut p)?,
        earth_radius_m: f64_le(&bytes, &mut p)?,
    };

    if header.version != 1 || header.record_size != 32 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unsupported Echelon map version/record size",
        ));
    }

    // Allows future header extensions.
    p = header.header_size as usize;

    let count = header.active_micro_count as usize;
    let expected = p
        .checked_add(count.checked_mul(header.record_size as usize).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "map size overflow")
        })?)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "map size overflow"))?;

    if bytes.len() < expected {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "truncated Echelon cell table",
        ));
    }

    let mut cells = Vec::with_capacity(count);

    for _ in 0..count {
        let record_start = p;

        let global_id = u32_le(&bytes, &mut p)?;
        let macro_id = u32_le(&bytes, &mut p)?;

        let elev_mean_m = i16_le(&bytes, &mut p)?;
        let elev_min_m = i16_le(&bytes, &mut p)?;
        let elev_max_m = i16_le(&bytes, &mut p)?;
        let relief_m = u16_le(&bytes, &mut p)?;

        let built_q = take::<1>(&bytes, &mut p)?[0];
        let cropland_q = take::<1>(&bytes, &mut p)?[0];
        let forest_q = take::<1>(&bytes, &mut p)?[0];
        let grass_shrub_q = take::<1>(&bytes, &mut p)?[0];
        let wetland_q = take::<1>(&bytes, &mut p)?[0];
        let water_q = take::<1>(&bytes, &mut p)?[0];
        let bare_q = take::<1>(&bytes, &mut p)?[0];
        let snow_q = take::<1>(&bytes, &mut p)?[0];

        let road_class = take::<1>(&bytes, &mut p)?[0];
        let rail_class = take::<1>(&bytes, &mut p)?[0];
        let river_class = take::<1>(&bytes, &mut p)?[0];

        let flags = u16_le(&bytes, &mut p)?;

        // Skip padding / future bytes to the fixed record boundary.
        p = record_start + header.record_size as usize;

        cells.push(HexCell {
            global_id,
            macro_id,
            elev_mean_m,
            elev_min_m,
            elev_max_m,
            relief_m,
            built_q,
            cropland_q,
            forest_q,
            grass_shrub_q,
            wetland_q,
            water_q,
            bare_q,
            snow_q,
            road_class,
            rail_class,
            river_class,
            flags,
        });
    }

    Ok((header, cells))
}
