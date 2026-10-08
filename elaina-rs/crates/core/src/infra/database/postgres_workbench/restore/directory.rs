//! Bound ZIP metadata before ZipArchive allocates it. zip's name index silently
//! coalesces duplicate entries, so inspect the raw central directory first.
use super::{invalid, MAX_ENTRIES};
use crate::Result;
use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

fn u16_at(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(bytes[offset..offset + 2].try_into().unwrap())
}
fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}
fn u64_at(bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes(bytes[offset..offset + 8].try_into().unwrap())
}

pub(in crate::infra::database::postgres_workbench) fn validate(file: &mut File) -> Result<()> {
    let length = file.metadata()?.len();
    let tail_length = length.min(65_557);
    file.seek(SeekFrom::End(-(tail_length as i64)))?;
    let mut tail = vec![0; tail_length as usize];
    file.read_exact(&mut tail)?;
    let position = (0..tail.len().saturating_sub(21))
        .rev()
        .find(|&position| {
            tail[position..].starts_with(b"PK\x05\x06")
                && position + 22 + u16_at(&tail, position + 20) as usize == tail.len()
        })
        .ok_or_else(|| invalid("ZIP 结束记录无效"))?;
    let end_offset = length - tail_length + position as u64;
    let end = &tail[position..];
    if u16_at(end, 4) != 0 || u16_at(end, 6) != 0 || u16_at(end, 8) != u16_at(end, 10) {
        return Err(invalid("不支持分卷 ZIP"));
    }
    let (mut count, mut size, mut offset) = (
        u16_at(end, 10) as u64,
        u32_at(end, 12) as u64,
        u32_at(end, 16) as u64,
    );
    let mut directory_end = end_offset;
    if count == u16::MAX as u64 || size == u32::MAX as u64 || offset == u32::MAX as u64 {
        let locator_offset = end_offset
            .checked_sub(20)
            .ok_or_else(|| invalid("ZIP64 定位记录缺失"))?;
        file.seek(SeekFrom::Start(locator_offset))?;
        let mut locator = [0; 20];
        file.read_exact(&mut locator)?;
        if !locator.starts_with(b"PK\x06\x07")
            || u32_at(&locator, 4) != 0
            || u32_at(&locator, 16) != 1
        {
            return Err(invalid("ZIP64 定位记录无效"));
        }
        directory_end = u64_at(&locator, 8);
        if directory_end.checked_add(56) != Some(locator_offset) {
            return Err(invalid("ZIP64 结束记录大小无效"));
        }
        file.seek(SeekFrom::Start(directory_end))?;
        let mut end64 = [0; 56];
        file.read_exact(&mut end64)?;
        if !end64.starts_with(b"PK\x06\x06")
            || u64_at(&end64, 4) != 44
            || u32_at(&end64, 16) != 0
            || u32_at(&end64, 20) != 0
            || u64_at(&end64, 24) != u64_at(&end64, 32)
        {
            return Err(invalid("ZIP64 结束记录无效"));
        }
        (count, size, offset) = (u64_at(&end64, 32), u64_at(&end64, 40), u64_at(&end64, 48));
    }
    if count > MAX_ENTRIES as u64
        || size > 16 * 1024 * 1024
        || offset.checked_add(size) != Some(directory_end)
    {
        return Err(invalid("ZIP 中央目录过大或范围无效"));
    }
    file.seek(SeekFrom::Start(offset))?;
    let mut names = HashSet::new();
    for _ in 0..count {
        let mut header = [0; 46];
        file.read_exact(&mut header)?;
        if !header.starts_with(b"PK\x01\x02") {
            return Err(invalid("ZIP 中央目录条目无效"));
        }
        let name_length = u16_at(&header, 28) as usize;
        let extra_length = u16_at(&header, 30) as u64;
        let comment_length = u16_at(&header, 32) as u64;
        if name_length > 128 || extra_length > 4096 || comment_length > 4096 {
            return Err(invalid("ZIP 条目元数据过大"));
        }
        let mut name = vec![0; name_length];
        file.read_exact(&mut name)?;
        if !names.insert(name) {
            return Err(invalid("ZIP 包含重复条目"));
        }
        if file.seek(SeekFrom::Current((extra_length + comment_length) as i64))? > directory_end {
            return Err(invalid("ZIP 中央目录条目越界"));
        }
    }
    if file.stream_position()? != directory_end {
        return Err(invalid("ZIP 中央目录数量不符"));
    }
    file.seek(SeekFrom::Start(0))?;
    Ok(())
}
