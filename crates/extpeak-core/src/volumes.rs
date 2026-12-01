//! Reader rantai volume untuk arsip multi-volume: pola
//! `nama.001`, `nama.002`, … dan `nama.z01`, …, `nama.zip`.
//! Volume digabung menjadi satu aliran Read+Seek sehingga backend
//! ZIP/7Z/TAR tidak perlu tahu soal pemecahan.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

fn split_name(path: &Path) -> Option<(PathBuf, String)> {
    let name = path.file_name()?.to_string_lossy().into_owned();
    Some((path.to_path_buf(), name))
}

fn sibling(path: &Path, name: &str) -> PathBuf {
    path.with_file_name(name)
}

/// Temukan semua volume berurutan mulai dari `first`.
/// Mengembalikan daftar berisi `first` saja bila bukan pola volume.
pub fn discover_volumes(first: &Path) -> Vec<PathBuf> {
    let Some((_, name)) = split_name(first) else {
        return vec![first.to_path_buf()];
    };
    let lower = name.to_lowercase();

    // Pola .z01 .. .zNN lalu .zip
    if let Some(stem) = lower.strip_suffix(".z01") {
        let stem_orig = &name[..name.len() - 4];
        let mut volumes = vec![first.to_path_buf()];
        for n in 2..=999u32 {
            let candidate = sibling(first, &format!("{stem_orig}.z{n:02}"));
            if candidate.exists() {
                volumes.push(candidate);
            } else {
                break;
            }
        }
        let zip_final = sibling(first, &format!("{stem_orig}.zip"));
        if zip_final.exists() {
            volumes.push(zip_final);
        }
        let _ = stem;
        return volumes;
    }
    // Membuka .zip final dari set .z01: rantai dimulai dari .z01.
    if lower.ends_with(".zip") {
        let stem_orig = &name[..name.len() - 4];
        let z01 = sibling(first, &format!("{stem_orig}.z01"));
        if z01.exists() {
            return discover_volumes(&z01);
        }
        return vec![first.to_path_buf()];
    }
    // Pola .001 .. .999 (termasuk .7z.001, .tar.gz.001, .zip.001)
    if let Some(dot) = name.rfind('.') {
        let ext = &name[dot + 1..];
        if ext.len() == 3 && ext.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(start) = ext.parse::<u32>() {
                if start == 1 {
                    let stem_orig = &name[..dot];
                    let mut volumes = vec![first.to_path_buf()];
                    for n in 2..=999u32 {
                        let candidate = sibling(first, &format!("{stem_orig}.{n:03}"));
                        if candidate.exists() {
                            volumes.push(candidate);
                        } else {
                            break;
                        }
                    }
                    return volumes;
                }
            }
        }
    }
    vec![first.to_path_buf()]
}

fn check_volume_gaps(first: &Path, discovered: &[PathBuf]) -> io::Result<()> {
    let name = first
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let lower = name.to_lowercase();
    let missing = |candidate: &str| {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("volume hilang: {candidate}"),
        )
    };
    if lower.ends_with(".z01") {
        let stem = &name[..name.len() - 4];
        let mut highest = 1u32;
        for n in 2..=99u32 {
            if sibling(first, &format!("{stem}.z{n:02}")).exists() {
                highest = n;
            }
        }
        for n in 2..=highest {
            let candidate = format!("{stem}.z{n:02}");
            if !sibling(first, &candidate).exists() {
                return Err(missing(&candidate));
            }
        }
        if !sibling(first, &format!("{stem}.zip")).exists() && discovered.len() > 1 {
            return Err(missing(&format!("{stem}.zip")));
        }
    } else if let Some(dot) = name.rfind('.') {
        let ext = &name[dot + 1..];
        if ext.len() == 3 && ext.chars().all(|c| c.is_ascii_digit()) {
            let stem = &name[..dot];
            let mut highest = 1u32;
            for n in 2..=999u32 {
                if sibling(first, &format!("{stem}.{n:03}")).exists() {
                    highest = n;
                }
            }
            for n in 2..=highest {
                let candidate = format!("{stem}.{n:03}");
                if !sibling(first, &candidate).exists() {
                    return Err(missing(&candidate));
                }
            }
        }
    }
    Ok(())
}

/// Total ukuran semua volume (untuk rasio zip bomb).
pub fn total_size(first: &Path) -> u64 {
    discover_volumes(first)
        .iter()
        .filter_map(|p| std::fs::metadata(p).ok())
        .map(|m| m.len())
        .sum()
}

/// Read+Seek di atas rantai volume.
pub struct VolumeReader {
    volumes: Vec<(PathBuf, u64)>,
    total: u64,
    pos: u64,
    current: Option<(usize, File)>,
    /// Byte stub SFX yang dilewati di awal volume pertama.
    skip: u64,
}

impl VolumeReader {
    pub fn open(first: &Path) -> io::Result<Self> {
        let discovered = discover_volumes(first);
        check_volume_gaps(first, &discovered)?;
        let mut volumes = Vec::new();
        let mut total: u64 = 0;
        for path in discovered {
            let len = std::fs::metadata(&path)?.len();
            total = total.saturating_add(len);
            volumes.push((path, len));
        }
        if volumes.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "volume tidak ditemukan",
            ));
        }
        Ok(VolumeReader {
            volumes,
            total,
            pos: 0,
            current: None,
            skip: 0,
        })
    }

    /// Buka dengan melewati `skip` byte pertama volume pertama
    /// (stub SFX .exe di depan arsip 7Z tertanam).
    pub fn open_skipping(first: &Path, skip: u64) -> io::Result<Self> {
        let mut reader = Self::open(first)?;
        if skip >= reader.total {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "offset SFX di luar file",
            ));
        }
        reader.skip = skip;
        reader.total -= skip;
        Ok(reader)
    }

    fn locate(&self, pos: u64) -> Option<(usize, u64)> {
        let mut offset = 0u64;
        for (i, (_, len)) in self.volumes.iter().enumerate() {
            let effective = if i == 0 { len.saturating_sub(self.skip) } else { *len };
            if pos < offset.saturating_add(effective) {
                let inner = pos - offset + if i == 0 { self.skip } else { 0 };
                return Some((i, inner));
            }
            offset = offset.saturating_add(effective);
        }
        None
    }

    fn file_at(&mut self, index: usize, offset: u64) -> io::Result<&mut File> {
        let needs_open = match &self.current {
            Some((i, _)) => *i != index,
            None => true,
        };
        if needs_open {
            let file = File::open(&self.volumes[index].0)?;
            self.current = Some((index, file));
        }
        let (_, file) = self
            .current
            .as_mut()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "volume tidak terbuka"))?;
        file.seek(SeekFrom::Start(offset))?;
        Ok(file)
    }
}

impl Read for VolumeReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() || self.pos >= self.total {
            return Ok(0);
        }
        let Some((index, offset)) = self.locate(self.pos) else {
            return Ok(0);
        };
        let remaining_in_volume = self.volumes[index].1.saturating_sub(offset);
        let want = (buf.len() as u64).min(remaining_in_volume) as usize;
        let file = self.file_at(index, offset)?;
        let n = file.read(&mut buf[..want])?;
        self.pos = self.pos.saturating_add(n as u64);
        Ok(n)
    }
}

impl Seek for VolumeReader {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let target = match pos {
            SeekFrom::Start(n) => n as i128,
            SeekFrom::End(n) => self.total as i128 + n as i128,
            SeekFrom::Current(n) => self.pos as i128 + n as i128,
        };
        if target < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "seek sebelum awal arsip",
            ));
        }
        self.pos = target as u64;
        Ok(self.pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn read_and_seek_across_volumes() {
        let dir = std::env::temp_dir().join(format!("extpeak-volunit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp");
        std::fs::write(dir.join("a.bin.001"), b"01234").expect("v1");
        std::fs::write(dir.join("a.bin.002"), b"56789").expect("v2");
        let mut reader = VolumeReader::open(&dir.join("a.bin.001")).expect("open");
        let mut all = Vec::new();
        reader.read_to_end(&mut all).expect("read");
        assert_eq!(all, b"0123456789");
        reader.seek(SeekFrom::Start(3)).expect("seek");
        let mut buf = [0u8; 4];
        reader.read_exact(&mut buf).expect("read_exact");
        assert_eq!(&buf, b"3456");
        let mut w = Vec::new();
        w.write_all(&all).expect("tulis");
    }
}
