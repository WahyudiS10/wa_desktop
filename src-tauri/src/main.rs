#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use base64::{engine::general_purpose::STANDARD, Engine};
use std::fs;
use std::process::Command;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};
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

fn trigger_desktop_notif(title: &str, body: &str) {
    let _ = Command::new("notify-send")
        .arg("-u")
        .arg("critical")
        .arg("-i")
        .arg("dialog-information")
        .arg(title)
        .arg(body)
        .spawn();
}

const INJECT_SCRIPT: &str = r##"
(function() {
    if (window.__waCustomInit) return;
    window.__waCustomInit = true;

    try {
        Object.defineProperty(document, "hidden", { get: () => false });
        Object.defineProperty(document, "visibilityState", { get: () => "visible" });
    } catch (e) {}

    let lastNotifKey = "";
    let lastNotifTime = 0;
    function dispatchNativeNotif(title, body) {
        const t = (title || "WhatsApp").toString();
        const b = (body || "Pesan baru masuk").toString();
        const key = t + "::" + b;
        const now = Date.now();
        if (key === lastNotifKey && (now - lastNotifTime) < 2000) return;
        lastNotifKey = key;
        lastNotifTime = now;

        try {
            if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.wanotify) {
                window.webkit.messageHandlers.wanotify.postMessage(t + "|||" + b);
            }
        } catch (e) {}
    }

    const NativeNotification = function(title, options) {
        const body = (options && options.body) ? options.body : "Pesan baru masuk";
        dispatchNativeNotif(title, body);
        return {
            close: function() {},
            addEventListener: function() {},
            removeEventListener: function() {}
        };
    };
    NativeNotification.permission = "granted";
    NativeNotification.requestPermission = function(cb) {
        if (cb) cb("granted");
        return Promise.resolve("granted");
    };
    window.Notification = NativeNotification;

    if (window.ServiceWorkerRegistration && ServiceWorkerRegistration.prototype) {
        const origShowNotif = ServiceWorkerRegistration.prototype.showNotification;
        ServiceWorkerRegistration.prototype.showNotification = function(title, options) {
            const body = (options && options.body) ? options.body : "Pesan baru masuk";
            dispatchNativeNotif(title, body);
            if (origShowNotif) {
                return origShowNotif.apply(this, arguments).catch(() => {});
            }
            return Promise.resolve();
        };
    }

    const origAudioPlay = HTMLMediaElement.prototype.play;
    HTMLMediaElement.prototype.play = function() {
        if (this.tagName === "AUDIO") {
            dispatchNativeNotif("WhatsApp", "Pesan baru masuk");
        }
        return origAudioPlay.apply(this, arguments);
    };

    let lastTitleCount = "";
    setInterval(() => {
        const match = document.title.match(/^\((\d+)\)/);
        if (match && match[1] !== lastTitleCount) {
            lastTitleCount = match[1];
            dispatchNativeNotif("WhatsApp", match[1] + " pesan baru belum dibaca");
        } else if (!match) {
            lastTitleCount = "";
        }
    }, 1500);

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
        default:       { name: "☀️ Terang (Default)", filter: "none", css: "" },
        dark:          { name: "🌙 Gelap (Native)",   filter: "none", css: "" },
        telegram_day:  {
            name: "✈️ Telegram Day",
            filter: "none",
            css: `
                body, #app { background-color: #e7ebf0 !important; }
                [data-testid="chat-list"], #pane-side { background-color: #ffffff !important; border-right: 1px solid #dfe5ec !important; }
                header { background-color: #5288c1 !important; color: #ffffff !important; }
                header span, header svg { color: #ffffff !important; }
                [data-testid="conversation-panel-wrapper"] { background-color: #c8d9ea !important; }
                .message-out > div { background-color: #effdde !important; border-radius: 12px !important; box-shadow: 0 1px 2px rgba(0,0,0,0.08) !important; }
                .message-in > div { background-color: #ffffff !important; border-radius: 12px !important; box-shadow: 0 1px 2px rgba(0,0,0,0.08) !important; }
                footer { background-color: #ffffff !important; border-top: 1px solid #dfe5ec !important; }
            `
        },
        telegram_night: {
            name: "🌌 Telegram Night",
            filter: "none",
            css: `
                body, #app, .dark {
                    --app-background: #0e1621 !important;
                    --background-default: #17212b !important;
                    --background-default-active: #2b5278 !important;
                    --background-default-hover: #202b36 !important;
                    --panel-background: #17212b !important;
                    --panel-background-colored: #17212b !important;
                    --panel-header-background: #17212b !important;
                    --conversation-panel-background: #0e1621 !important;
                    --incoming-background: #182533 !important;
                    --outgoing-background: #2b5278 !important;
                    --compose-input-background: #242f3d !important;
                    --rich-text-panel-background: #17212b !important;
                    --primary: #f5f5f5 !important;
                    --secondary: #7f91a4 !important;
                    background-color: #0e1621 !important;
                }
                [data-testid="chat-list"], #pane-side, header, footer { background-color: #17212b !important; border-color: #0e1621 !important; }
                [data-testid="conversation-panel-wrapper"] { background-color: #0e1621 !important; }
                .message-out > div { background-color: #2b5278 !important; color: #ffffff !important; border-radius: 12px !important; }
                .message-in > div { background-color: #182533 !important; color: #f5f5f5 !important; border-radius: 12px !important; }
            `
        },
        nord:          { name: "❄️ Nord Frost",       filter: "invert(0.88) hue-rotate(180deg) saturate(1.15) contrast(0.95)", css: "" },
        dracula:       { name: "🧛 Dracula",          filter: "invert(0.92) hue-rotate(210deg) saturate(1.4)", css: "" },
        sepia:         { name: "📜 Sepia Hangat",     filter: "sepia(0.35) contrast(0.98) brightness(0.97)", css: "" }
    };

    function applyTheme(key) {
        localStorage.setItem("custom_wa_theme", key);
        if (key === "dark" || key === "telegram_night") {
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
        let cssOut = t.css || "";
        if (t.filter !== "none") {
            cssOut += `
                html { filter: ${t.filter} !important; }
                img, video, canvas, [data-ref], #wa-theme-switcher { filter: ${t.filter} !important; }
            `;
        }
        styleTag.innerHTML = cssOut;
    }

    function createSwitcherUI() {
        if (document.getElementById("wa-theme-switcher")) return;

        const container = document.createElement("div");
        container.id = "wa-theme-switcher";
        Object.assign(container.style, {
            position: "fixed",
            top: "8px",
            left: "50%",
            transform: "translateX(-50%)",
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

            let show_item = MenuItem::with_id(app, "show", "Buka WhatsApp", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Keluar", true, None::<&str>)?;
            let tray_menu = Menu::with_items(app, &[&show_item, &quit_item])?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&tray_menu)
                .tooltip("WhatsApp Desktop - Coder: tezzaigha")
                .on_menu_event(|app, event| {
                    match event.id.as_ref() {
                        "show" => {
                            if let Some(w) = app.get_webview_window("whatsapp") {
                                let _ = w.show();
                                let _ = w.set_focus();
                            }
                        }
                        "quit" => {
                            std::process::exit(0);
                        }
                        _ => {}
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            let _tray = tray_builder.build(app)?;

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

            let win_clone = window.clone();
            window.on_window_event(move |event| {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = win_clone.hide();
                }
            });

            #[cfg(target_os = "linux")]
            {
                use webkit2gtk::{DownloadExt, NotificationExt, PermissionRequestExt, SettingsExt, UserContentManagerExt, WebContextExt, WebViewExt};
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
                    wk.connect_show_notification(|_, notif| {
                        let title = notif.title().map(|s| s.to_string()).unwrap_or_else(|| "WhatsApp".to_string());
                        let body = notif.body().map(|s| s.to_string()).unwrap_or_else(|| "Pesan baru masuk".to_string());
                        trigger_desktop_notif(&title, &body);
                        true
                    });
                    if let Some(ucm) = wk.user_content_manager() {
                        ucm.register_script_message_handler("wanotify");
                        ucm.connect_script_message_received(Some("wanotify"), |_, val| {
                            if let Some(js_val) = val.js_value() {
                                let text = js_val.to_string();
                                if let Some((t, b)) = text.split_once("|||") {
                                    trigger_desktop_notif(t, b);
                                } else {
                                    trigger_desktop_notif("WhatsApp", &text);
                                }
                            }
                        });
                    }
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
