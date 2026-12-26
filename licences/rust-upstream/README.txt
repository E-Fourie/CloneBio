Licence texts for Rust crates whose published .crate package carries no licence file (the file lives only in the upstream
repository, at the workspace root). Fetched 2026-12-24 from the upstream repositories' default branch with the GitHub contents API,
unchanged. scripts/gen-rust-notices.py includes them in THIRD-PARTY-NOTICES-RUST.txt under the crates named below.

egui-*       github.com/emilk/egui            LICENSE-MIT, LICENSE-APACHE   -> egui, ecolor, emath, epaint, eframe, egui-wgpu, egui-winit, egui_glow
objc2-*      github.com/madsmtm/objc2         LICENSE-MIT/APACHE/ZLIB.txt   -> objc2*, block2, dispatch2, objc-sys
clipboard-win-LICENSE  github.com/DoumanAsh/clipboard-win  LICENSE
hexf-LICENSE github.com/lifthrasiir/hexf      LICENSE
jni-*        github.com/jni-rs/jni-rs         LICENSE-MIT, LICENSE-APACHE   -> jni, jni-macros
jnisys-*     github.com/jni-rs/jni-sys        LICENSE-MIT, LICENSE-APACHE   -> jni-sys-macros
ndk-*        github.com/rust-mobile/ndk       LICENSE-MIT, LICENSE-APACHE   -> ndk, ndk-sys
ndkctx-*     github.com/rust-windowing/android-ndk-rs  LICENSE-MIT, LICENSE-APACHE -> ndk-context
prof-*       github.com/aclysma/profiling     LICENSE-MIT, LICENSE-APACHE   -> profiling
accesskit-*  github.com/AccessKit/accesskit    LICENSE-MIT, LICENSE-APACHE   -> accesskit, accesskit_atspi_common, accesskit_consumer, accesskit_macos, accesskit_unix, accesskit_windows, accesskit_winit (fetched 2026-12-26)
atspi-*      github.com/odilia-app/atspi      atspi-proxies/LICENSE-MIT.txt, LICENSE-APACHE2.txt  -> atspi-proxies (fetched 2026-12-26)

Not found upstream (no licence file in the package or the repository): dispatch 0.2.0 (declares MIT, author Steven Sheldon,
github.com/SSheldon/rust-dispatch) and r-efi 7.2.0 (UEFI-only; declares MIT OR Apache-2.0 OR LGPL-2.1-or-later). Their notices state
this plainly. No copyright line has been invented for them.
