#![no_std]

const PAGE: u64 = 4096;
const MAX_LOAD: usize = 8;
const MAX_BYTES: u64 = 2 * 1024 * 1024;
const USER_IMAGE_END: u64 = 0x4000_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Header,
    Unsupported,
    Bounds,
    Alignment,
    Permissions,
    Overlap,
    Entry,
    Limit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protection {
    Read,
    Write,
    Execute,
}

#[derive(Clone, Copy, Debug)]
pub struct Segment<'a> {
    pub base: u64,
    pub end: u64,
    pub protection: Protection,
    pub bytes: &'a [u8],
}

pub struct Image<'a> {
    pub entry: u64,
    loads: [Option<Segment<'a>>; MAX_LOAD],
}

impl<'a> Image<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, Error> {
        let magic = bytes.get(..16).ok_or(Error::Header)?;
        if magic[..7] != *b"\x7fELF\x02\x01\x01" {
            return Err(Error::Header);
        }
        if get::<2>(bytes, 16)? != 2 || get::<2>(bytes, 18)? != 62 || get::<4>(bytes, 20)? != 1 {
            return Err(Error::Unsupported);
        }
        if get::<2>(bytes, 52)? != 64 || get::<2>(bytes, 54)? != 56 {
            return Err(Error::Header);
        }
        let entry = get::<8>(bytes, 24)?;
        let start = get::<8>(bytes, 32)?;
        let count = get::<2>(bytes, 56)?;
        if !(1..=32).contains(&count) {
            return Err(Error::Limit);
        }
        let end = start.checked_add(count * 56).ok_or(Error::Bounds)?;
        if start < 64 || end > bytes.len() as u64 {
            return Err(Error::Bounds);
        }

        let mut image = Self {
            entry,
            loads: [None; MAX_LOAD],
        };
        let mut total = 0;
        for header in bytes[start as usize..end as usize].chunks_exact(56) {
            match get::<4>(header, 0)? {
                0 => continue,                                        // PT_NULL
                1 => {}                                               // PT_LOAD
                0x6474_e551 if get::<4>(header, 4)? == 6 => continue, // RW PT_GNU_STACK
                _ => return Err(Error::Unsupported),
            }
            let protection = match get::<4>(header, 4)? {
                4 => Protection::Read,
                5 => Protection::Execute,
                6 => Protection::Write,
                _ => return Err(Error::Permissions),
            };
            let offset = get::<8>(header, 8)?;
            let base = get::<8>(header, 16)?;
            let file = get::<8>(header, 32)?;
            let memory = get::<8>(header, 40)?;
            let alignment = get::<8>(header, 48)?;
            if memory == 0 && file == 0 {
                continue;
            }
            if file > memory {
                return Err(Error::Bounds);
            }
            if !alignment.is_power_of_two()
                || alignment < PAGE
                || base % alignment != offset % alignment
                || !base.is_multiple_of(PAGE)
            {
                return Err(Error::Alignment);
            }
            let end = base.checked_add(memory).ok_or(Error::Bounds)?;
            let end = end.checked_next_multiple_of(PAGE).ok_or(Error::Bounds)?;
            if base < PAGE || end > USER_IMAGE_END {
                return Err(Error::Bounds);
            }
            total += end - base;
            if total > MAX_BYTES {
                return Err(Error::Limit);
            }
            let file_end = offset.checked_add(file).ok_or(Error::Bounds)?;
            if file_end > bytes.len() as u64 {
                return Err(Error::Bounds);
            }
            if image.segments().any(|seg| base < seg.end && seg.base < end) {
                return Err(Error::Overlap);
            }
            let slot = image
                .loads
                .iter_mut()
                .find(|slot| slot.is_none())
                .ok_or(Error::Limit)?;
            *slot = Some(Segment {
                base,
                end,
                protection,
                bytes: &bytes[offset as usize..file_end as usize],
            });
        }

        if !image.segments().any(|seg| {
            seg.protection == Protection::Execute
                && (seg.base..seg.base + seg.bytes.len() as u64).contains(&entry)
        }) {
            return Err(Error::Entry);
        }
        Ok(image)
    }

    pub fn segments(&self) -> impl Iterator<Item = Segment<'a>> + '_ {
        self.loads.iter().flatten().copied()
    }
}

fn get<const N: usize>(bytes: &[u8], start: usize) -> Result<u64, Error> {
    let original = bytes.get(start..start + N).ok_or(Error::Bounds)?;
    let mut integer = [0u8; 8];
    integer[..N].copy_from_slice(original);
    Ok(u64::from_le_bytes(integer))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> [u8; 4097] {
        let mut bytes = [0u8; 4097];
        bytes[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
        bytes[16] = 2;
        bytes[18] = 62;
        bytes[20] = 1;
        bytes[24..32].copy_from_slice(&0x400000u64.to_le_bytes());
        bytes[32] = 64;
        bytes[52] = 64;
        bytes[54] = 56;
        bytes[56] = 1;
        bytes[64] = 1;
        bytes[68] = 5;
        bytes[72..80].copy_from_slice(&PAGE.to_le_bytes());
        bytes[80..88].copy_from_slice(&0x400000u64.to_le_bytes());
        bytes[96] = 1;
        bytes[104] = 2;
        bytes[112..120].copy_from_slice(&PAGE.to_le_bytes());
        bytes[4096] = 0xf4;
        bytes
    }

    #[test]
    fn reads_load_and_file_backed_entry() {
        let bytes = sample();
        let image = Image::parse(&bytes).unwrap();
        let segment = image.segments().next().unwrap();
        assert_eq!(segment.bytes, &[0xf4]);
        assert_eq!(segment.end, 0x401000);
        assert_eq!(image.entry, 0x400000);
    }

    #[test]
    fn rejects_unsupported_and_truncated_objects() {
        let mut bytes = sample();
        assert!(matches!(Image::parse(&bytes[..4096]), Err(Error::Bounds)));
        assert!(matches!(Image::parse(&bytes[..16]), Err(Error::Bounds)));
        bytes[18] = 183;
        assert!(matches!(Image::parse(&bytes), Err(Error::Unsupported)));
        bytes[0] = 0;
        assert!(matches!(Image::parse(&bytes), Err(Error::Header)));
    }

    #[test]
    fn rejects_wx_bad_alignment_and_non_executable_entry() {
        let mut bytes = sample();
        bytes[68] = 7;
        assert!(matches!(Image::parse(&bytes), Err(Error::Permissions)));
        bytes[68] = 4;
        assert!(matches!(Image::parse(&bytes), Err(Error::Entry)));
        bytes[68] = 5;
        bytes[112] = 1;
        assert!(matches!(Image::parse(&bytes), Err(Error::Alignment)));
    }

    #[test]
    fn rejects_overlapping_loads_and_overflow() {
        let mut bytes = sample();
        bytes.copy_within(64..120, 120);
        bytes[56] = 2;
        assert!(matches!(Image::parse(&bytes), Err(Error::Overlap)));
        bytes[104..112].fill(0xff);
        assert!(matches!(Image::parse(&bytes), Err(Error::Bounds)));
    }
}
