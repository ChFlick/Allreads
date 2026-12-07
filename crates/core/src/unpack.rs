//! Unpacking a downloaded file: xz (what the workflows publish) or gzip
//! (what they published before 2026-12-07), told apart by the file's first bytes.

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use flate2::read::GzDecoder;
use liblzma::read::XzDecoder;

const XZ_MAGIC: [u8; 6] = [0xFD, b'7', b'z', b'X', b'Z', 0x00];
const GZIP_MAGIC: [u8; 2] = [0x1F, 0x8B];

/// A reader that gives the unpacked contents of `path`.
///
/// # Errors
/// Returns an `InvalidData` error for a file that is neither xz nor gzip,
/// and any error from opening or reading it.
pub fn unpacked(path: &Path) -> io::Result<Box<dyn Read>> {
    let mut file = File::open(path)?;
    let mut start = [0u8; 6];
    let read = read_up_to(&mut file, &mut start)?;
    file.seek(SeekFrom::Start(0))?;
    let file = BufReader::new(file);
    if read == XZ_MAGIC.len() && start == XZ_MAGIC {
        // Several streams in a row are allowed, as `xz -T0` may write them.
        Ok(Box::new(XzDecoder::new_multi_decoder(file)))
    } else if read >= GZIP_MAGIC.len() && start[..2] == GZIP_MAGIC {
        Ok(Box::new(GzDecoder::new(file)))
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the download is neither xz nor gzip",
        ))
    }
}

/// Fills `buf` as far as the file allows; a short file is not an error.
fn read_up_to(file: &mut File, buf: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match file.read(&mut buf[filled..])? {
            0 => break,
            n => filled += n,
        }
    }
    Ok(filled)
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::fs::File;
    use std::io::Write;
    use std::path::Path;

    /// Writes `data` xz-compressed to `path`, as the workflows publish it.
    pub fn write_xz(path: &Path, data: &[u8]) {
        let mut encoder = liblzma::write::XzEncoder::new(File::create(path).unwrap(), 6);
        encoder.write_all(data).unwrap();
        encoder.finish().unwrap();
    }

    /// Writes `data` gzip-compressed to `path`, as older releases did.
    pub fn write_gzip(path: &Path, data: &[u8]) {
        let mut encoder =
            flate2::write::GzEncoder::new(File::create(path).unwrap(), flate2::Compression::fast());
        encoder.write_all(data).unwrap();
        encoder.finish().unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{write_gzip, write_xz};
    use super::*;

    fn read_all(path: &Path) -> io::Result<Vec<u8>> {
        let mut out = Vec::new();
        unpacked(path)?.read_to_end(&mut out)?;
        Ok(out)
    }

    #[test]
    fn xz_and_gzip_both_unpack() {
        let dir = tempfile::tempdir().unwrap();
        let data = b"Le lit est grand.".repeat(100);
        let xz = dir.path().join("a.xz");
        let gz = dir.path().join("a.gz");
        write_xz(&xz, &data);
        write_gzip(&gz, &data);
        assert_eq!(read_all(&xz).unwrap(), data);
        assert_eq!(read_all(&gz).unwrap(), data);
    }

    #[test]
    fn other_files_and_cut_off_downloads_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let plain = dir.path().join("plain");
        std::fs::write(&plain, b"SQLite format 3").unwrap();
        assert_eq!(
            unpacked(&plain).err().unwrap().kind(),
            io::ErrorKind::InvalidData
        );
        let empty = dir.path().join("empty");
        std::fs::write(&empty, b"").unwrap();
        assert!(unpacked(&empty).is_err());
        let xz = dir.path().join("cut.xz");
        write_xz(&xz, &b"Le lit est grand.".repeat(1000));
        let bytes = std::fs::read(&xz).unwrap();
        std::fs::write(&xz, &bytes[..bytes.len() / 2]).unwrap();
        assert!(read_all(&xz).is_err());
    }
}
