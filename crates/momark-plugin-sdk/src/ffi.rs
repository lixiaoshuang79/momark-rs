//! `wasm32` 线性内存分配与 ABI 打包底层原语，由 [`crate::export_plugin!`] 宏内部调用。

/// 当前 SDK 实现的 ABI 版本号。
pub const ABI_VERSION: i32 = 1;

/// 分配 `len` 字节的线性内存缓冲区，供宿主写入请求或返回给插件。
pub fn alloc_buffer(len: i32) -> i32 {
    if len <= 0 {
        return 0;
    }
    let size = len as usize;
    let mut buf = Vec::<u8>::with_capacity(size);
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr as usize as i32
}

/// 释放由 [`alloc_buffer`] 或 [`into_packed_output`] 分配的缓冲区。
///
/// # Safety
///
/// `ptr` 必须是由本模块分配器分配且尚未释放的缓冲区首地址，`len` 必须与其分配容量一致。
pub unsafe fn dealloc_buffer(ptr: i32, len: i32) {
    if ptr <= 0 || len <= 0 {
        return;
    }
    let size = len as usize;
    // SAFETY: 调用方保证 `(ptr, len)` 源自本模块分配且未重复释放。
    let _ = unsafe { Vec::from_raw_parts(ptr as usize as *mut u8, 0, size) };
}

/// 从线性内存读取请求字节切片（只读借用）。
///
/// # Safety
///
/// `ptr` 必须指向至少 `len` 字节的有效已初始化线性内存。
pub unsafe fn read_input<'a>(ptr: i32, len: i32) -> &'a [u8] {
    if ptr <= 0 || len <= 0 {
        return &[];
    }
    // SAFETY: 宿主通过 `momark_alloc(len)` 分配并完整写入了 `len` 字节。
    unsafe { std::slice::from_raw_parts(ptr as usize as *const u8, len as usize) }
}

/// 将输出 `Vec<u8>` 转为精确容量并移交所有权给宿主，返回打包的 `(ptr << 32) | len`。
pub fn into_packed_output(mut bytes: Vec<u8>) -> i64 {
    bytes.shrink_to_fit();
    let ptr = bytes.as_mut_ptr() as usize as u32;
    let len = bytes.len() as u32;
    std::mem::forget(bytes);
    ((u64::from(ptr) << 32) | u64::from(len)) as i64
}
