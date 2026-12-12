use std::net::{TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::time::Duration;
use tauri::{
    webview::PageLoadEvent,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager, Url, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_updater::UpdaterExt;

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

// Guarda a ultima versao que o app tentou instalar sozinho. Se a mesma versao aparecer de novo
// numa checagem automatica, nao pergunta outra vez (evita o instalador reabrir em loop caso a
// instalacao nao troque o app). A checagem manual da bandeja ignora isto.
fn attempt_file(app: &tauri::AppHandle) -> Option<PathBuf> {
    let dir = app.path().app_local_data_dir().ok()?;
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir.join("update-attempt.txt"))
}

// manual = true: veio do clique na bandeja, entao responde tambem "ja esta atualizado" e erros.
async fn check_update(app: tauri::AppHandle, manual: bool) {
    let result = match app.updater() {
        Ok(u) => u.check().await,
        Err(e) => Err(e),
    };
    match result {
        Ok(Some(update)) => {
            let attempt = attempt_file(&app);
            if !manual {
                if let Some(f) = &attempt {
                    if std::fs::read_to_string(f).map(|v| v.trim() == update.version).unwrap_or(false) {
                        return;
                    }
                }
            }
            let msg = format!(
                "Nova versão do MUSIX disponível: {} (você tem {}).",
                update.version, update.current_version
            );
            if can_self_update() {
                if ask(&app, format!("{msg}\n\nAtualizar agora? O app reinicia sozinho."), "Atualizar", "Depois").await {
                    if let Some(f) = &attempt {
                        let _ = std::fs::write(f, &update.version);
                    }
                    match update.download_and_install(|_, _| {}, || {}).await {
                        Ok(()) => app.restart(),
                        Err(e) => info(&app, format!("Não consegui atualizar: {e}")).await,
                    }
                }
            } else if ask(&app, format!("{msg}\n\nBaixar a versão nova?"), "Abrir download", "Depois").await {
                let _ = app.opener().open_url(RELEASES_URL, None::<&str>);
            }
        }
        Ok(None) => {
            if manual {
                info(&app, "O MUSIX já está na versão mais recente.".into()).await;
            }
        }
        Err(e) => {
            if manual {
                info(&app, format!("Não consegui verificar atualização: {e}")).await;
            }
        }
    }
}

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![get_server, save_server, probe_server])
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
            WebviewWindowBuilder::from_config(app.handle(), &cfg)?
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
                        tauri::async_runtime::spawn(check_update(handle, true));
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
            // Checa ao abrir (silencioso se estiver em dia ou sem rede).
            tauri::async_runtime::spawn(check_update(app.handle().clone(), false));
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
