# WhatsApp Desktop for Linux (Multi-Theme)

Aplikasi klien **WhatsApp Desktop** yang ringan dan hemat RAM untuk distribusi Linux berbasis Debian/Ubuntu. Dibangun menggunakan **Rust** dan **Tauri v2**, dilengkapi fitur **Theme Switcher** kustom serta dukungan login cepat melalui pemindaian QR Code.

**Coder:** [tezzaigha](https://github.com)

---

## Fitur Utama

- **Ringan & Hemat RAM:** Menggunakan engine WebKitGTK bawaan Linux tanpa membundel browser Chromium utuh.
- **Multi-Theme Switcher:** Pemilih tema langsung di pojok kiri bawah layar (Terang, Gelap, Nord Frost, Dracula, Sepia Hangat).
- **Perlindungan Media & QR Code:** Filter tema dirancang agar tidak membalikkan warna foto, video, maupun QR Code saat login.
- **Sesi Login Otomatis:** Cukup pindai QR Code sekali saat pertama kali membuka aplikasi.

---

## Cara Instalasi (Debian / Ubuntu / Linux Mint / Pop!_OS)

### Opsi 1: Instal via Terminal
Unduh paket `.deb` terbaru dari halaman [**Releases**](../../releases) lalu instal menggunakan `apt`:

```bash
wget https://github.com
sudo apt update
sudo apt install ./WhatsApp.Desktop_0.1.0_amd64.deb
```

### Opsi 2: Instal via GUI (Klik Ganda)
1. Buka halaman [**Releases**](../../releases) di repositori ini.
2. Unduh file `WhatsApp.Desktop_0.1.0_amd64.deb`.
3. Klik dua kali file `.deb` tersebut di File Manager untuk membukanya dengan **Software Install** / **GDebi**, lalu klik **Install**.

---

## Build dari Source Code

```bash
sudo apt install -y libwebkit2gtk-4.1-dev libjavascriptcoregtk-4.1-dev libsoup-3.0-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev build-essential pkg-config libssl-dev
cargo install tauri-cli --version "^2.0.0"
git clone https://github.com
cd wa-desktop
cargo tauri build
```
