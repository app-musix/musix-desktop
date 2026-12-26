fn main() {
    tauri_build::try_build(
        tauri_build::Attributes::new().app_manifest(
            tauri_build::AppManifest::new().commands(&[
                "get_server",
                "save_server",
                "probe_server",
                "desktop_get_info",
                "desktop_get_update_state",
                "desktop_check_update",
                "desktop_install_update",
            ]),
        ),
    )
    .expect("failed to run tauri-build");
}
