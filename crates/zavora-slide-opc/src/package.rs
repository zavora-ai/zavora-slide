//! OPC Package — read/write ZIP-based OOXML packages.

use std::collections::HashMap;
use std::io::{Read, Seek, Write};
use std::path::Path;

use zip::ZipWriter;
use zip::read::ZipArchive;
use zip::write::SimpleFileOptions;

use crate::content_types::ContentTypes;
use crate::error::{OpcError, Result};
use crate::relationship::{Relationships, rel_types};

/// A single part within the OPC package.
#[derive(Debug, Clone)]
pub struct PackagePart {
    /// Part name (URI), e.g. "/ppt/presentation.xml"
    pub name: String,
    /// Raw bytes of the part content
    pub data: Vec<u8>,
}

/// Bounds applied while reading a package, so a small hostile archive cannot
/// expand into unbounded memory (a ZIP bomb) or an unbounded number of parts.
///
/// Sizes count decompressed bytes as they are read; the sizes an archive
/// declares in its headers are not trusted.
///
/// ```
/// use zavora_slide_opc::PackageLimits;
///
/// let strict = PackageLimits {
///     max_total_size: 64 * 1024 * 1024,
///     ..PackageLimits::default()
/// };
/// assert!(strict.max_total_size < PackageLimits::default().max_total_size);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackageLimits {
    /// Most entries the archive may contain, directories included.
    pub max_entries: usize,
    /// Most decompressed bytes a single part may hold.
    pub max_part_size: u64,
    /// Most decompressed bytes all parts together may hold.
    pub max_total_size: u64,
}

impl PackageLimits {
    /// The limits [`OpcPackage::open`] and [`OpcPackage::from_reader`] apply:
    /// 20,000 entries, 512 MiB per part and 2 GiB in total. Real decks,
    /// embedded video included, sit well inside them.
    pub const DEFAULT: Self = Self {
        max_entries: 20_000,
        max_part_size: 512 * 1024 * 1024,
        max_total_size: 2 * 1024 * 1024 * 1024,
    };

    /// No bounds at all. Use only for archives from a trusted source.
    pub const fn unlimited() -> Self {
        Self {
            max_entries: usize::MAX,
            max_part_size: u64::MAX,
            max_total_size: u64::MAX,
        }
    }
}

impl Default for PackageLimits {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// An in-memory representation of an OPC package (ZIP archive).
#[derive(Debug, Clone)]
pub struct OpcPackage {
    /// Content types from `[Content_Types].xml`
    pub content_types: ContentTypes,
    /// Package-level relationships from `_rels/.rels`
    pub package_rels: Relationships,
    /// Part-level relationships keyed by the part they belong to
    /// (e.g. "/ppt/presentation.xml").
    pub part_rels: HashMap<String, Relationships>,
    /// All parts keyed by their URI (e.g. "/ppt/presentation.xml").
    pub parts: HashMap<String, Vec<u8>>,
}

impl OpcPackage {
    /// Open an OPC package from a file path, within [`PackageLimits::DEFAULT`].
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self> {
        let file = std::fs::File::open(path)?;
        Self::from_reader(file)
    }

    /// Open an OPC package from any reader that implements Read + Seek, within
    /// [`PackageLimits::DEFAULT`].
    pub fn from_reader<R: Read + Seek>(reader: R) -> Result<Self> {
        Self::from_reader_with_limits(reader, &PackageLimits::DEFAULT)
    }

    /// Open an OPC package, refusing archives that exceed `limits`.
    ///
    /// # Errors
    ///
    /// Returns [`OpcError::LimitExceeded`] when the archive has more entries,
    /// or decompresses to more bytes, than `limits` allows, and the usual ZIP,
    /// I/O and XML errors otherwise.
    pub fn from_reader_with_limits<R: Read + Seek>(
        reader: R,
        limits: &PackageLimits,
    ) -> Result<Self> {
        let mut archive = ZipArchive::new(reader)?;
        if archive.len() > limits.max_entries {
            return Err(OpcError::LimitExceeded(format!(
                "the archive has {} entries; the limit is {}",
                archive.len(),
                limits.max_entries
            )));
        }
        let mut raw_parts: HashMap<String, Vec<u8>> = HashMap::new();
        let mut total: u64 = 0;

        for i in 0..archive.len() {
            let entry = archive.by_index(i)?;
            if entry.is_dir() {
                continue;
            }
            let name = entry.name()?.into_owned();
            let budget = limits.max_part_size.min(limits.max_total_size - total);
            // One byte past the budget is read so an entry that lies about its
            // size is caught by what it yields, not by what it declares.
            let mut data = Vec::new();
            entry
                .take(budget.saturating_add(1))
                .read_to_end(&mut data)?;
            let size = data.len() as u64;
            if size > budget {
                let which = if size > limits.max_part_size {
                    format!("part '{name}' exceeds {} bytes", limits.max_part_size)
                } else {
                    format!(
                        "the package exceeds {} decompressed bytes",
                        limits.max_total_size
                    )
                };
                return Err(OpcError::LimitExceeded(which));
            }
            total += size;
            raw_parts.insert(name, data);
        }

        let ct_xml = raw_parts
            .get("[Content_Types].xml")
            .ok_or_else(|| OpcError::PartNotFound("[Content_Types].xml".into()))?;
        let content_types = ContentTypes::from_xml(ct_xml)?;

        let package_rels = if let Some(rels_xml) = raw_parts.get("_rels/.rels") {
            Relationships::from_xml(rels_xml)?
        } else {
            Relationships::new()
        };

        let mut part_rels = HashMap::new();
        let rels_entries: Vec<String> = raw_parts
            .keys()
            .filter(|k| k.ends_with(".rels") && *k != "_rels/.rels")
            .cloned()
            .collect();

        for rels_path in rels_entries {
            if let Some(xml_data) = raw_parts.get(&rels_path) {
                let rels = Relationships::from_xml(xml_data)?;
                let part_name = rels_path_to_part_name(&rels_path);
                part_rels.insert(part_name, rels);
            }
        }

        // Parts move out of `raw_parts` rather than being copied, so reading a
        // package holds each part's bytes once.
        let mut parts = HashMap::new();
        for (name, data) in raw_parts {
            if name == "[Content_Types].xml" || name == "_rels/.rels" || name.ends_with(".rels") {
                continue;
            }
            let normalized = if name.starts_with('/') {
                name
            } else {
                format!("/{name}")
            };
            parts.insert(normalized, data);
        }

        Ok(OpcPackage {
            content_types,
            package_rels,
            part_rels,
            parts,
        })
    }

    /// Save the OPC package to a file path.
    pub fn save<P: AsRef<Path>>(&self, path: P) -> Result<()> {
        let file = std::fs::File::create(path)?;
        self.write_to(file)
    }

    /// Write the OPC package to any writer.
    pub fn write_to<W: Write + Seek>(&self, writer: W) -> Result<()> {
        let mut zip = ZipWriter::new(writer);
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

        let ct_xml = self.content_types.to_xml()?;
        zip.start_file("[Content_Types].xml", options)?;
        zip.write_all(&ct_xml)?;

        let pkg_rels_xml = self.package_rels.to_xml()?;
        zip.start_file("_rels/.rels", options)?;
        zip.write_all(&pkg_rels_xml)?;

        for (part_name, rels) in &self.part_rels {
            let rels_path = part_name_to_rels_path(part_name);
            let rels_xml = rels.to_xml()?;
            zip.start_file(&rels_path, options)?;
            zip.write_all(&rels_xml)?;
        }

        for (name, data) in &self.parts {
            let zip_name = name.strip_prefix('/').unwrap_or(name);
            zip.start_file(zip_name, options)?;
            zip.write_all(data)?;
        }

        zip.finish()?;
        Ok(())
    }

    /// Get raw bytes of a part by its URI.
    pub fn get_part(&self, part_name: &str) -> Option<&[u8]> {
        self.parts.get(part_name).map(|v| v.as_slice())
    }

    /// Set (or replace) a part's raw bytes.
    pub fn set_part(&mut self, part_name: &str, data: Vec<u8>) {
        self.parts.insert(part_name.to_string(), data);
    }

    /// Remove a part by its URI; returns true if it existed.
    pub fn remove_part(&mut self, part_name: &str) -> bool {
        self.parts.remove(part_name).is_some()
    }

    /// Iterate over all part URIs in the package.
    pub fn part_names(&self) -> impl Iterator<Item = &str> {
        self.parts.keys().map(|s| s.as_str())
    }

    /// Get the relationships for a specific part.
    pub fn get_part_rels(&self, part_name: &str) -> Option<&Relationships> {
        self.part_rels.get(part_name)
    }

    /// Get or create the relationships for a specific part.
    pub fn get_or_create_part_rels(&mut self, part_name: &str) -> &mut Relationships {
        self.part_rels.entry(part_name.to_string()).or_default()
    }

    /// Resolve the target URI of a relationship relative to its source part.
    pub fn resolve_rel_target(source_part: &str, rel_target: &str) -> String {
        if rel_target.starts_with('/') {
            return rel_target.to_string();
        }
        let dir = if let Some(pos) = source_part.rfind('/') {
            &source_part[..=pos]
        } else {
            "/"
        };
        format!("{dir}{rel_target}")
    }

    /// Find the main presentation part URI from package relationships.
    pub fn main_presentation_part(&self) -> Option<String> {
        self.package_rels
            .get_by_type(rel_types::PRESENTATION)
            .map(|rel| {
                if rel.target.starts_with('/') {
                    rel.target.clone()
                } else {
                    format!("/{}", rel.target)
                }
            })
    }

    /// Create a new, minimal OPC package suitable for a .pptx file.
    pub fn new_pptx() -> Self {
        let content_types = ContentTypes::new_pptx();
        let mut package_rels = Relationships::new();
        package_rels.add(rel_types::PRESENTATION, "ppt/presentation.xml");

        OpcPackage {
            content_types,
            package_rels,
            part_rels: HashMap::new(),
            parts: HashMap::new(),
        }
    }
}

/// Convert a .rels file path to the part name it belongs to.
/// e.g. "ppt/_rels/presentation.xml.rels" → "/ppt/presentation.xml"
fn rels_path_to_part_name(rels_path: &str) -> String {
    let path = rels_path
        .replace("_rels/", "")
        .trim_end_matches(".rels")
        .to_string();
    if path.starts_with('/') {
        path
    } else {
        format!("/{path}")
    }
}

/// Convert a part name to its .rels file path.
/// e.g. "/ppt/presentation.xml" → "ppt/_rels/presentation.xml.rels"
fn part_name_to_rels_path(part_name: &str) -> String {
    let name = part_name.strip_prefix('/').unwrap_or(part_name);
    if let Some(pos) = name.rfind('/') {
        let dir = &name[..pos];
        let file = &name[pos + 1..];
        format!("{dir}/_rels/{file}.rels")
    } else {
        format!("_rels/{name}.rels")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rels_path_conversion() {
        assert_eq!(
            rels_path_to_part_name("ppt/_rels/presentation.xml.rels"),
            "/ppt/presentation.xml"
        );
        assert_eq!(
            part_name_to_rels_path("/ppt/presentation.xml"),
            "ppt/_rels/presentation.xml.rels"
        );
    }

    #[test]
    fn resolve_relative_target() {
        assert_eq!(
            OpcPackage::resolve_rel_target("/ppt/presentation.xml", "slides/slide1.xml"),
            "/ppt/slides/slide1.xml"
        );
        assert_eq!(
            OpcPackage::resolve_rel_target("/ppt/presentation.xml", "/ppt/theme/theme1.xml"),
            "/ppt/theme/theme1.xml"
        );
    }

    #[test]
    fn new_pptx_package() {
        let pkg = OpcPackage::new_pptx();
        assert_eq!(
            pkg.main_presentation_part().unwrap(),
            "/ppt/presentation.xml"
        );
    }

    #[test]
    fn round_trip_package() {
        let mut pkg = OpcPackage::new_pptx();
        pkg.set_part("/ppt/presentation.xml", b"<presentation/>".to_vec());
        pkg.get_or_create_part_rels("/ppt/presentation.xml")
            .add(rel_types::SLIDE, "slides/slide1.xml");

        // Write to memory
        let mut buf = std::io::Cursor::new(Vec::new());
        pkg.write_to(&mut buf).unwrap();

        // Read back
        buf.set_position(0);
        let pkg2 = OpcPackage::from_reader(buf).unwrap();
        assert_eq!(
            pkg2.get_part("/ppt/presentation.xml"),
            Some(b"<presentation/>".as_slice())
        );
        assert_eq!(
            pkg2.main_presentation_part().unwrap(),
            "/ppt/presentation.xml"
        );
        // Part-level rels survived the round trip.
        let rels = pkg2.get_part_rels("/ppt/presentation.xml").unwrap();
        assert_eq!(
            rels.get_by_type(rel_types::SLIDE).unwrap().target,
            "slides/slide1.xml"
        );
        // Iteration sees the presentation part.
        assert!(pkg2.part_names().any(|n| n == "/ppt/presentation.xml"));
    }

    /// A package whose single media part is `size` zero bytes: deflate shrinks
    /// it to a few hundred bytes, the shape of a ZIP bomb.
    fn package_with_part_of(size: usize) -> Vec<u8> {
        let mut pkg = OpcPackage::new_pptx();
        pkg.set_part("/ppt/presentation.xml", b"<presentation/>".to_vec());
        pkg.set_part("/ppt/media/bomb.bin", vec![0u8; size]);
        let mut buf = std::io::Cursor::new(Vec::new());
        pkg.write_to(&mut buf).unwrap();
        buf.into_inner()
    }

    fn limit_error(bytes: Vec<u8>, limits: PackageLimits) -> String {
        match OpcPackage::from_reader_with_limits(std::io::Cursor::new(bytes), &limits) {
            Err(OpcError::LimitExceeded(message)) => message,
            Err(other) => panic!("expected LimitExceeded, got {other}"),
            Ok(_) => panic!("expected LimitExceeded, the package opened"),
        }
    }

    #[test]
    fn oversized_part_is_refused_before_it_is_held() {
        let bytes = package_with_part_of(4 * 1024 * 1024);
        assert!(bytes.len() < 64 * 1024, "the archive itself stays small");
        let message = limit_error(
            bytes,
            PackageLimits {
                max_part_size: 1024 * 1024,
                ..PackageLimits::DEFAULT
            },
        );
        assert!(message.contains("bomb.bin"), "{message}");
    }

    #[test]
    fn total_decompressed_size_is_bounded() {
        let message = limit_error(
            package_with_part_of(2 * 1024 * 1024),
            PackageLimits {
                max_total_size: 1024 * 1024,
                ..PackageLimits::DEFAULT
            },
        );
        assert!(message.contains("decompressed bytes"), "{message}");
    }

    #[test]
    fn entry_count_is_bounded() {
        let message = limit_error(
            package_with_part_of(16),
            PackageLimits {
                max_entries: 2,
                ..PackageLimits::DEFAULT
            },
        );
        assert!(message.contains("entries"), "{message}");
    }

    #[test]
    fn a_package_inside_its_limits_opens_whole() {
        let bytes = package_with_part_of(1024 * 1024);
        let pkg = OpcPackage::from_reader_with_limits(
            std::io::Cursor::new(bytes),
            &PackageLimits {
                max_part_size: 1024 * 1024,
                max_total_size: 2 * 1024 * 1024,
                max_entries: 16,
            },
        )
        .unwrap();
        assert_eq!(
            pkg.get_part("/ppt/media/bomb.bin").unwrap().len(),
            1024 * 1024
        );
    }
}
