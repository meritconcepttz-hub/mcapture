//! The mCapture app for Mac and iPad: starts the engine on this device and
//! opens a window onto its interface. Everything else lives in the engine.

use std::path::PathBuf;

use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

/// The operator's port. The client view (Share) uses the next one.
const PORT: u16 = 8737;

fn host_name() -> String {
    // What the camera shows for this device while pairing.
    if cfg!(target_os = "ios") { "mCapture iPad".into() } else { "mCapture Mac".into() }
}

fn folders(app: &tauri::App) -> tauri::Result<(PathBuf, PathBuf)> {
    let data = app.path().app_data_dir()?;
    // On iPad the shots go in the app's Documents, which the Files app shows.
    #[cfg(target_os = "ios")]
    let root = app.path().document_dir()?.join("mCapture");
    #[cfg(not(target_os = "ios"))]
    let root = app.path().picture_dir().or_else(|_| app.path().home_dir())?.join("mCapture");
    Ok((root, data))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let (root, data) = folders(app)?;
            let config = engine::Config {
                root,
                data,
                bind: ([127, 0, 0, 1], PORT).into(),
                ui_dir: None,
                host_name: host_name(),
            };
            let (engine, addr) = tauri::async_runtime::block_on(async move {
                match engine::start(config.clone()).await {
                    Ok(started) => Ok(started),
                    // Port taken (another copy running?): take any free one.
                    Err(_) => engine::start(engine::Config { bind: ([127, 0, 0, 1], 0).into(), ..config }).await,
                }
            })
            .map_err(|e| anyhow::anyhow!("mCapture could not start: {e}"))?;
            app.manage(engine);

            let url = format!("http://{addr}/").parse().expect("engine address");
            let builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url));
            #[cfg(desktop)]
            let builder = builder
                .title("mCapture")
                .inner_size(1440.0, 900.0)
                .min_inner_size(900.0, 600.0)
                .background_color(tauri::window::Color(38, 38, 38, 255));
            builder.build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running mCapture");
}
