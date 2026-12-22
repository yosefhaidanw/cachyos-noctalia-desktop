//! glibc malloc tuning (docs: mallopt(3), malloc_trim(3)). GTK allocates a page's widgets in many
//! small pieces; after the page is gone the freed memory stays in the heap's free lists and the
//! process keeps its size. Large blocks go to their own mappings (returned at once when freed) and
//! the heap is trimmed after each page change. Not glibc: nothing to do.

#[cfg(all(target_os = "linux", target_env = "gnu"))]
mod imp {
    extern "C" {
        fn mallopt(param: i32, value: i32) -> i32;
        fn malloc_trim(pad: usize) -> i32;
    }
    /// M_MMAP_THRESHOLD in <malloc.h>
    const M_MMAP_THRESHOLD: i32 = -3;

    pub fn tune() {
        // a fixed 128 KiB threshold (glibc's own starting value, which it otherwise raises up to
        // 32 MiB after the first large free, keeping later large blocks in the heap)
        unsafe { mallopt(M_MMAP_THRESHOLD, 128 * 1024) };
    }

    pub fn trim() {
        unsafe { malloc_trim(0) };
    }
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
mod imp {
    pub fn tune() {}
    pub fn trim() {}
}

/// Call first thing in main(), before any thread starts.
pub fn tune() {
    imp::tune();
}

/// Give the free memory in the heap back to the system (0.1–2 ms).
pub fn trim() {
    imp::trim();
}
