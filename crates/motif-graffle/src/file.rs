//! The ways OmniGraffle stores a document on disk:
//!
//! - a flat file: an XML property list, usually gzip-compressed (every
//!   version from 4 to 7 opens these);
//! - a package: a folder holding `data.plist` (plain or gzipped), a preview
//!   and any pictures;
//! - a zipped package, the default since OmniGraffle 7.16.
//!
//! Stencils (`.gstencil`) and templates (`.gtemplate`) are stored the same way.

use crate::plist::{self, Plist, PlistError};
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use std::io::{Read, Write};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Container {
    /// One gzip-compressed XML property list.
    Flat,
    /// One uncompressed XML property list.
    PlainXml,
    /// A folder holding `data.plist`.
    Package,
    /// A zip of the folder, as OmniGraffle 7.16 and later save.
    Zipped,
}

#[derive(Debug, thiserror::Error)]
pub enum FileError {
    #[error(transparent)]
    Plist(#[from] PlistError),
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("not an OmniGraffle file: {0}")]
    NotGraffle(String),
}

/// A document as stored: its property list and any files beside it
/// (pictures in a package), by name.
#[derive(Clone, Debug)]
pub struct Stored {
    pub plist: Plist,
    pub container: Container,
    pub attachments: Vec<(String, Vec<u8>)>,
}

fn gunzip(bytes: &[u8]) -> Result<Vec<u8>, FileError> {
    let mut out = vec![];
    GzDecoder::new(bytes).read_to_end(&mut out)?;
    Ok(out)
}

fn is_gzip(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x1f, 0x8b])
}

fn plist_of(bytes: &[u8]) -> Result<Plist, FileError> {
    if is_gzip(bytes) {
        Ok(plist::parse(&gunzip(bytes)?)?)
    } else {
        Ok(plist::parse(bytes)?)
    }
}

/// Read a document from its bytes: flat, plain XML or zipped package.
pub fn from_bytes(bytes: &[u8]) -> Result<Stored, FileError> {
    if bytes.starts_with(b"PK") {
        return from_zip(bytes);
    }
    let container = if is_gzip(bytes) {
        Container::Flat
    } else {
        Container::PlainXml
    };
    Ok(Stored {
        plist: plist_of(bytes)?,
        container,
        attachments: vec![],
    })
}

fn from_zip(bytes: &[u8]) -> Result<Stored, FileError> {
    let zerr = |e: zip::result::ZipError| FileError::NotGraffle(e.to_string());
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(zerr)?;
    let mut data = None;
    let mut attachments = vec![];
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).map_err(zerr)?;
        if f.is_dir() {
            continue;
        }
        let name = f.name().to_string();
        let mut b = vec![];
        f.read_to_end(&mut b)?;
        // The package may sit in a folder of its own inside the zip.
        let base = name.rsplit('/').next().unwrap_or(&name).to_string();
        if base == "data.plist" && data.is_none() {
            data = Some(b);
        } else {
            attachments.push((base, b));
        }
    }
    let data = data.ok_or_else(|| FileError::NotGraffle("no data.plist in the zip".into()))?;
    Ok(Stored {
        plist: plist_of(&data)?,
        container: Container::Zipped,
        attachments,
    })
}

/// Read a document from disk: a file, or a package folder.
pub fn from_path(path: &Path) -> Result<Stored, FileError> {
    if path.is_dir() {
        let data = std::fs::read(path.join("data.plist"))?;
        let mut attachments = vec![];
        for e in std::fs::read_dir(path)? {
            let e = e?;
            let name = e.file_name().to_string_lossy().into_owned();
            if name != "data.plist" && e.path().is_file() {
                attachments.push((name, std::fs::read(e.path())?));
            }
        }
        attachments.sort();
        return Ok(Stored {
            plist: plist_of(&data)?,
            container: Container::Package,
            attachments,
        });
    }
    from_bytes(&std::fs::read(path)?)
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut e = GzEncoder::new(Vec::new(), flate2::Compression::default());
    e.write_all(bytes).expect("writing to memory");
    e.finish().expect("writing to memory")
}

/// Write a property list as a flat, gzip-compressed file: the form every
/// OmniGraffle from version 5 opens.
pub fn to_flat(p: &Plist) -> Vec<u8> {
    gzip(plist::write(p).as_bytes())
}

/// Write a property list as a zipped package (OmniGraffle 7.16 and later).
pub fn to_zipped(p: &Plist, attachments: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    w.start_file("data.plist", opts).expect("writing to memory");
    w.write_all(plist::write(p).as_bytes())
        .expect("writing to memory");
    for (name, bytes) in attachments {
        w.start_file(name.as_str(), opts)
            .expect("writing to memory");
        w.write_all(bytes).expect("writing to memory");
    }
    w.finish().expect("writing to memory").into_inner()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_container_reads_back() {
        let p = Plist::dict().with("GraphDocumentVersion", Plist::Integer(8));
        let flat = from_bytes(&to_flat(&p)).unwrap();
        assert_eq!(
            (flat.plist.clone(), flat.container),
            (p.clone(), Container::Flat)
        );
        let zipped = from_bytes(&to_zipped(&p, &[])).unwrap();
        assert_eq!(
            (zipped.plist, zipped.container),
            (p.clone(), Container::Zipped)
        );
        let plain = from_bytes(plist::write(&p).as_bytes()).unwrap();
        assert_eq!(plain.container, Container::PlainXml);
    }

    #[test]
    fn reads_a_package_folder() {
        let dir = std::env::temp_dir().join(format!("motif-graffle-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = Plist::dict().with("Sheets", Plist::Array(vec![]));
        std::fs::write(dir.join("data.plist"), to_flat(&p)).unwrap();
        std::fs::write(dir.join("image1.png"), b"png").unwrap();
        let s = from_path(&dir).unwrap();
        assert_eq!(s.container, Container::Package);
        assert_eq!(s.attachments.len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
