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
    let builder = tauri::Builder::default();
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    builder
        .plugin(tauri_plugin_opener::init())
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
            // The engine knows the app's version, and how to restart it once an update is in.
            let handle = app.handle().clone();
            engine.set_app(app.package_info().version.to_string(), Box::new(move || handle.restart()));
            engine.app.lock().unwrap().store = from_app_store() || cfg!(mobile);
            #[cfg(desktop)]
            keep_updated(app.handle().clone(), engine.clone());
            app.manage(engine);

            let url: tauri::Url = format!("http://{addr}/").parse().expect("engine address");
            let home = url.clone();
            let opener = app.handle().clone();
            let builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url))
                // The page knows it is inside the app (and leaves room for the window buttons).
                .user_agent("Mozilla/5.0 (Macintosh) AppleWebKit/605.1.15 (KHTML, like Gecko) mCapture/0.1")
                // Links to the other mSuite apps open in the browser, not in this window.
                .on_navigation(move |to| {
                    let ours = to.host_str() == home.host_str() && to.port() == home.port();
                    if !ours {
                        use tauri_plugin_opener::OpenerExt;
                        let _ = opener.opener().open_url(to.as_str(), None::<&str>);
                    }
                    ours
                });
            #[cfg(desktop)]
            let builder = builder
                .title("mCapture")
                .inner_size(1440.0, 900.0)
                .min_inner_size(960.0, 620.0)
                .background_color(tauri::window::Color(23, 23, 23, 255));
            // As in mLibrary: no title bar, the window buttons sit in the sidebar's corner.
            #[cfg(target_os = "macos")]
            let builder = builder.title_bar_style(tauri::TitleBarStyle::Overlay).hidden_title(true);
            builder.build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running mCapture");
}

/// Updates arrive by themselves: a check shortly after launch and every three
/// hours. A newer version is downloaded and installed quietly (signed, and
/// checked against the key in tauri.conf.json); the window then offers a
/// restart, and the next launch runs it anyway. Nothing restarts mid-shoot.
#[cfg(desktop)]
fn keep_updated(app: tauri::AppHandle, engine: std::sync::Arc<engine::Engine>) {
    use std::time::Duration;
    use tauri_plugin_updater::UpdaterExt;
    // The App Store copy (sandboxed) is updated by the App Store.
    if from_app_store() {
        return;
    }
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(20)).await;
        loop {
            if let Ok(updater) = app.updater() {
                if let Ok(Some(update)) = updater.check().await {
                    let version = update.version.clone();
                    if update.download_and_install(|_, _| {}, || {}).await.is_ok() {
                        engine.update_ready(version);
                        return;
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(3 * 3600)).await;
        }
    });
}

/// Running from the Mac App Store: only App Store copies are sandboxed.
fn from_app_store() -> bool {
    std::env::var_os("APP_SANDBOX_CONTAINER_ID").is_some()
}
