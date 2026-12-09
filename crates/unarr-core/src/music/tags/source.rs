//! What a reader reads from: a file, read by ranges, or bytes in memory
//! (the tests). A reader asks only for the ranges TagLib reads: the tags
//! at both ends and the stream's first headers, never the audio.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

pub enum Source {
    File { file: File, len: usize },
    Memory(Vec<u8>),
}

impl Source {
    pub fn open(file: File) -> std::io::Result<Source> {
        let len = usize::try_from(file.metadata()?.len()).unwrap_or(usize::MAX);
        Ok(Source::File { file, len })
    }

    pub fn len(&self) -> usize {
        match self {
            Source::File { len, .. } => *len,
            Source::Memory(d) => d.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Up to `n` bytes at `offset`: fewer at the end of the file, none
    /// past it.
    pub fn read(&mut self, offset: usize, n: usize) -> std::io::Result<Vec<u8>> {
        let len = self.len();
        if offset >= len {
            return Ok(Vec::new());
        }
        let n = n.min(len - offset);
        match self {
            Source::Memory(d) => Ok(d[offset..offset + n].to_vec()),
            Source::File { file, .. } => {
                file.seek(SeekFrom::Start(offset as u64))?;
                let mut buf = Vec::with_capacity(n);
                file.by_ref().take(n as u64).read_to_end(&mut buf)?;
                Ok(buf)
            }
        }
    }
}
