use std::sync::LazyLock;

fn prefers_indonesian(languages: impl IntoIterator<Item = impl AsRef<str>>) -> bool {
    for language in languages {
        match language.as_ref().split(['_', '-', '.', '@']).next() {
            Some("id") => return true,
            Some("en" | "C" | "POSIX") => return false,
            _ => {}
        }
    }
    false
}

pub fn indonesian() -> bool {
    static INDONESIAN: LazyLock<bool> =
        LazyLock::new(|| prefers_indonesian(gtk4::glib::language_names()));
    *INDONESIAN
}

pub fn tr(text: &str) -> &str {
    if !indonesian() {
        return text;
    }
    match text {
        "Overview" => "Ringkasan",
        "Apps" => "Aplikasi",
        "Processes" => "Proses",
        "Memory" => "Memori",
        "Disk" => "Penyimpanan",
        "Network" => "Jaringan",
        "Battery" => "Baterai",
        "Settings" => "Pengaturan",
        "Close settings" => "Tutup pengaturan",
        "Compact Mode" => "Mode Ringkas",
        "Exit Compact" => "Keluar Mode Ringkas",
        "System" => "Sistem",
        "Light" => "Terang",
        "Dark" => "Gelap",
        "System follows the active GTK theme and color scheme" => {
            "Mode sistem mengikuti tema dan skema warna GTK"
        }
        "Show processes from other users" => "Tampilkan proses pengguna lain",
        "Comfortable" => "Lega",
        "Compact" => "Rapat",
        "Vertical" => "Vertikal",
        "Theme" => "Tema",
        "Density" => "Kerapatan",
        "Refresh interval" => "Interval pembaruan",
        "Graph range" => "Rentang grafik",
        "Compact layout" => "Tata letak ringkas",
        "Overview cards" => "Kartu ringkasan",
        "Applies to this session" => "Berlaku untuk sesi ini",
        "1 second" => "1 detik",
        "2 seconds" => "2 detik",
        "5 seconds" => "5 detik",
        "60 seconds" => "60 detik",
        "5 minutes" => "5 menit",
        "60 sec" => "60 dtk",
        "5 min" => "5 mnt",
        "−60 sec" => "−60 dtk",
        "−5 min" => "−5 mnt",
        "Time range" => "Rentang waktu",
        "Now" => "Kini",
        "Top apps" => "Aplikasi teratas",
        "Rank apps by" => "Urutkan aplikasi berdasarkan",
        "Total utilization" => "Penggunaan total",
        "Total CPU" => "Total CPU",
        "Total CPU history" => "Riwayat total CPU",
        "Memory Used" => "Memori terpakai",
        "Memory usage history" => "Riwayat penggunaan memori",
        "Collecting samples…" => "Mengumpulkan data…",
        "Updates paused" => "Pembaruan dijeda",
        "Unavailable" => "Tidak tersedia",
        "Monitoring unavailable" => "Pemantauan tidak tersedia",
        "Could not start system monitoring" => "Gagal memulai pemantauan sistem",
        "Could not read system information" => "Gagal membaca informasi sistem",
        "Hardware details unavailable" => "Detail perangkat keras tidak tersedia",
        "No GPUs detected" => "GPU tidak terdeteksi",
        "No mounted storage available" => "Tidak ada penyimpanan yang terpasang",
        "No Wi-Fi or Ethernet interfaces detected" => {
            "Antarmuka Wi-Fi atau Ethernet tidak terdeteksi"
        }
        "No battery detected" => "Baterai tidak terdeteksi",
        "Memory breakdown" => "Rincian memori",
        "Installed" => "Terpasang",
        "Available" => "Tersedia",
        "Free" => "Bebas",
        "Swap used" => "Swap terpakai",
        "zRAM stored / physical" => "zRAM tersimpan / fisik",
        "Disabled" => "Nonaktif",
        "Average frequency" => "Frekuensi rata-rata",
        "Physical cores" => "Inti fisik",
        "Logical CPUs" => "CPU logis",
        "Processor" => "Prosesor",
        "Temperature" => "Suhu",
        "Graphics adapter" => "Adaptor grafis",
        "Dedicated memory" => "Memori khusus",
        "PCI address" => "Alamat PCI",
        "Power" => "Daya",
        "Utilization" => "Penggunaan",
        "Space used" => "Ruang terpakai",
        "File system" => "Sistem berkas",
        "Connected" => "Terhubung",
        "Disconnected" => "Terputus",
        "Unknown" => "Tidak diketahui",
        "Link speed" => "Kecepatan tautan",
        "Link" => "Tautan",
        "Received" => "Diterima",
        "Sent" => "Dikirim",
        "Receive" => "Terima",
        "Send" => "Kirim",
        "Download" => "Unduh",
        "Upload" => "Unggah",
        "Inactive or unavailable" => "Tidak aktif atau tidak tersedia",
        "Full capacity vs. design" => "Kapasitas penuh vs. desain",
        "Estimated time left" => "Perkiraan sisa waktu",
        "Charge cycles" => "Siklus pengisian",
        "Charge" => "Tingkat baterai",
        "Charging" => "Mengisi daya",
        "Discharging" => "Menggunakan baterai",
        "Full" => "Penuh",
        "Not charging" => "Tidak mengisi daya",
        "Name" => "Nama",
        "Tree" => "Hierarki",
        "Pin" => "Sematkan",
        "Pinned" => "Tersemat",
        "Unpin" => "Lepas sematan",
        "Details" => "Detail",
        "Close details" => "Tutup detail",
        "You" => "Anda",
        "Other or unknown" => "Lainnya atau tidak diketahui",
        "Cancel" => "Batal",
        "Close App" => "Tutup Aplikasi",
        "Could not close app" => "Tidak dapat menutup aplikasi",
        "End Process" => "Akhiri Proses",
        "End process?" => "Akhiri proses?",
        "Termination requested" => "Penghentian proses diminta",
        "No matching processes" => "Tidak ada proses yang cocok",
        "No matching apps" => "Tidak ada aplikasi yang cocok",
        "1 process" => "1 proses",
        "Search by name or PID" => "Cari nama atau PID",
        "Search apps by name or PID" => "Cari aplikasi atau PID",
        "Show parent and child processes in PID order" => {
            "Tampilkan proses induk dan anak sesuai urutan PID"
        }
        "Keep the selected process at the top" => "Sematkan proses terpilih di atas",
        "Resident memory may include shared memory." => {
            "Memori residen dapat mencakup memori bersama."
        }
        "App totals include all matched processes. Shared memory may be counted more than once." => {
            "Total aplikasi mencakup semua proses yang cocok. Memori bersama dapat dihitung lebih dari sekali."
        }
        "App metrics unavailable" => "Metrik aplikasi tidak tersedia",
        "Process metrics unavailable" => "Metrik proses tidak tersedia",
        "Permission denied" => "Akses ditolak",
        "Process already exited" => "Proses sudah berakhir",
        "Argivox protects its own process. Use the window close button." => {
            "Argivox melindungi prosesnya sendiri. Gunakan tombol tutup jendela."
        }
        "Ending processes is disabled while Argivox runs as root." => {
            "Penghentian proses dinonaktifkan saat Argivox berjalan sebagai root."
        }
        "This PID is reserved for the system." => "PID ini khusus untuk sistem.",
        "The process uses a different user ID." => {
            "Proses ini menggunakan ID pengguna yang berbeda."
        }
        "This process is in the chain that launched Argivox." => {
            "Proses ini termasuk dalam rantai proses yang menjalankan Argivox."
        }
        "This process leads a session. Ending it may disconnect other processes." => {
            "Proses ini memimpin sesi. Menghentikannya dapat memutus koneksi proses lain."
        }
        "Argivox protects processes in system service groups." => {
            "Argivox melindungi proses dalam grup layanan sistem."
        }
        "Argivox protects processes in login session groups." => {
            "Argivox melindungi proses dalam grup sesi login."
        }
        "The process no longer matches this app." => {
            "Proses ini tidak lagi cocok dengan aplikasi ini."
        }
        "Could not verify or end the process" => "Gagal memverifikasi atau mengakhiri proses",
        "PIDs" => "PID",
        _ => text,
    }
}

#[test]
fn language_priority() {
    assert!(prefers_indonesian(["id_ID.UTF-8", "en"]));
    assert!(prefers_indonesian(["fr", "id-ID"]));
    assert!(!prefers_indonesian(["en_US", "id"]));
    assert!(!prefers_indonesian(["de", "C"]));
}
