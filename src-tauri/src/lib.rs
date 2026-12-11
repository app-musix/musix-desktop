use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent,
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

// O endereco do servidor fica num arquivo na pasta de dados do app (nao no armazenamento do
// webview), entao sobrevive a atualizacao, reinstalacao e limpeza do webview.
fn server_file(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
    let dir = app.path().app_data_dir().ok()?;
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir.join("server.txt"))
}

fn read_server(app: &tauri::AppHandle) -> Option<String> {
    let v = std::fs::read_to_string(server_file(app)?).ok()?;
    let v = v.trim().to_string();
    (v.starts_with("http://") || v.starts_with("https://")).then_some(v)
}

#[tauri::command]
fn get_server(app: tauri::AppHandle) -> Option<String> {
    read_server(&app)
}

#[tauri::command]
fn save_server(app: tauri::AppHandle, url: String) -> Result<(), String> {
    let url = url.trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("endereco invalido".into());
    }
    std::fs::write(server_file(&app).ok_or("sem pasta de dados")?, url).map_err(|e| e.to_string())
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
fn attempt_file(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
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
        .invoke_handler(tauri::generate_handler![get_server, save_server])
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            // Janela sem barra nativa: a abinha (titlebar.js) entra em toda página, inclusive a do servidor.
            let mut cfg = app.config().app.windows.first().cloned().expect("janela main no tauri.conf.json");
            // Com endereco salvo, a janela ja abre direto no servidor (sem passar pela tela de endereco).
            if let Some(Ok(url)) = read_server(app.handle()).map(|u| u.parse()) {
                cfg.url = WebviewUrl::External(url);
            }
            WebviewWindowBuilder::from_config(app.handle(), &cfg)?
                .initialization_script(include_str!("../titlebar.js"))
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
