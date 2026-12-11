# musix-desktop
MUSIX para Windows (Tauri 2). Na primeira abertura pede o endereço do servidor (fica só no aparelho, num arquivo em `%APPDATA%\musix-config` que atualizar ou reinstalar não apaga; troca pela bandeja); fechar a janela esconde na bandeja.

## Linux (Zorin OS, Ubuntu/Debian)
O workflow `build` também gera `.deb` e `.AppImage` (Ubuntu 22.04) no Release. Instalar: `sudo apt install ./MUSIX_<versao>_amd64.deb`.

## Atualização dentro do app
Ao abrir (e em "Verificar atualização" na bandeja) o app consulta `latest.json` no último Release. Se houver versão nova, mostra "Atualizar" e instala por cima, sem desinstalar.
- Windows (.exe) e Linux AppImage: atualiza sozinho.
- Linux .deb: o updater do Tauri não suporta .deb. O app avisa e abre a página do Release para baixar o .deb novo. Para atualização automática no Linux, use o AppImage.
- Para publicar uma versão: suba `version` em `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` e `package.json` e faça merge na main.
- A chave privada de assinatura fica só nos secrets `TAURI_SIGNING_PRIVATE_KEY` (e `..._PASSWORD`); a pública está em `plugins.updater.pubkey` do `tauri.conf.json`. Perder a privada impede atualizar quem já instalou.

## Regra
Toda mudança no musix-webclient precisa chegar a todas as versões do app (Windows, Linux...). Como a casca só abre a URL do servidor, o cliente atualiza com a imagem do servidor; mudou a casca, mude em todas as plataformas.
