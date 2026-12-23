# WhatsApp Desktop for Linux

**Coder: `tezzaigha`**

Aplikasi klien desktop **WhatsApp** ringan, cepat, dan hemat memori untuk Linux (Debian / Ubuntu / Linux Mint) yang dibangun menggunakan **Rust** dan **Tauri v2** (`WebKitGTK`). Dirancang untuk memberikan pengalaman seperti aplikasi desktop native lengkap dengan fitur privasi, tema kustom, notifikasi sistem, serta integrasi asisten AI lokal.

---

## ✨ Fitur Unggulan (v1.0.4)

* **~🎨 7 Pilihan Tema Kustom:** Dilengkapi pengubah tema instan di bilah atas aplikasi:
  * **~☀️ Terang (Default)** & **|🌙 Gelap (Native)**
  * **~✈️ Telegram Day** & **~🌌 Telegram Night** (tampilan antarmuka terinspirasi dari Telegram)
  * **~❄️ Nord Frost**, **~🧁 Dracula**, dan **|🎜 Sepia Hangat**
* **~🔒 Privacy Blur (`Ctrl + B`):** Memburamkan seluruh daftar kontak dan isi ruang obrolan secara instan saat berada di tempat umum atau saat berbagi layar, dan otomatis menjadi jernih saat kursor diarahkan (*hover*) atau saat mengetik pesan.
* **~🤕 AI Companion Mode (Integrasi 9Router):** Menemani obrolan WhatsApp secara natural dan responsif seolah-olah pemilik akun sendiri yang membalas saat sedang berastirahat atau sibuk, terhubung langsung ke gateway lokal **9Router** (`http://127.0.0.1:20128`).
* **~📞 Chat Tanpa Simpan Nomor (Direct Chat):** Membuka ruang obrolan dengan nomor baru secara langsung (otomatis mengonversi awalan `08...` menjadi `628...`) tanpa perlu menyimpannya ke kontak terlebih dahulu.
* **~📥 Dialog Unduhan Native (`Save As`):** Mendukung pengunduhan gambar, dokumen (`.docx`, `.pdf`, dll.), dan media langsung dengan jendela pemilihan folder asli Linux.
* **~🔔 System Tray & Notifikasi Desktop Native:** Tetap berjalan di latar belakang saat tombol tutup (`X`) ditekan dan menampilkan banner pop-up notifikasi native GNOME/Linux setiap ada pesan baru masuk.
* **~⚡ Ringan & Hemat RAM:** Memggunakan mesin WebView bawaan Linux tanpa membundel browser Chromium berat.

---

## ~📦 Cara Instalasi (Debian / Ubuntu / Linux Mint)

### Opsi 1: Melalui APT Repository (Direkomendasikan — Mendukung `apt upgrade`)

```bash
curl -1sLf 'https://dl.cloudsmith.io/public/tezzaigha/wa-desktop/setup.deb.sh' | sudo -E bash
sudo apt update
sudo apt install whats-app-desktop
```

### Opsi 2: Unduh Paket `.deb` Langsung dari GitHub Releases

1. Buka halaman **[Releases](https://github.com/WahyudiS10/wa_desktop/releases)** di repositori ini.
2. Unduh file **`WhatsApp Desktop_1.0.4_amd64.deb`**.
3. Pasang melalui terminal:
   ```bash
   sudo apt install ./"WhatsApp Desktop_1.0.4_amd64.deb"
   ```

---

## ~🛠️ Cara Build dari Source Code

Pastikan **Rust (`cargo`)**, **Node.js**, dan pustaka pengembangan **WebKitGTK / Tauri** sudah terpasang di sistem Linux Anda:

```bash
git clone https://github.com/WahyudiS10/wa_desktop.git
cd wa_desktop
cargo tauri build
```

Hasil paket installer `.deb` akan tersedia di `src-tauri/target/release/bundle/deb/`.

---

## ~👚-‍💻 Kredit

* **Coder:** `tezzaigha`
* **Teknologi:** Rust, Tauri v2, WebKitGTK
