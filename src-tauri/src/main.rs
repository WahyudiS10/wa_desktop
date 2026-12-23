#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::Manager;

const THEME_INJECTOR_JS: &str = r##"
(function() {
    if (window.__waThemeInjected) return;
    window.__waThemeInjected = true;

    const themes = {
        default: { name: "☀️ Terang (Default)", filter: "none" },
        dark:    { name: "🌙 Gelap (Native)",   filter: "none" },
        nord:    { name: "❄️ Nord Frost",       filter: "invert(0.88) hue-rotate(180deg) saturate(1.15) contrast(0.95)" },
        dracula: { name: "🧛 Dracula",          filter: "invert(0.92) hue-rotate(210deg) saturate(1.4)" },
        sepia:   { name: "📜 Sepia Hangat",     filter: "sepia(0.35) contrast(0.98) brightness(0.97)" }
    };

    function applyTheme(key) {
        localStorage.setItem("custom_wa_theme", key);
        
        // Atur class dark/light bawaan WhatsApp Web
        if (key === "dark") {
            document.body.classList.add("dark");
        } else {
            document.body.classList.remove("dark");
        }

        // Terapkan filter CSS ke root aplikasi tanpa merusak gambar/video/QR code
        let styleTag = document.getElementById("custom-wa-theme-style");
        if (!styleTag) {
            styleTag = document.createElement("style");
            styleTag.id = "custom-wa-theme-style";
            document.head.appendChild(styleTag);
        }

        const t = themes[key] || themes.default;
        if (t.filter !== "none") {
            styleTag.innerHTML = `
                html { filter: ${t.filter} !important; }
img, video, canvas, [data-ref], #wa-theme-switcher { filter: ${t.filter} !important; }

            `;
        } else {
            styleTag.innerHTML = "";
        }
    }

    function createSwitcherUI() {
        if (document.getElementById("wa-theme-switcher")) return;

        const container = document.createElement("div");
        container.id = "wa-theme-switcher";
        Object.assign(container.style, {
            position: "fixed",
            bottom: "14px",
            left: "14px",
            zIndex: "999999",
            background: "rgba(30, 30, 35, 0.85)",
            backdropFilter: "blur(6px)",
            padding: "4px 8px",
            borderRadius: "8px",
            boxShadow: "0 2px 10px rgba(0,0,0,0.25)",
            fontFamily: "sans-serif",
            fontSize: "12px",
            color: "#fff",
            display: "flex",
            alignItems: "center",
            gap: "6px"
        });

        const select = document.createElement("select");
        Object.assign(select.style, {
            background: "transparent",
            color: "#fff",
            border: "none",
            outline: "none",
            cursor: "pointer",
            fontSize: "12px"
        });

        Object.entries(themes).forEach(([key, val]) => {
            const opt = document.createElement("option");
            opt.value = key;
            opt.textContent = val.name;
            opt.style.background = "#222";
            select.appendChild(opt);
        });

        const saved = localStorage.getItem("custom_wa_theme") || "default";
        select.value = saved;
        applyTheme(saved);

        select.addEventListener("change", (e) => applyTheme(e.target.value));
        container.appendChild(select);
        const credit = document.createElement("span");
        credit.textContent = "| Coder: tezzaigha";
        Object.assign(credit.style, {
            color: "#9ca3af",
            fontSize: "11px",
            paddingLeft: "4px",
            userSelect: "none"
        });
        container.appendChild(credit);

        document.body.appendChild(container);
    }

    window.addEventListener("DOMContentLoaded", () => {
        createSwitcherUI();
        setInterval(createSwitcherUI, 3000); // Jaga agar tombol tetap muncul saat SPA navigasi
    });
})();
"##;

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.eval(THEME_INJECTOR_JS);
            }
            Ok(())
        })
        .on_page_load(|window, _| {
            let _ = window.eval(THEME_INJECTOR_JS);
        })
        .run(tauri::generate_context!())
        .expect("Gagal menjalankan aplikasi WhatsApp Tauri");
}
