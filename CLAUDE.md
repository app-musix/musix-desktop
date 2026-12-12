# MUSIX Desktop

Casca Tauri 2 que abre o servidor MUSIX. O endereço é digitado na primeira abertura e fica só no aparelho (arquivo `musix-config/server.txt` na pasta de configuração do usuário, fora do que o desinstalador apaga): **nunca colocar endereço de servidor no código** (repo público). Plano e decisões: cérebro, `projetos/musix-app-desktop.md`.

## Mapa rápido
- Preciso de... → Comece por
- Tela do endereço do servidor → `ui/index.html`
- Tela "sem servidor" com o mini-jogo (igual no Android e iOS) → `ui/offline.html`
- Bandeja, fechar esconde, instância única → `src-tauri/src/lib.rs`
- Build do instalador → `.github/workflows/build.yml`

## Comandos
- `npm install` e `npm run tauri dev`
- `npm run tauri build` (instalador NSIS em `src-tauri/target/release/bundle/nsis/`)

## Convenções
- Sem segredos no repo (chave de assinatura do updater só em secret do GitHub).
- Branch + PR; nunca push em `main`.
- Cliente e servidor ficam em `app-musix/musix` e `app-musix/musix-webclient`; aqui não entra código do player.
