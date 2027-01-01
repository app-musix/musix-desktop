use serde::Serialize;
use std::net::{TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    webview::PageLoadEvent,
    Manager, State, Url, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_updater::UpdaterExt;

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const RELEASES_URL: &str = "https://github.com/app-musix/musix-desktop/releases/latest";
// Pagina local onde o endereco do servidor e digitado (ui/index.html).
const SETUP_URL: &str = if cfg!(windows) {
    "http://tauri.localhost/index.html?editar"
} else {
    "tauri://localhost/index.html?editar"
};
// Tela "sem servidor" no estilo MUSIX, com o mini-jogo (ui/offline.html, igual no Android e no iOS).
// Ela testa o servidor sozinha e so abre a pagina dele quando ele responde.
const OFFLINE_URL: &str = if cfg!(windows) {
    "http://tauri.localhost/offline.html"
} else {
    "tauri://localhost/offline.html"
};

fn desktop_user_agent() -> String {
    let base = if cfg!(target_os = "windows") {
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0"
    } else if cfg!(target_os = "macos") {
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15"
    } else {
        "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
    };
    format!("{base} MusixDesktop/{APP_VERSION}")
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DesktopInfo {
    version: String,
    os: String,
    local_url: String,
    vpn_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct DesktopUpdateState {
    state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<String>,
    current: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    progress: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
}

impl DesktopUpdateState {
    fn idle() -> Self {
        Self {
            state: "idle".into(),
            version: None,
            current: APP_VERSION.into(),
            progress: None,
            message: None,
        }
    }

    fn is_busy(&self) -> bool {
        self.state == "checking" || self.state == "downloading"
    }
}

#[derive(Clone)]
struct SharedUpdateState(Arc<Mutex<DesktopUpdateState>>);

impl SharedUpdateState {
    fn new() -> Self {
        Self(Arc::new(Mutex::new(DesktopUpdateState::idle())))
    }

    fn lock_state(&self) -> std::sync::MutexGuard<'_, DesktopUpdateState> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn snapshot(&self) -> DesktopUpdateState {
        self.lock_state().clone()
    }

    fn try_begin_check(&self) -> (bool, DesktopUpdateState) {
        let mut guard = self.lock_state();
        if guard.is_busy() {
            return (false, guard.clone());
        }
        *guard = DesktopUpdateState {
            state: "checking".into(),
            version: None,
            current: APP_VERSION.into(),
            progress: None,
            message: None,
        };
        (true, guard.clone())
    }

    fn try_begin_download(&self) -> (bool, DesktopUpdateState) {
        let mut guard = self.lock_state();
        if guard.is_busy() {
            return (false, guard.clone());
        }
        let version = guard.version.clone();
        *guard = DesktopUpdateState {
            state: "downloading".into(),
            version,
            current: APP_VERSION.into(),
            progress: Some(0),
            message: None,
        };
        (true, guard.clone())
    }

    fn set_latest(&self) {
        let mut guard = self.lock_state();
        *guard = DesktopUpdateState {
            state: "latest".into(),
            version: None,
            current: APP_VERSION.into(),
            progress: None,
            message: None,
        };
    }

    fn set_available(&self, version: String) {
        let mut guard = self.lock_state();
        *guard = DesktopUpdateState {
            state: "available".into(),
            version: Some(version),
            current: APP_VERSION.into(),
            progress: None,
            message: None,
        };
    }

    fn set_manual_download_notice(&self, message: String) {
        let mut guard = self.lock_state();
        if guard.version.is_some() {
            guard.state = "available".into();
        }
        guard.progress = None;
        guard.message = Some(message);
    }

    fn set_download_version(&self, version: String) {
        let mut guard = self.lock_state();
        guard.state = "downloading".into();
        guard.version = Some(version);
        if guard.progress.is_none() {
            guard.progress = Some(0);
        }
        guard.message = None;
    }

    fn set_progress(&self, progress: u8) {
        let mut guard = self.lock_state();
        if guard.state == "downloading" {
            guard.progress = Some(progress.min(100));
        }
    }

    fn set_ready(&self, version: String) {
        let mut guard = self.lock_state();
        *guard = DesktopUpdateState {
            state: "ready".into(),
            version: Some(version),
            current: APP_VERSION.into(),
            progress: Some(100),
            message: None,
        };
    }

    fn set_error(&self, message: String, version: Option<String>) {
        let mut guard = self.lock_state();
        *guard = DesktopUpdateState {
            state: "error".into(),
            version,
            current: APP_VERSION.into(),
            progress: None,
            message: Some(message),
        };
    }
}

fn compute_progress_pct(downloaded: u64, content_length: Option<u64>) -> Option<u8> {
    let total = content_length.filter(|&t| t > 0)?;
    Some(((downloaded.saturating_mul(100)) / total).min(100) as u8)
}

// O endereco do servidor fica num arquivo proprio, fora das pastas que o desinstalador apaga
// (%APPDATA%\\app.musix.desktop e %LOCALAPPDATA%\\app.musix.desktop, onde mora o localStorage do WebView).
// Assim ele sobrevive a atualizacoes e reinstalacoes. Nunca vai para o codigo nem para o instalador.
fn server_file() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    };
    Some(base?.join("musix-config").join("server.txt"))
}

fn saved_server() -> Option<String> {
    let text = std::fs::read_to_string(server_file()?).ok()?;
    let url = text.trim().to_string();
    (url.starts_with("http://") || url.starts_with("https://")).then_some(url)
}

#[tauri::command]
fn get_server() -> Option<String> {
    saved_server()
}

// O servidor responde? Abre uma conexao TCP com o host e a porta, com prazo curto.
// Feito no Rust (e nao com fetch na pagina) para nao esbarrar em CORS nem em "mixed content" no Linux.
fn reachable(url: &Url) -> bool {
    let Some(host) = url.host_str() else { return false };
    let Some(port) = url.port_or_known_default() else { return false };
    let Ok(addrs) = (host, port).to_socket_addrs() else { return false };
    addrs.into_iter().any(|a| TcpStream::connect_timeout(&a, Duration::from_millis(2500)).is_ok())
}

#[tauri::command]
async fn probe_server(url: String) -> bool {
    let Ok(url) = Url::parse(url.trim()) else { return false };
    tauri::async_runtime::spawn_blocking(move || reachable(&url)).await.unwrap_or(false)
}

// Pagina do servidor (nao a local do app)?
fn is_server_page(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https") && url.host_str() != Some("tauri.localhost")
}

#[tauri::command]
fn save_server(url: String) -> Result<(), String> {
    let path = server_file().ok_or("sem pasta de configuracao")?;
    std::fs::create_dir_all(path.parent().ok_or("caminho invalido")?).map_err(|e| e.to_string())?;
    std::fs::write(path, url.trim()).map_err(|e| e.to_string())
}

#[tauri::command]
fn desktop_get_info() -> DesktopInfo {
    DesktopInfo {
        version: APP_VERSION.into(),
        os: std::env::consts::OS.into(),
        local_url: String::new(),
        vpn_url: String::new(),
    }
}

#[tauri::command]
fn desktop_get_update_state(state: State<'_, SharedUpdateState>) -> DesktopUpdateState {
    state.snapshot()
}

#[tauri::command]
fn desktop_check_update(
    app: tauri::AppHandle,
    state: State<'_, SharedUpdateState>,
) -> DesktopUpdateState {
    let shared = state.inner().clone();
    let (started, current) = shared.try_begin_check();
    if started {
        tauri::async_runtime::spawn(async move {
            run_silent_check_body(app, shared).await;
        });
    }
    current
}

#[tauri::command]
fn desktop_install_update(
    app: tauri::AppHandle,
    state: State<'_, SharedUpdateState>,
) -> DesktopUpdateState {
    let shared = state.inner().clone();
    if !can_self_update() {
        let _ = app.opener().open_url(RELEASES_URL, None::<&str>);
        shared.set_manual_download_notice("Baixe o pacote novo na página de releases.".into());
        return shared.snapshot();
    }
    let (started, current) = shared.try_begin_download();
    if started {
        tauri::async_runtime::spawn(async move {
            run_install_update(app, shared).await;
        });
    }
    current
}

fn show_main(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

async fn ask(app: &tauri::AppHandle, msg: String, ok: &str, cancel: &str) -> bool {
    let app = app.clone();
    let (ok, cancel) = (ok.to_string(), cancel.to_string());
    tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .message(msg)
            .title("MUSIX")
            .buttons(MessageDialogButtons::OkCancelCustom(ok, cancel))
            .blocking_show()
    })
    .await
    .unwrap_or(false)
}

async fn info(app: &tauri::AppHandle, msg: String) {
    let app = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        app.dialog().message(msg).title("MUSIX").blocking_show()
    })
    .await;
}

// No Linux, o updater so atualiza AppImage. Quem instalou o .deb (ou outro formato)
// recebe o aviso e abre a pagina do Release para baixar o pacote novo.
fn can_self_update() -> bool {
    !cfg!(target_os = "linux") || std::env::var_os("APPIMAGE").is_some()
}

// Guarda a ultima versao que o app tentou instalar sozinho.
fn attempt_file(app: &tauri::AppHandle) -> Option<PathBuf> {
    let dir = app.path().app_local_data_dir().ok()?;
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir.join("update-attempt.txt"))
}

async fn query_updater(app: &tauri::AppHandle) -> Result<Option<tauri_plugin_updater::Update>, String> {
    let updater = app.updater().map_err(|e| e.to_string())?;
    updater.check().await.map_err(|e| e.to_string())
}

async fn run_silent_check_body(app: tauri::AppHandle, state: SharedUpdateState) {
    match query_updater(&app).await {
        Ok(Some(update)) => state.set_available(update.version),
        Ok(None) => state.set_latest(),
        Err(msg) => state.set_error(msg, None),
    }
}

async fn run_silent_check(app: tauri::AppHandle, state: SharedUpdateState) {
    let (started, _) = state.try_begin_check();
    if started {
        run_silent_check_body(app, state).await;
    }
}

async fn run_install_update(app: tauri::AppHandle, state: SharedUpdateState) {
    match query_updater(&app).await {
        Ok(Some(update)) => {
            let version = update.version.clone();
            state.set_download_version(version.clone());
            if let Some(f) = attempt_file(&app) {
                let _ = std::fs::write(f, &version);
            }
            let mut downloaded: u64 = 0;
            let state_chunk = state.clone();
            let state_finish = state.clone();
            let result = update
                .download_and_install(
                    move |chunk_length, content_length| {
                        downloaded = downloaded.saturating_add(chunk_length as u64);
                        if let Some(pct) = compute_progress_pct(downloaded, content_length) {
                            state_chunk.set_progress(pct);
                        }
                    },
                    move || {
                        state_finish.set_progress(100);
                    },
                )
                .await;
            match result {
                Ok(()) => {
                    state.set_ready(version);
                    app.restart();
                }
                Err(e) => {
                    state.set_error(e.to_string(), Some(version));
                }
            }
        }
        Ok(None) => state.set_latest(),
        Err(msg) => state.set_error(msg, None),
    }
}

// Checagem manual vinda do clique na bandeja: atualiza o estado compartilhado
// e mantem os dialogos nativos de confirmacao e resultado.
async fn check_update_tray(app: tauri::AppHandle, state: SharedUpdateState) {
    let (started, current) = state.try_begin_check();
    if !started {
        let msg = if current.state == "downloading" {
            "Uma atualização já está sendo baixada."
        } else {
            "Verificação de atualização já está em andamento."
        };
        info(&app, msg.into()).await;
        return;
    }
    match query_updater(&app).await {
        Ok(Some(update)) => {
            let version = update.version.clone();
            state.set_available(version.clone());
            let msg = format!(
                "Nova versão do MUSIX disponível: {} (você tem {}).",
                update.version, update.current_version
            );
            if can_self_update() {
                if ask(&app, format!("{msg}\n\nAtualizar agora? O app reinicia sozinho."), "Atualizar", "Depois").await {
                    let (dl_started, _) = state.try_begin_download();
                    if !dl_started {
                        return;
                    }
                    state.set_download_version(version.clone());
                    if let Some(f) = attempt_file(&app) {
                        let _ = std::fs::write(f, &version);
                    }
                    let mut downloaded: u64 = 0;
                    let state_chunk = state.clone();
                    let state_finish = state.clone();
                    match update
                        .download_and_install(
                            move |chunk_length, content_length| {
                                downloaded = downloaded.saturating_add(chunk_length as u64);
                                if let Some(pct) = compute_progress_pct(downloaded, content_length) {
                                    state_chunk.set_progress(pct);
                                }
                            },
                            move || {
                                state_finish.set_progress(100);
                            },
                        )
                        .await
                    {
                        Ok(()) => {
                            state.set_ready(version);
                            app.restart();
                        }
                        Err(e) => {
                            let err = e.to_string();
                            state.set_error(err.clone(), Some(version));
                            info(&app, format!("Não consegui atualizar: {err}")).await;
                        }
                    }
                }
            } else if ask(&app, format!("{msg}\n\nBaixar a versão nova?"), "Abrir download", "Depois").await {
                let _ = app.opener().open_url(RELEASES_URL, None::<&str>);
            }
        }
        Ok(None) => {
            state.set_latest();
            info(&app, "O MUSIX já está na versão mais recente.".into()).await;
        }
        Err(e) => {
            state.set_error(e.clone(), None);
            info(&app, format!("Não consegui verificar atualização: {e}")).await;
        }
    }
}

pub fn run() {
    tauri::Builder::default()
        .manage(SharedUpdateState::new())
        .invoke_handler(tauri::generate_handler![
            get_server,
            save_server,
            probe_server,
            desktop_get_info,
            desktop_get_update_state,
            desktop_check_update,
            desktop_install_update
        ])
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            // Janela sem barra nativa: a abinha (titlebar.js) entra em toda página, inclusive a do servidor.
            let mut cfg = app.config().app.windows.first().cloned().expect("janela main no tauri.conf.json");
            // Com o endereco ja salvo, abre a tela offline.html: ela testa o servidor e so entao abre a pagina dele.
            // Assim o usuario nunca ve a pagina de erro padrao do navegador.
            if saved_server().is_some() {
                cfg.url = WebviewUrl::App("offline.html".into());
            }
            let builder = WebviewWindowBuilder::from_config(app.handle(), &cfg)?;
            #[cfg(target_os = "windows")]
            let builder = builder.additional_browser_args(
                "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --autoplay-policy=no-user-gesture-required",
            );
            let window = builder
                .user_agent(&desktop_user_agent())
                .initialization_script(include_str!("../titlebar.js"))
                // Se a pagina do servidor for recarregada com ele fora do ar, volta para a tela offline.html.
                .on_page_load(|window, payload| {
                    if !matches!(payload.event(), PageLoadEvent::Started) || !is_server_page(payload.url()) {
                        return;
                    }
                    let url = payload.url().clone();
                    tauri::async_runtime::spawn(async move {
                        let up = tauri::async_runtime::spawn_blocking(move || reachable(&url)).await.unwrap_or(true);
                        if !up {
                            if let Ok(offline) = OFFLINE_URL.parse() {
                                let _ = window.navigate(offline);
                            }
                        }
                    });
                })
                .build()?;
            #[cfg(target_os = "linux")]
            window.with_webview(|webview| {
                use webkit2gtk::{SettingsExt, WebViewExt};
                if let Some(settings) = webview.inner().settings() {
                    settings.set_media_playback_requires_user_gesture(false);
                }
            })?;
            #[cfg(not(target_os = "linux"))]
            let _ = window;
            let open = MenuItem::with_id(app, "open", "Abrir MUSIX", true, None::<&str>)?;
            let server = MenuItem::with_id(app, "server", "Trocar endereço", true, None::<&str>)?;
            let update = MenuItem::with_id(app, "update", "Verificar atualização", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Sair", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &server, &update, &quit])?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("MUSIX")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => show_main(app),
                    "server" => {
                        if let (Some(w), Ok(url)) = (app.get_webview_window("main"), SETUP_URL.parse()) {
                            let _ = w.navigate(url);
                        }
                        show_main(app);
                    }
                    "update" => {
                        let handle = app.clone();
                        let state = app.state::<SharedUpdateState>().inner().clone();
                        tauri::async_runtime::spawn(check_update_tray(handle, state));
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main(tray.app_handle());
                    }
                })
                .build(app)?;
            // Checagem silenciosa ao abrir: preenche DesktopUpdateState sem abrir dialogo nativo.
            let startup_state = app.state::<SharedUpdateState>().inner().clone();
            tauri::async_runtime::spawn(run_silent_check(app.handle().clone(), startup_state));
            Ok(())
        })
        .on_window_event(|window, event| {
            // Fechar a janela esconde na bandeja; a musica continua tocando.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o MUSIX");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_agent_contains_desktop_version() {
        let ua = desktop_user_agent();
        assert!(ua.contains(&format!("MusixDesktop/{APP_VERSION}")));
    }

    #[test]
    fn update_state_idle_serializes_expected_shape() {
        let val = serde_json::to_value(DesktopUpdateState::idle()).expect("serialize idle");
        assert_eq!(val["state"], "idle");
        assert_eq!(val["current"], APP_VERSION);
        assert!(val.get("version").is_none());
        assert!(val.get("progress").is_none());
        assert!(val.get("message").is_none());
    }

    #[test]
    fn update_state_transitions_and_guards() {
        let shared = SharedUpdateState::new();
        let (started, checking) = shared.try_begin_check();
        assert!(started);
        assert_eq!(checking.state, "checking");

        let (dup, still_checking) = shared.try_begin_check();
        assert!(!dup);
        assert_eq!(still_checking.state, "checking");

        let (dl_while_checking, _) = shared.try_begin_download();
        assert!(!dl_while_checking);

        shared.set_available("0.7.0".into());
        let avail = shared.snapshot();
        assert_eq!(avail.state, "available");
        assert_eq!(avail.version.as_deref(), Some("0.7.0"));

        let (dl_started, dl) = shared.try_begin_download();
        assert!(dl_started);
        assert_eq!(dl.state, "downloading");
        assert_eq!(dl.progress, Some(0));
        assert_eq!(dl.version.as_deref(), Some("0.7.0"));

        shared.set_progress(140);
        assert_eq!(shared.snapshot().progress, Some(100));

        shared.set_ready("0.7.0".into());
        let ready = shared.snapshot();
        assert_eq!(ready.state, "ready");
        assert_eq!(ready.progress, Some(100));

        shared.set_error("offline".into(), None);
        let err = shared.snapshot();
        assert_eq!(err.state, "error");
        assert_eq!(err.message.as_deref(), Some("offline"));
    }

    #[test]
    fn progress_pct_handles_edge_cases() {
        assert_eq!(compute_progress_pct(50, None), None);
        assert_eq!(compute_progress_pct(50, Some(0)), None);
        assert_eq!(compute_progress_pct(0, Some(100)), Some(0));
        assert_eq!(compute_progress_pct(50, Some(200)), Some(25));
        assert_eq!(compute_progress_pct(250, Some(200)), Some(100));
    }

    #[test]
    fn is_server_page_filters_local_urls() {
        assert!(!is_server_page(&Url::parse("http://tauri.localhost/offline.html").unwrap()));
        assert!(!is_server_page(&Url::parse("tauri://localhost/index.html").unwrap()));
        assert!(is_server_page(&Url::parse("https://example.invalid/").unwrap()));
    }
}
