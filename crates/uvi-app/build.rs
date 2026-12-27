use std::path::PathBuf;

// EN: H3 — embed the application manifest (asInvoker, PerMonitorV2, longPathAware) via the MSVC linker.
// VI: H3 — nhúng manifest ứng dụng (asInvoker, PerMonitorV2, longPathAware) qua linker MSVC.
fn main() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("uvi.exe.manifest");
    println!("cargo:rerun-if-changed=uvi.exe.manifest");
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!(
        "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
        manifest.display()
    );

    // EN: D24/D30 — embed the flat lowercase `uvi` icon as an executable resource for Explorer/taskbar shortcuts.
    // VI: D24/D30 — nhúng icon `uvi` thường màu phẳng thành resource của tệp thực thi cho Explorer/lối tắt taskbar.
    // EN: Fail the build if rc.exe is missing; silently falling back to Windows' generic icon hides the bug.
    // VI: Báo lỗi build nếu thiếu rc.exe; âm thầm rơi về icon mặc định của Windows sẽ che mất lỗi.
    // EN: B9 — embed_resource emits no rerun directives; track the resource script and icon explicitly.
    // VI: B9 — embed_resource không tự phát directive rerun; theo dõi tường minh tệp resource và icon.
    println!("cargo:rerun-if-changed=uvi.rc");
    println!("cargo:rerun-if-changed=assets/uvi.ico");
    embed_resource::compile("uvi.rc", embed_resource::NONE)
        .manifest_required()
        .expect("khong nhung duoc icon uvi.rc vao uvi.exe");
}
