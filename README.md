# musix-desktop
MUSIX para Windows (Tauri 2). Abre direto o servidor MUSIX; fechar a janela esconde na bandeja.

## Linux (Zorin OS, Ubuntu/Debian)
O workflow `build` também gera `.deb` e `.AppImage` (Ubuntu 22.04) no Release. Instalar: `sudo apt install ./MUSIX_<versao>_amd64.deb`.

## Regra
Toda mudança no musix-webclient precisa chegar a todas as versões do app (Windows, Linux...). Como a casca só abre a URL do servidor, o cliente atualiza com a imagem do servidor; mudou a casca, mude em todas as plataformas.
