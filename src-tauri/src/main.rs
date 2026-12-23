#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::fs;
use std::process::Command;
use std::time::Duration;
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

fn get_9router_key() -> String {
    if let Some(home) = dirs::home_dir() {
        for rel in [".hermes/.env", ".9router/.env", ".hermes/config.yaml"] {
            if let Ok(content) = fs::read_to_string(home.join(rel)) {
                for token in content.split(|c: char| c.is_whitespace() || c == '=' || c == '"' || c == '\'' || c == ':') {
                    if token.starts_with("sk-") && token.len() > 15 {
                        return token.to_string();
                    }
                }
            }
        }
    }
    String::from("9router")
}

fn ask_9router(sender: &str, history_json: &str) -> Result<String, String> {
    static HTTP_CLIENT: std::sync::OnceLock<reqwest::blocking::Client> = std::sync::OnceLock::new();
    let client = HTTP_CLIENT.get_or_init(|| {
        reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(25))
            .pool_max_idle_per_host(4)
            .build()
            .unwrap_or_else(|_| reqwest::blocking::Client::new())
    });

    let endpoint = ["http://", "127.0.0.1", ":20128/v1/chat/completions"].concat();
    let api_key = get_9router_key();

    let mut messages = vec![json!({
        "role": "system",
        "content": format!("Kamu adalah tezzaigha yang sedang membalas chat WhatsApp pribadi dari {}. Balas dengan gaya ketikan WhatsApp asli orang Indonesia: santai, akrab, singkat (1-2 kalimat pendek saja), tidak kaku, tidak memakai bullet point atau salam formal, dan langsung nyambung menjawab pesan terakhir lawan bicara. Jangan pernah mengaku sebagai AI atau bot.", sender)
    })];

    if let Ok(turns) = serde_json::from_str::<Vec<Value>>(history_json) {
        for turn in turns {
            if let (Some(role), Some(content)) = (turn["role"].as_str(), turn["content"].as_str()) {
                let clean = content.trim();
                if !clean.is_empty() {
                    messages.push(json!({
                        "role": role,
                        "content": clean
                    }));
                }
            }
        }
    }

    if messages.len() == 1 {
        messages.push(json!({
            "role": "user",
            "content": history_json
        }));
    }

    let fast_models = [
        "cf/@cf/meta/llama-3.3-70b-instruct-fp8-fast",
        "cf/@cf/meta/llama-3.1-8b-instruct-awq",
        "tezzaigha"
    ];
    let mut last_err = String::from("Err");

    for model_name in fast_models {
        let payload = json!({
            "model": model_name,
            "stream": false,
            "max_tokens": 90,
            "messages": messages,
            "temperature": 0.65
        });

        match client
            .post(&endpoint)
            .header("Authorization", format!("Bearer {}", api_key))
            .json(&payload)
            .send()
        {
            Ok(res) => {
                let code = res.status().as_u16();
                if let Ok(raw_text) = res.text() {
                    if let Ok(data) = serde_json::from_str::<Value>(&raw_text) {
                        if let Some(ans) = data["choices"][0]["message"]["content"].as_str() {
                            let trimmed = ans.trim();
                            if !trimmed.is_empty() {
                                return Ok(trimmed.to_string());
                            }
                        }
                    }
                    let mut combined = String::new();
                    for line in raw_text.lines() {
                        let clean = line.trim().strip_prefix("data:").unwrap_or(line.trim()).trim();
                        if clean.is_empty() || clean == "[DONE]" {
                            continue;
                        }
                        if let Ok(chunk) = serde_json::from_str::<Value>(clean) {
                            if let Some(part) = chunk["choices"][0]["delta"]["content"]
                                .as_str()
                                .or_else(|| chunk["choices"][0]["message"]["content"].as_str())
                            {
                                combined.push_str(part);
                            }
                        }
                    }
                    let final_str = combined.trim().to_string();
                    if !final_str.is_empty() {
                        return Ok(final_str);
                    }
                    last_err = format!("Empty({})", code);
                }
            }
            Err(e) => {
                last_err = if e.is_timeout() { String::from("Timeout") } else { String::from("ConnErr") };
            }
        }
    }
    Err(last_err)
}

const INJECT_SCRIPT: &str = r##"
(function() {
    if (window.__waCustomInit) return;
    window.__waCustomInit = true;
    window.__waBlurMode = localStorage.getItem("custom_wa_blur") === "1";
    window.__waAiMode = false;
    window.__waAiBusy = false;
    window.__waRepliedSet = new Set();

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
        const t = document.title || "";
        if (t.startsWith("(") && t.indexOf(")") > 1) {
            const cnt = t.slice(1, t.indexOf(")"));
            if (cnt !== lastTitleCount) {
                lastTitleCount = cnt;
                dispatchNativeNotif("WhatsApp", cnt + " pesan baru belum dibaca");
            }
        } else {
            lastTitleCount = "";
        }
    }, 1500);

    window.__waAiBusySince = 0;

    window.__waReceiveAiErr = function(err) {
        window.__waAiBusy = false;
        window.__waAiBusySince = 0;
        const b = document.getElementById("wa-ai-btn");
        if (b && window.__waAiMode) b.textContent = "🤖 " + (err || "Err");
    };

    window.__waReceiveAiReply = function(replyText, errMsg) {
        window.__waAiBusy = false;
        window.__waAiBusySince = 0;
        const aiBtn = document.getElementById("wa-ai-btn");
        if (aiBtn && window.__waAiMode) {
            aiBtn.textContent = replyText ? "🤖 AI: ON" : ("🤖 " + (errMsg || "Gagal"));
        }
        if (!replyText || !window.__waAiMode) return;
        const inputBox = document.querySelector("footer [contenteditable=\"true\"]");
        if (!inputBox) return;
        inputBox.focus();

        const finalMsg = replyText.trim();
        document.execCommand("selectAll", false, null);
        document.execCommand("insertText", false, finalMsg);

        setTimeout(() => {
            const sendBtn = document.querySelector("footer button[aria-label*=\"Kirim\"]")
                || document.querySelector("footer button[aria-label*=\"Send\"]")
                || (document.querySelector("footer span[data-icon=\"send\"]") && document.querySelector("footer span[data-icon=\"send\"]").closest("button"));
            if (sendBtn) {
                sendBtn.click();
            } else {
                inputBox.dispatchEvent(new KeyboardEvent("keydown", {
                    key: "Enter",
                    code: "Enter",
                    keyCode: 13,
                    which: 13,
                    bubbles: true
                }));
            }
        }, 150);
    };

    function isOutgoingBubble(el) {
        if (el.closest(".message-out") || el.closest("[data-id^=\"true_\"]")) return true;
        if (el.closest(".message-in") || el.closest("[data-id^=\"false_\"]")) return false;
        const rect = el.getBoundingClientRect();
        return rect.left > (window.innerWidth * 0.55);
    }

    function cleanBubbleText(el) {
        const copySpan = el.querySelector(".copyable-text span");
        if (copySpan && copySpan.innerText) {
            return copySpan.innerText.trim();
        }
        const raw = (el.innerText || "").trim();
        const lines = raw.split(String.fromCharCode(10)).map(s => s.trim()).filter(Boolean);
        if (lines.length > 1) {
            const last = lines[lines.length - 1];
            if (last.length <= 8 && (last.indexOf(":") !== -1 || last.indexOf(".") !== -1)) {
                lines.pop();
            }
        }
        return lines.join(" ").trim();
    }

    function triggerAiForChat(sender, dedupKey, payloadJson) {
        if (!payloadJson || !dedupKey) return;
        const sig = sender + "::" + dedupKey;
        if (window.__waRepliedSet.has(sig)) return;
        window.__waRepliedSet.add(sig);
        window.__waAiBusy = true;
        window.__waAiBusySince = Date.now();
        const aiBtn = document.getElementById("wa-ai-btn");
        if (aiBtn) aiBtn.textContent = "🤖 AI: Mikir...";
        try {
            if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.waai) {
                window.webkit.messageHandlers.waai.postMessage(sender + "|||" + payloadJson);
            } else {
                window.__waAiBusy = false;
            }
        } catch (e) {
            window.__waAiBusy = false;
        }
    }

    function scanUnreadForAi() {
        if (!window.__waAiMode) return;
        if (window.__waAiBusy) {
            if (window.__waAiBusySince && (Date.now() - window.__waAiBusySince) > 12000) {
                window.__waAiBusy = false;
                window.__waAiBusySince = 0;
            } else {
                return;
            }
        }

        const allRows = Array.from(document.querySelectorAll("[data-pre-plain-text]"));
        if (allRows.length > 0) {
            const lastRow = allRows[allRows.length - 1];
            if (!isOutgoingBubble(lastRow)) {
                const rawMeta = lastRow.getAttribute("data-pre-plain-text") || "";
                let sender = "Teman";
                const closeBracket = rawMeta.indexOf("]");
                const colonIdx = rawMeta.lastIndexOf(":");
                if (closeBracket !== -1 && colonIdx > closeBracket) {
                    sender = rawMeta.slice(closeBracket + 1, colonIdx).trim() || "Teman";
                }
                const lastCleanMsg = cleanBubbleText(lastRow);
                const msgId = (lastRow.closest("[data-id]") && lastRow.closest("[data-id]").getAttribute("data-id")) || lastCleanMsg;
                if (lastCleanMsg && !window.__waRepliedSet.has(sender + "::" + msgId)) {
                    const turns = [];
                    for (const r of allRows.slice(-8)) {
                        const txt = cleanBubbleText(r);
                        if (!txt) continue;
                        const role = isOutgoingBubble(r) ? "assistant" : "user";
                        if (turns.length > 0 && turns[turns.length - 1].role === role) {
                            turns[turns.length - 1].content += "\n" + txt;
                        } else {
                            turns.push({ role: role, content: txt });
                        }
                    }
                    triggerAiForChat(sender, msgId, JSON.stringify(turns));
                    return;
                }
            }
        }

        const paneSide = document.getElementById("pane-side");
        if (!paneSide) return;

        const badges = paneSide.querySelectorAll("span[aria-label*=\"belum dibaca\"], span[aria-label*=\"unread\"]");
        for (const badge of badges) {
            const row = badge.closest("[role=\"listitem\"]") || badge.closest("[role=\"row\"]");
            if (!row) continue;
            const textLines = (row.innerText || "").split(String.fromCharCode(10)).map(s => s.trim()).filter(Boolean);
            const sender = textLines[0] || "Teman";
            const preview = textLines.slice(1).join(" ");
            if (window.__waRepliedSet.has(sender + "::" + preview)) continue;

            const targets = [
                row.querySelector("span[title]"),
                row.querySelector("[role=\"gridcell\"]"),
                row
            ].filter(Boolean);
            for (const el of targets) {
                const rect = el.getBoundingClientRect();
                const cx = rect.left + Math.min(30, rect.width / 2);
                const cy = rect.top + rect.height / 2;
                ["pointerdown", "mousedown", "pointerup", "mouseup", "click"].forEach(ev => {
                    el.dispatchEvent(new MouseEvent(ev, {
                        bubbles: true,
                        cancelable: true,
                        view: window,
                        clientX: cx,
                        clientY: cy,
                        button: 0
                    }));
                });
            }
            break;
        }
    }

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
        const targetUrl = "https://wadownload.local/?name=" + encodeURIComponent(safeName) + "&data=" + encodeURIComponent(base64);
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
                img, video, canvas, [data-ref], #wa-theme-switcher, #wa-direct-modal { filter: ${t.filter} !important; }
            `;
        }
        styleTag.innerHTML = cssOut;
    }

    function markRightPane() {
        const paneSide = document.getElementById("pane-side");
        if (!paneSide) return;
        const sideRight = paneSide.getBoundingClientRect().right;
        document.querySelectorAll("#app div").forEach((el) => {
            if (el.id === "wa-theme-switcher" || el.id === "wa-direct-modal" || el.closest("#wa-theme-switcher") || el.closest("#wa-direct-modal")) return;
            const rect = el.getBoundingClientRect();
            if (rect.left >= sideRight - 5 && rect.width > 300 && rect.height > 400 && rect.top <= 80) {
                el.setAttribute("data-wa-right-pane", "1");
            }
        });
    }

    function applyPrivacyBlur(enabled) {
        window.__waBlurMode = enabled;
        localStorage.setItem("custom_wa_blur", enabled ? "1" : "0");
        markRightPane();
        let blurTag = document.getElementById("custom-wa-blur-style");
        if (!blurTag) {
            blurTag = document.createElement("style");
            blurTag.id = "custom-wa-blur-style";
            document.head.appendChild(blurTag);
        }
        if (enabled) {
            blurTag.innerHTML = `
                #pane-side [role="listitem"] span,
                #pane-side [role="row"] span,
                #pane-side img,
                [data-wa-right-pane="1"] {
                    filter: blur(8px) !important;
                    transition: filter 0.18s ease !important;
                }
                #pane-side [role="listitem"]:hover span,
                #pane-side [role="listitem"]:hover img,
                #pane-side [role="row"]:hover span,
                #pane-side [role="row"]:hover img,
                [data-wa-right-pane="1"]:hover,
                [data-wa-right-pane="1"]:focus-within {
                    filter: none !important;
                }
            `;
        } else {
            blurTag.innerHTML = "";
        }
        const btn = document.getElementById("wa-blur-btn");
        if (btn) {
            btn.textContent = enabled ? "🔒 Blur: ON" : "🔓 Blur: OFF";
            btn.style.setProperty("background", enabled ? "#25d366" : "#374151", "important");
            btn.style.setProperty("color", enabled ? "#111111" : "#ffffff", "important");
            btn.style.setProperty("white-space", "nowrap", "important");
        }
    }

    function openDirectChatModal() {
        if (document.getElementById("wa-direct-modal")) return;
        const overlay = document.createElement("div");
        overlay.id = "wa-direct-modal";
        Object.assign(overlay.style, {
            position: "fixed",
            inset: "0",
            zIndex: "9999999",
            background: "rgba(0, 0, 0, 0.55)",
            backdropFilter: "blur(4px)",
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            fontFamily: "sans-serif"
        });

        const box = document.createElement("div");
        Object.assign(box.style, {
            background: "#1f2937",
            color: "#fff",
            padding: "18px 20px",
            borderRadius: "12px",
            width: "330px",
            boxShadow: "0 10px 30px rgba(0,0,0,0.45)",
            display: "flex",
            flexDirection: "column",
            gap: "12px"
        });

        const heading = document.createElement("div");
        heading.textContent = "📞 Chat Tanpa Simpan Nomor";
        heading.style.fontWeight = "bold";
        heading.style.fontSize = "14px";

        const input = document.createElement("input");
        input.type = "text";
        input.placeholder = "Contoh: 08123456789 atau 62812...";
        Object.assign(input.style, {
            padding: "9px 12px",
            borderRadius: "8px",
            border: "1px solid #374151",
            background: "#111827",
            color: "#fff",
            fontSize: "13px",
            outline: "none"
        });

        const actions = document.createElement("div");
        Object.assign(actions.style, {
            display: "flex",
            justifyContent: "flex-end",
            gap: "8px"
        });

        const cancelBtn = document.createElement("button");
        cancelBtn.textContent = "Batal";
        Object.assign(cancelBtn.style, {
            padding: "6px 12px",
            borderRadius: "6px",
            border: "none",
            background: "#374151",
            color: "#fff",
            cursor: "pointer",
            fontSize: "12px"
        });

        const goBtn = document.createElement("button");
        goBtn.textContent = "Mulai Chat";
        Object.assign(goBtn.style, {
            padding: "6px 14px",
            borderRadius: "6px",
            border: "none",
            background: "#25d366",
            color: "#111",
            fontWeight: "bold",
            cursor: "pointer",
            fontSize: "12px"
        });

        function submitNumber() {
            let num = input.value.replace(/[^0-9]/g, "");
            if (!num) return;
            if (num.startsWith("0")) {
                num = "62" + num.slice(1);
            }
            overlay.remove();
            const a = document.createElement("a");
            a.href = "https://whatsapp.com" + num;
            document.body.appendChild(a);
            a.click();
            a.remove();
        }

        cancelBtn.addEventListener("click", () => overlay.remove());
        overlay.addEventListener("click", (e) => {
            if (e.target === overlay) overlay.remove();
        });
        goBtn.addEventListener("click", submitNumber);
        input.addEventListener("keydown", (e) => {
            if (e.key === "Enter") submitNumber();
            if (e.key === "Escape") overlay.remove();
        });

        actions.appendChild(cancelBtn);
        actions.appendChild(goBtn);
        box.appendChild(heading);
        box.appendChild(input);
        box.appendChild(actions);
        overlay.appendChild(box);
        document.body.appendChild(overlay);
        setTimeout(() => input.focus(), 50);
    }

    document.addEventListener("keydown", (e) => {
        if (e.ctrlKey && (e.key === "b" || e.key === "B")) {
            e.preventDefault();
            applyPrivacyBlur(!window.__waBlurMode);
        }
    });

    function createSwitcherUI() {
        if (!document.body) return;
        let container = document.getElementById("wa-theme-switcher");
        if (!container) {
            container = document.createElement("div");
            container.id = "wa-theme-switcher";
            Object.assign(container.style, {
                position: "fixed",
                top: "8px",
                left: "50%",
                transform: "translateX(-50%)",
                zIndex: "999999",
                background: "rgba(30, 30, 35, 0.92)",
                backdropFilter: "blur(6px)",
                padding: "4px 10px",
                borderRadius: "8px",
                boxShadow: "0 2px 10px rgba(0,0,0,0.35)",
                fontFamily: "sans-serif",
                fontSize: "12px",
                color: "#fff",
                display: "flex",
                alignItems: "center",
                gap: "8px"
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

            const blurBtn = document.createElement("button");
            blurBtn.id = "wa-blur-btn";
            blurBtn.type = "button";
            Object.assign(blurBtn.style, {
                border: "none",
                borderRadius: "6px",
                padding: "4px 10px",
                cursor: "pointer",
                fontSize: "11px",
                fontWeight: "bold",
                whiteSpace: "nowrap"
            });
            blurBtn.addEventListener("click", (e) => {
                e.preventDefault();
                e.stopPropagation();
                applyPrivacyBlur(!window.__waBlurMode);
            });
            container.appendChild(blurBtn);
            applyPrivacyBlur(window.__waBlurMode);

            const aiBtn = document.createElement("button");
            aiBtn.id = "wa-ai-btn";
            aiBtn.type = "button";
            aiBtn.textContent = "🤖 AI: OFF";
            Object.assign(aiBtn.style, {
                background: "#374151",
                color: "#ffffff",
                border: "none",
                borderRadius: "6px",
                padding: "4px 10px",
                cursor: "pointer",
                fontSize: "11px",
                fontWeight: "bold",
                whiteSpace: "nowrap"
            });
            aiBtn.addEventListener("click", (e) => {
                e.preventDefault();
                e.stopPropagation();
                window.__waAiMode = !window.__waAiMode;
                window.__waAiBusy = false;
                aiBtn.textContent = window.__waAiMode ? "🤖 AI: ON" : "🤖 AI: OFF";
                aiBtn.style.setProperty("background", window.__waAiMode ? "#25d366" : "#374151", "important");
                aiBtn.style.setProperty("color", window.__waAiMode ? "#111111" : "#ffffff", "important");
            });
            container.appendChild(aiBtn);

            const directBtn = document.createElement("button");
            directBtn.id = "wa-direct-btn";
            directBtn.type = "button";
            directBtn.textContent = "📞 Nomor Baru";
            Object.assign(directBtn.style, {
                background: "#374151",
                color: "#ffffff",
                border: "none",
                borderRadius: "6px",
                padding: "4px 10px",
                cursor: "pointer",
                fontSize: "11px",
                fontWeight: "bold",
                whiteSpace: "nowrap"
            });
            directBtn.addEventListener("click", (e) => {
                e.preventDefault();
                e.stopPropagation();
                openDirectChatModal();
            });
            container.appendChild(directBtn);

            const credit = document.createElement("span");
            credit.textContent = "| Coder: tezzaigha";
            Object.assign(credit.style, {
                color: "#9ca3af",
                fontSize: "11px",
                paddingLeft: "2px",
                userSelect: "none",
                whiteSpace: "nowrap"
            });
            container.appendChild(credit);

            document.body.appendChild(container);
        }
    }

    window.addEventListener("DOMContentLoaded", () => {
        createSwitcherUI();
        setInterval(() => {
            createSwitcherUI();
            if (window.__waBlurMode) markRightPane();
            scanUnreadForAi();
        }, 2500);
    });
    setInterval(() => {
        createSwitcherUI();
        if (window.__waBlurMode) markRightPane();
        scanUnreadForAi();
    }, 2500);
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
                let ai_win = window.clone();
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

                        let ai_win_inner = ai_win.clone();
                        let ai_app_handle = dialog_app.clone();
                        ucm.register_script_message_handler("waai");
                        ucm.connect_script_message_received(Some("waai"), move |_, val| {
                            if let Some(js_val) = val.js_value() {
                                let text = js_val.to_string();
                                let (sender, msg) = text
                                    .split_once("|||")
                                    .map(|(s, m)| (s.to_string(), m.to_string()))
                                    .unwrap_or_else(|| ("Kontak".to_string(), text));
                                let w_eval = ai_win_inner.clone();
                                let app_mt = ai_app_handle.clone();
                                std::thread::spawn(move || {
                                    let js = match ask_9router(&sender, &msg) {
                                        Ok(reply) => format!("window.__waReceiveAiReply({}, null);", serde_json::to_string(&reply).unwrap_or_else(|_| "null".to_string())),
                                        Err(err) => format!("window.__waReceiveAiReply(null, {});", serde_json::to_string(&err).unwrap_or_else(|_| "\"Err\"".to_string())),
                                    };
                                    let _ = app_mt.run_on_main_thread(move || {
                                        let _ = w_eval.eval(&js);
                                    });
                                });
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
