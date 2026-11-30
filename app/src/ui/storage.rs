//! Хранилище: на wasm — localStorage через свой маленький JS-плагин (web/rdg_storage.js),
//! на нативе — файл рядом с рабочей папкой. Ошибки записи не роняют игру (Safari private mode).
#[cfg(target_arch = "wasm32")]
mod imp {
    #[link(wasm_import_module = "env")]
    extern "C" {
        fn rdg_storage_set(kp: *const u8, kl: u32, vp: *const u8, vl: u32) -> i32;
        fn rdg_storage_len(kp: *const u8, kl: u32) -> i32;
        fn rdg_storage_take(dst: *mut u8, cap: u32) -> u32;
        fn rdg_storage_remove(kp: *const u8, kl: u32);
        fn rdg_storage_stash(kp: *const u8, kl: u32, vp: *const u8, vl: u32);
        fn rdg_load_progress(done: u32, total: u32, phase: u32);
        fn rdg_ui_ready();
        fn rdg_prompt_export(vp: *const u8, vl: u32) -> i32;
        fn rdg_prompt_import() -> i32;
    }
    pub fn set(k: &str, v: &str) -> bool { unsafe { rdg_storage_set(k.as_ptr(), k.len() as u32, v.as_ptr(), v.len() as u32) == 1 } }
    pub fn get(k: &str) -> Option<String> {
        let n = unsafe { rdg_storage_len(k.as_ptr(), k.len() as u32) };
        if n < 0 { return None; }
        let mut buf = vec![0u8; n as usize];
        let got = unsafe { rdg_storage_take(buf.as_mut_ptr(), n as u32) } as usize;
        buf.truncate(got);
        String::from_utf8(buf).ok()
    }
    pub fn remove(k: &str) { unsafe { rdg_storage_remove(k.as_ptr(), k.len() as u32) } }
    pub fn stash(k: &str, v: &str) { unsafe { rdg_storage_stash(k.as_ptr(), k.len() as u32, v.as_ptr(), v.len() as u32) } }
    pub fn report_progress(done: u32, total: u32, phase: u32) { unsafe { rdg_load_progress(done, total, phase) } }
    pub fn notify_ready() { unsafe { rdg_ui_ready() } }
    pub fn prompt_export(code: &str) -> bool { unsafe { rdg_prompt_export(code.as_ptr(), code.len() as u32) == 1 } }
    pub fn prompt_import() -> Option<String> {
        let n = unsafe { rdg_prompt_import() };
        if n < 0 { return None; }
        let mut buf = vec![0u8; n as usize];
        let got = unsafe { rdg_storage_take(buf.as_mut_ptr(), n as u32) } as usize;
        buf.truncate(got);
        String::from_utf8(buf).ok()
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    fn path(k: &str) -> std::path::PathBuf { std::path::PathBuf::from(format!("{}.json", k.replace(['/', '\\'], "_"))) }
    pub fn set(k: &str, v: &str) -> bool { std::fs::write(path(k), v).is_ok() }
    pub fn get(k: &str) -> Option<String> { std::fs::read_to_string(path(k)).ok() }
    pub fn remove(k: &str) { let _ = std::fs::remove_file(path(k)); }
    pub fn stash(k: &str, v: &str) { let _ = set(k, v); }
    pub fn report_progress(_done: u32, _total: u32, _phase: u32) {}
    pub fn notify_ready() {}
    pub fn prompt_export(code: &str) -> bool { std::fs::write("monetopolis.export.txt", code).is_ok() }
    pub fn prompt_import() -> Option<String> { std::fs::read_to_string("monetopolis.export.txt").ok() }
}

pub use imp::{get, notify_ready, prompt_export, prompt_import, remove, report_progress, set, stash};
