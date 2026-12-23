#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use base64::{engine::general_purpose::STANDARD, Engine};
use std::fs;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;

fn save_with_dialog(app: &tauri::AppHandle, filename: String, bytes: Vec<u8>) {
    let clean_name = filename.replace("/", "_").replace("\\", "_");
    let mut dialog = app.dialog().file().set_file_name(&clean_name);
    if let Some(downloads) = dirs::download_dir() {
        dialog = dialog.set_directory(downloads);
    }
    dialog.save_file(move |file_path| {
        if let Some(path) = file_path {
            if let Ok(path_buf) = path.into_path() {
                let _ = fs::write(path_buf, bytes);
            }
        }
    });
}

fn percent_decode(input: &str) -> String {
    let mut out = Vec::with_capacity(input.len());
    let b = input.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(hex) = std::str::from_utf8(&b[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

const INJECT_SCRIPT: &str = r##"
(function() {
    if (window.__waCustomInit) return;
    window.__waCustomInit = true;

    const blobMap = new Map();
    const origCreateObjectURL = URL.createObjectURL;
    URL.createObjectURL = function(obj) {
        const url = origCreateObjectURL.call(this, obj);
        if (obj instanceof Blob) {
            blobMap.set(url, obj);
        }
        return url;
    };

    function sendBase64ToRust(base64, filename) {
        const safeName = filename || "whatsapp-file";
        const targetUrl = "https://" + "wadownload.local" + "/?name=" + encodeURIComponent(safeName) + "&data=" + encodeURIComponent(base64);
        window.location.assign(targetUrl);
    }

    function sendBlobToRust(blob, filename) {
        const reader = new FileReader();
        reader.onloadend = function() {
            const base64 = reader.result.split(",")[1];
            sendBase64ToRust(base64, filename);
        };
        reader.readAsDataURL(blob);
    }

    function handleAnchor(anchor) {
        if (!anchor || !anchor.href) return false;
        const filename = anchor.getAttribute("download") || "whatsapp-file";
        if (anchor.href.startsWith("blob:")) {
            const blob = blobMap.get(anchor.href);
            if (blob) {
                sendBlobToRust(blob, filename);
                return true;
            }
        } else if (anchor.href.startsWith("data:") && anchor.hasAttribute("download")) {
            const parts = anchor.href.split(",");
            if (parts.length > 1) {
                sendBase64ToRust(parts[1], filename);
                return true;
            }
        }
        return false;
    }

    window.showSaveFilePicker = async function(opts) {
        const suggestedName = (opts && opts.suggestedName) ? opts.suggestedName : "whatsapp-file";
        const chunks = [];
        return {
            name: suggestedName,
            createWritable: async function() {
                return {
                    write: async function(data) {
                        if (data instanceof Blob) {
                            chunks.push(data);
                        } else if (data && data.data) {
                            chunks.push(new Blob([data.data]));
                        } else {
                            chunks.push(new Blob([data]));
                        }
                    },
                    close: async function() {
                        const fullBlob = new Blob(chunks);
                        sendBlobToRust(fullBlob, suggestedName);
                    }
                };
            }
        };
    };

    const origClick = HTMLAnchorElement.prototype.click;
    HTMLAnchorElement.prototype.click = function() {
        if (handleAnchor(this)) return;
        return origClick.apply(this, arguments);
    };

    const origDispatch = EventTarget.prototype.dispatchEvent;
    EventTarget.prototype.dispatchEvent = function(event) {
        if (this instanceof HTMLAnchorElement && event && event.type === "click") {
            if (handleAnchor(this)) return true;
        }
        return origDispatch.apply(this, arguments);
    };

    const themes = {
        default: { name: "☀️ Terang (Default)", filter: "none" },
        dark:    { name: "🌙 Gelap (Native)",   filter: "none" },
        nord:    { name: "❄️ Nord Frost",       filter: "invert(0.88) hue-rotate(180deg) saturate(1.15) contrast(0.95)" },
        dracula: { name: "🧛 Dracula",          filter: "invert(0.92) hue-rotate(210deg) saturate(1.4)" },
        sepia:   { name: "📜 Sepia Hangat",     filter: "sepia(0.35) contrast(0.98) brightness(0.97)" }
    };

    function applyTheme(key) {
        localStorage.setItem("custom_wa_theme", key);
        if (key === "dark") {
            document.body.classList.add("dark");
        } else {
            document.body.classList.remove("dark");
        }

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
            background: "rgba(30, 30, 35, 0.88)",
            backdropFilter: "blur(6px)",
            padding: "4px 10px",
            borderRadius: "8px",
            boxShadow: "0 2px 10px rgba(0,0,0,0.3)",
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
        setInterval(createSwitcherUI, 3000);
    });
})();
"##;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.close();
            }

            let app_handle = app.handle().clone();
            let url = WebviewUrl::External("https://web.whatsapp.com".parse().unwrap());
            let window = WebviewWindowBuilder::new(app, "whatsapp", url)
                .title("WhatsApp - Coder: tezzaigha")
                .inner_size(1150.0, 780.0)
                .min_inner_size(800.0, 600.0)
                .user_agent("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
                .initialization_script(INJECT_SCRIPT)
                .on_navigation(move |url| {
                    let host = url.host_str().unwrap_or("");
                    if host == "wadownload.local" {
                        if let Some(query) = url.query() {
                            let mut filename = String::from("whatsapp-file");
                            let mut b64_encoded = String::new();
                            for pair in query.split('&') {
                                if let Some((k, v)) = pair.split_once('=') {
                                    if k == "name" {
                                        filename = percent_decode(v);
                                    } else if k == "data" {
                                        b64_encoded = percent_decode(v);
                                    }
                                }
                            }
                            if !b64_encoded.is_empty() {
                                if let Ok(bytes) = STANDARD.decode(&b64_encoded) {
                                    save_with_dialog(&app_handle, filename, bytes);
                                }
                            }
                        }
                        return false;
                    }

                    if host.ends_with("whatsapp.com") || host.ends_with("whatsapp.net") || url.scheme() == "blob" || url.scheme() == "data" || url.scheme() == "about" {
                        true
                    } else {
                        let _ = open::that(url.as_str());
                        false
                    }
                })
                .build()?;

            #[cfg(target_os = "linux")]
            {
                use webkit2gtk::{DownloadExt, PermissionRequestExt, SettingsExt, WebContextExt, WebViewExt};
                let dialog_app = app.handle().clone();
                let _ = window.with_webview(move |webview| {
                    let wk = webview.inner();
                    if let Some(settings) = wk.settings() {
                        settings.set_enable_media_stream(true);
                        settings.set_enable_mediasource(true);
                        settings.set_enable_webrtc(true);
                        settings.set_javascript_can_access_clipboard(true);
                    }
                    wk.connect_permission_request(|_, req| {
                        req.allow();
                        true
                    });
                    if let Some(ctx) = wk.context() {
                        let ctx_app = dialog_app.clone();
                        ctx.connect_download_started(move |_, download| {
                            let dl_app = ctx_app.clone();
                            download.connect_decide_destination(move |dl, suggested| {
                                let (tx, rx) = std::sync::mpsc::channel();
                                let mut dialog = dl_app.dialog().file().set_file_name(suggested);
                                if let Some(downloads) = dirs::download_dir() {
                                    dialog = dialog.set_directory(downloads);
                                }
                                dialog.save_file(move |file_path| {
                                    let _ = tx.send(file_path.and_then(|p| p.into_path().ok()));
                                });
                                if let Ok(Some(target)) = rx.recv() {
                                    let uri = format!("file://{}", target.to_string_lossy());
                                    dl.set_destination(&uri);
                                    true
                                } else {
                                    dl.cancel();
                                    false
                                }
                            });
                        });
                    }
                });
            }

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Gagal menjalankan WhatsApp Desktop");
}
