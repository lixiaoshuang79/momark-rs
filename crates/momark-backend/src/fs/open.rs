//! 打开文件用于读取：文件信息、开头的一段和内容。

#[cfg(test)]
mod tests;

#[cfg(target_arch = "wasm32")]
use std::io::{self, Cursor, Read};
#[cfg(not(target_arch = "wasm32"))]
use std::io::{self, Read, Seek};
use std::path::Path;
#[cfg(target_arch = "wasm32")]
use std::sync::Arc;

use super::Metadata;

/// 打开的文件：文件信息、开头的一段，以及读取全部内容或换成 [`Handle`] 的入口。
///
/// 三者取自同一次打开，其间文件被其他程序改名替换时读到的仍是打开时的那个文件。
pub struct Opened {
    /// 打开时的文件信息。
    pub metadata: Metadata,
    /// 文件开头的若干字节，长度不超过 [`open`] 的 `sniff`；文件更短时是全部内容。
    pub head: Vec<u8>,
    #[cfg(not(target_arch = "wasm32"))]
    file: std::fs::File,
    #[cfg(target_arch = "wasm32")]
    bytes: Arc<Vec<u8>>,
}

impl Opened {
    /// 返回从文件开头顺序读取内容的读取器；每次调用都从开头开始。
    ///
    /// # Errors
    ///
    /// 无法回到文件开头时返回对应的 `io::Error`。
    pub fn reader(&mut self) -> io::Result<Box<dyn Read + '_>> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.file.rewind()?;
            Ok(Box::new(&mut self.file))
        }
        #[cfg(target_arch = "wasm32")]
        {
            Ok(Box::new(Cursor::new(self.bytes.as_slice())))
        }
    }

    /// 换成可按偏移读取的句柄。
    pub fn into_handle(self) -> Handle {
        #[cfg(not(target_arch = "wasm32"))]
        return Handle(self.file);
        #[cfg(target_arch = "wasm32")]
        return Handle {
            metadata: self.metadata,
            bytes: self.bytes,
        };
    }
}

/// 可按偏移读取的文件句柄。
///
/// 句柄存在期间，文件被改名替换后读到的仍是打开时的内容；文件被原地修改时读到修改后的内容，
/// 用 [`Handle::metadata`] 发现。可以在多个线程上同时读取。
#[derive(Debug)]
#[cfg(not(target_arch = "wasm32"))]
pub struct Handle(std::fs::File);

/// 可按偏移读取的内存文件句柄（`wasm32`）。
#[derive(Debug)]
#[cfg(target_arch = "wasm32")]
pub struct Handle {
    metadata: Metadata,
    bytes: Arc<Vec<u8>>,
}

impl Handle {
    /// 返回句柄指向的文件此刻的信息。句柄不经过路径，文件改名后仍是同一个文件。
    ///
    /// # Errors
    ///
    /// 与 `std::fs::File::metadata` 相同。
    pub fn metadata(&self) -> io::Result<Metadata> {
        #[cfg(not(target_arch = "wasm32"))]
        return self.0.metadata().map(|m| Metadata::from(&m));
        #[cfg(target_arch = "wasm32")]
        return Ok(self.metadata);
    }

    /// 从字节偏移 `offset` 处读取，至多填满 `buf`，返回读到的字节数；到达文件末尾时返回 0。
    ///
    /// # Errors
    ///
    /// 与系统的按偏移读取（Unix 的 `pread`，Windows 的 `seek_read`）相同，包括被信号中断。
    pub fn read_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        #[cfg(unix)]
        return std::os::unix::fs::FileExt::read_at(&self.0, buf, offset);
        #[cfg(windows)]
        return std::os::windows::fs::FileExt::seek_read(&self.0, buf, offset);
        #[cfg(target_arch = "wasm32")]
        {
            let start = usize::try_from(offset).unwrap_or(self.bytes.len());
            if start >= self.bytes.len() || buf.is_empty() {
                return Ok(0);
            }
            let n = buf.len().min(self.bytes.len() - start);
            buf[..n].copy_from_slice(&self.bytes[start..start + n]);
            Ok(n)
        }
    }

    /// 从字节偏移 `offset` 处读满 `buf` 或读到文件末尾，返回读到的字节数。
    ///
    /// # Errors
    ///
    /// 与 [`Self::read_at`] 相同；被信号中断时重试。
    pub fn read_full(&self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        let mut filled = 0;
        while filled < buf.len() {
            match self.read_at(offset + filled as u64, &mut buf[filled..]) {
                Ok(0) => break,
                Ok(n) => filled += n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(filled)
    }

    /// 复制句柄，两个句柄指向同一个文件。
    ///
    /// # Errors
    ///
    /// 与 `std::fs::File::try_clone` 相同。
    pub fn try_clone(&self) -> io::Result<Self> {
        #[cfg(not(target_arch = "wasm32"))]
        return Ok(Self(self.0.try_clone()?));
        #[cfg(target_arch = "wasm32")]
        return Ok(Self {
            metadata: self.metadata,
            bytes: Arc::clone(&self.bytes),
        });
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl From<std::fs::File> for Handle {
    fn from(file: std::fs::File) -> Self {
        Self(file)
    }
}

/// 打开 `path` 用于读取，并读出开头至多 `sniff` 字节。
///
/// # Errors
///
/// 与 `std::fs::File::open` 和读取相同。
pub fn open(path: impl AsRef<Path>, sniff: usize) -> io::Result<Opened> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut file = std::fs::File::open(path.as_ref())?;
        let metadata = Metadata::from(&file.metadata()?);
        let mut head = Vec::with_capacity(sniff);
        (&mut file).take(sniff as u64).read_to_end(&mut head)?;
        Ok(Opened {
            metadata,
            head,
            file,
        })
    }
    #[cfg(target_arch = "wasm32")]
    {
        let (metadata, bytes) = crate::vfs::open_bytes(path.as_ref())?;
        let head = bytes[..sniff.min(bytes.len())].to_vec();
        Ok(Opened {
            metadata,
            head,
            bytes,
        })
    }
}
