# MUSIX Desktop

Casca Tauri 2 (Windows) que abre direto a URL fixa do servidor MUSIX. Sem tela de endereço. Plano e decisões: cérebro, `projetos/musix-app-desktop.md`.

## Mapa rápido
- Preciso de... → Comece por
- Mudar o endereço do servidor → `src-tauri/tauri.conf.json` (`app.windows[0].url`)
- Bandeja, fechar esconde, instância única → `src-tauri/src/lib.rs`
- Build do instalador → `.github/workflows/build.yml`

## Comandos
- `npm install` e `npm run tauri dev`
- `npm run tauri build` (instalador NSIS em `src-tauri/target/release/bundle/nsis/`)

## Convenções
- Sem segredos no repo (chave de assinatura do updater só em secret do GitHub).
- Branch + PR; nunca push em `main`.
- Cliente e servidor ficam em `app-musix/musix` e `app-musix/musix-webclient`; aqui não entra código do player.
