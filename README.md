# WhatsApp Desktop for Linux (Multi-Theme)

Aplikasi klien **WhatsApp Desktop** yang ringan dan hemat RAM untuk distribusi Linux berbasis Debian/Ubuntu. Dibangun menggunakan **Rust** dan **Tauri v2**, dilengkapi fitur **Theme Switcher** kustom serta dukungan login cepat melalui pemindaian QR Code.

**Coder:** [tezzaigha](https://github.com)

---

## Fitur Utama

- **Ringan & Hemat RAM:** Menggunakan engine WebKitGTK bawaan Linux tanpa membundel browser Chromium utuh (ukuran installer hanya ~3.2 MB).
- **Multi-Theme Switcher:** Pemilih tema langsung di pojok kiri bawah layar (Terang, Gelap, Nord Frost, Dracula, Sepia Hangat).
- **Perlindungan Media & QR Code:** Filter tema dirancang agar tidak membalikkan warna foto, video, maupun QR Code saat login.
- **Sesi Login Otomatis:** Cukup pindai QR Code sekali saat pertama kali membuka aplikasi.

---

## Cara Instalasi (Debian / Ubuntu / Linux Mint / Pop!_OS)

Jalankan dua perintah berikut di terminal untuk menambahkan repositori resmi dan menginstal aplikasi:

```bash
curl -1sLf "https://dl.cloudsmith.io/public/tezzaigha/wa-desktop/setup.deb.sh" | sudo -E bash
sudo apt install -y whats-app-desktop
```

Setelah terpasang, buka menu aplikasi (Application Launcher) dan cari **WhatsApp Desktop**.

---

## Build dari Source Code

```bash
sudo apt install -y libwebkit2gtk-4.1-dev libjavascriptcoregtk-4.1-dev libsoup-3.0-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev build-essential pkg-config libssl-dev
cargo install tauri-cli --version "^2.0.0"
git clone https://github.com
cd wa_desktop
cargo tauri build
```
