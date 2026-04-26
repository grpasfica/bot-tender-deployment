# 🤖 Tender Bot Ver 2

**Tender Bot** adalah aplikasi berbasis Rust yang secara otomatis memantau pengumuman tender terbaru dari situs SPSE (Sistem Pengadaan Secara Elektronik) dan mengirimkan notifikasinya ke Telegram.

## ✨ Fitur Utama

- **Otomatisasi Pengecekan**: Bot berjalan di latar belakang dan memeriksa tender baru secara berkala (default: setiap 30 detik untuk pengecekan, dan log menyebutkan interval 10 menit untuk job utama).
- **Multi-Agency**: Mendukung pemantauan beberapa instansi sekaligus (saat ini terkonfigurasi untuk `komdigi` dan `jakarta`).
- **Notifikasi Telegram**: Mengirimkan detail tender langsung ke chat Telegram (Grup atau Personal).
- **Filter Cerdas**:
  - Filter status "Aktif".
  - Filter berdasarkan kata kunci (contoh: "data center", "pusat data").
  - *Catatan: Saat ini bot berjalan dalam MODUS DEBUG yang mengirimkan SEMUA tender yang ditemukan.*
- **Anti-Duplikasi**: Mencegah pengiriman notifikasi tender yang sama berulang kali menggunakan database lokal (`sent_tenders.txt`).

## 🛠️ Persyaratan Sistem

Sebelum menjalankan bot, pastikan komputer Anda telah terinstal:
- **Rust & Cargo** (Versi terbaru, edition 2024).
- Koneksi Internet stabil.

## 🚀 Instalasi & Konfigurasi

1.  **Clone Repository** (atau ekstrak source code).
2.  **Masuk ke direktori proyek**:
    ```bash
    cd bot_tender_ver_2
    ```
3.  **Konfigurasi Environment Variable**:
    Buat file bernama `.env` di root direktori proyek. Salin format berikut dan isi dengan kredensial Anda:

    ```env
    TELEGRAM_BOT_TOKEN
    TELEGRAM_CHAT_ID
    OPENWEBUI_API_KEY
    ```

    *   **TELEGRAM_BOT_TOKEN**: Token yang didapat dari @BotFather di Telegram.
    *   **TELEGRAM_CHAT_ID**: ID User atau ID Grup tujuan notifikasi.

4.  **Siapkan dependencies**:
    ```bash
    cargo build
    ```

## ▶️ Cara Menjalankan

Untuk menjalankan bot dalam mode development:

```bash
cargo run
```

Bot akan mulai berjalan, melakukan pengecekan ke situs SPSE, dan mencetak log aktivitas di terminal.

## 📂 Struktur Proyek

```
bot_tender_ver_2/
├── .env                # File konfigurasi (SENSITIF: Jangan di-upload ke repo publik)
├── sent_tenders.txt    # Database teks sederhana untuk menyimpan ID tender yang sudah dikirim
├── src/
│   └── main.rs         # Kode utama bot
├── Cargo.toml          # File manajemen dependensi Rust
└── README.md           # Dokumentasi ini
```

## ⚙️ Kustomisasi (Untuk Developer)

### Menambah Instansi
Edit array `agencies` di `src/main.rs`:
```rust
let agencies = ["komdigi", "jakarta", "kemenkeu"]; // Tambahkan path agency baru
```

### Mengubah Filter
Pada fungsi `run_job` di `src/main.rs`, Anda dapat mengaktifkan kembali filter yang dikomentari:
```rust
// Aktifkan baris ini untuk memfilter hanya status aktif
let active_tenders = filter_active(&tenders);

// Aktifkan baris ini untuk memfilter berdasarkan keyword
let target_tenders = filter_by_keywords(&active_tenders, &["server", "aplikasi"]);
```
Saat ini, kode menggunakan bypass filter (Debug Mode):
```rust
let target_tenders = tenders; // Mengirim semua tender
```

## ⚠️ Troubleshooting

- **Error: authenticityToken tidak ditemukan**:
  Hal ini terjadi jika struktur HTML situs SPSE berubah atau koneksi gagal. Cek koneksi internet atau URL agency.
- **Bot tidak mengirim pesan**:
  Pastikan `TELEGRAM_BOT_TOKEN` dan `TELEGRAM_CHAT_ID` di file `.env` sudah benar. Pastikan juga bot sudah di-start di Telegram.
