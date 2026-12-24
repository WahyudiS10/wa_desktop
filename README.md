# WhatsApp Desktop for Linux (v1.3.5)

**Coder: `tezzaigha`**

Klien desktop WhatsApp ringan berbasis **Rust** dan **Tauri v2** (`WebKitGTK`) untuk Debian, Ubuntu, dan Linux Mint.

## Fitur Utama
- **7 Pilihan Tema:** Terang, Gelap, Telegram Day, Telegram Night, Nord Frost, Dracula, dan Sepia.
- **Privacy Blur (`Ctrl + B`):** Memburamkan daftar kontak dan ruang obrolan secara instan.
- **AI Companion (9Router):** Membalas chat teks maupun **Voice Note otomatis** dengan suara natural.
- **AI Vision & Web Grounding:** Membaca foto/gambar masuk serta memverifikasi fakta lewat web dan Wikipedia.
- **Chat Tanpa Simpan Nomor:** Mulai percakapan langsung ke nomor baru (`08...` otomatis menjadi `628...`).
- **System Tray, Save As Dialog & Notifikasi GNOME:** Berjalan di latar belakang dengan pop-up notifikasi asli.

## Instalasi (APT Repository)
```bash
curl -1sLf 'https://cloudsmith.io | sudo -E bash
sudo apt update && sudo apt install whats-app-desktop
```

## Build dari Source
```bash
git clone https://github.com && cd wa_desktop && cargo tauri build
```

## Kredit
- **Coder:** `tezzaigha` | **GitHub:** https://github.com
