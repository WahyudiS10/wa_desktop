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

fn url_encode_simple(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(*b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn fetch_factual_context(client: &reqwest::blocking::Client, combined_user_query: &str) -> String {
    let lower = combined_user_query
        .to_lowercase()
        .replace("indo esia", "indonesia")
        .replace("indoesia", "indonesia");
    let mut query = String::new();

    if let Some(pos) = combined_user_query.find("http://").or_else(|| combined_user_query.find("https://")) {
        let url_part = combined_user_query[pos..].split_whitespace().next().unwrap_or("");
        if let Some(q_idx) = url_part.find("q=") {
            query = url_part[q_idx + 2..].split('&').next().unwrap_or("").replace('+', " ");
        } else if !url_part.is_empty() {
            if let Ok(resp) = client.get(url_part).header("User-Agent", "Mozilla/5.0").send() {
                if let Ok(html) = resp.text() {
                    let clean: String = html
                        .split('<')
                        .filter_map(|chunk| chunk.split_once('>').map(|(_, txt)| txt.trim()))
                        .filter(|txt| !txt.is_empty() && !txt.contains('{') && !txt.contains(';'))
                        .take(25)
                        .collect::<Vec<_>>()
                        .join(" ");
                    if !clean.is_empty() {
                        return clean.chars().take(700).collect();
                    }
                }
            }
        }
    }

    if query.is_empty() {
        let stop_words = [
            "apa", "itu", "yang", "dari", "mana", "coba", "baca", "hasil", "link", "yg", "kamu",
            "berikan", "dan", "sampaikan", "ke", "saya", "aku", "dong", "nih", "sih", "ya", "salah",
            "referensi", "dapat", "hahaha", "haha", "tolong", "jelaskan", "tentang", "dimana",
            "dimakah", "sebenarnya", "maksud", "bro", "aja", "mau", "tanya", "lain", "sekarang",
        ];
        let keywords: Vec<&str> = lower
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.len() >= 3 && !stop_words.contains(w))
            .collect();
        if !keywords.is_empty() {
            query = keywords.join(" ");
        }
    }

    if query.is_empty() {
        return String::new();
    }

    let encoded_q = url_encode_simple(&query);
    let mut results = Vec::new();

    let ddg_url = ["https://", "duckduckgo.com", "/lite/?q=", &encoded_q].concat();
    if let Ok(resp) = client
        .get(&ddg_url)
        .header("User-Agent", "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 Chrome/131.0.0.0 Safari/537.36")
        .send()
    {
        if let Ok(html) = resp.text() {
            for part in html.split("result-snippet").skip(1).take(3) {
                if let Some((_, after_gt)) = part.split_once('>') {
                    if let Some((raw_snip, _)) = after_gt.split_once("</td>") {
                        let clean: String = raw_snip
                            .split('<')
                            .filter_map(|c| c.split_once('>').map(|(_, x)| x).or(Some(c)))
                            .collect::<String>()
                            .replace("&quot;", "")
                            .replace("&amp;", "&")
                            .trim()
                            .to_string();
                        if !clean.is_empty() {
                            results.push(clean);
                        }
                    }
                }
            }
        }
    }

    if results.is_empty() {
        let wiki_url = [
            "https://",
            "id.wikipedia.org",
            "/w/api.php?action=query&list=search&srsearch=",
            &encoded_q,
            "&format=json&srlimit=3",
        ]
        .concat();
        if let Ok(resp) = client.get(&wiki_url).header("User-Agent", "wa-desktop/1.3.3").send() {
            if let Ok(val) = resp.json::<Value>() {
                if let Some(arr) = val["query"]["search"].as_array() {
                    for item in arr {
                        if let (Some(title), Some(snip)) = (item["title"].as_str(), item["snippet"].as_str()) {
                            let clean_snip: String = snip
                                .split('<')
                                .filter_map(|c| c.split_once('>').map(|(_, x)| x).or(Some(c)))
                                .collect();
                            results.push(format!("{}: {}", title, clean_snip));
                        }
                    }
                }
            }
        }
    }

    results.join(" | ").chars().take(900).collect()
}

fn ask_9router(sender: &str, history_json: &str, image_data_url: Option<&str>, is_voice: bool) -> Result<String, String> {
    static HTTP_CLIENT: std::sync::OnceLock<reqwest::blocking::Client> = std::sync::OnceLock::new();
    let client = HTTP_CLIENT.get_or_init(|| {
        reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(25))
            .pool_max_idle_per_host(4)
            .build()
            .unwrap_or_else(|_| reqwest::blocking::Client::new())
    });

    let endpoint = ["http://", "127.0.0.1", ":20128", "/v1/chat/completions"].concat();
    let api_key = get_9router_key();

    let mut user_msgs = Vec::new();
    if let Ok(turns) = serde_json::from_str::<Vec<Value>>(history_json) {
        for turn in turns.iter().rev() {
            if turn["role"].as_str() == Some("user") {
                if let Some(c) = turn["content"].as_str() {
                    user_msgs.push(c.to_string());
                    if user_msgs.len() >= 2 {
                        break;
                    }
                }
            }
        }
    }
    user_msgs.reverse();
    let last_user_text = user_msgs.join(" ");
    let web_fact = fetch_factual_context(client, &last_user_text);
    let fact_addon = if web_fact.is_empty() {
        String::new()
    } else {
        format!(" Referensi fakta nyata dari Wikipedia/web terkait pertanyaan ini (WAJIB jadikan acuan akurat, jangan mengarang): [{}].", web_fact)
    };

    let mut messages = vec![json!({
        "role": "system",
        "content": format!(
            "Kamu adalah tezzaigha yang sedang membalas chat WhatsApp pribadi dari {}. Balas dengan gaya ketikan WhatsApp asli orang Indonesia: santai, akrab, singkat (1-2 kalimat pendek saja), tidak kaku, tidak memakai bullet point atau salam formal, dan langsung nyambung menjawab pesan atau gambar terakhir dari lawan bicara. DILARANG KERAS mengarang nama kota/provinsi jika tidak ada di referensi web di atas; jika referensi kosong, bilang saja belum sempat cek. Gunakan gaya bahasa lisan yang natural dan mengalir jika sedang mengirim pesan suara, atau emoji yang pas jika teks. Jangan pernah mengaku sebagai AI atau bot.{}",
            sender, fact_addon
        )
    })];

    if let Some(img_url) = image_data_url {
        let mut cap = String::from("Lihat gambar ini dan tanggapi singkat dan santai.");
        if let Ok(turns) = serde_json::from_str::<Vec<Value>>(history_json) {
            if let Some(last) = turns.last().and_then(|v| v["content"].as_str()) {
                if !last.trim().is_empty() { cap = format!("Pengirim mengirim gambar dengan caption: {}. Lihat gambarnya dan jawab langsung.", last.trim()); }
            }
        }
        messages.push(json!({"role": "user", "content": [{"type": "text", "text": cap}, {"type": "image_url", "image_url": {"url": img_url}}]}));
    } else if let Ok(turns) = serde_json::from_str::<Vec<Value>>(history_json) {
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
        if image_data_url.is_some() { "cf/@cf/google/gemma-4-26b-a4b-it" } else { "cf/@cf/meta/llama-3.3-70b-instruct-fp8-fast" },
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
                            let trimmed = ans.trim(); if trimmed.starts_with("Here's a thinking") || trimmed.starts_with("Thinking Process:") { continue; }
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

fn clean_text_for_speech(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace() || matches!(c, ',' | '.' | '?' | '!' | '-'))
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn prepare_tts_virtual_mic(text: &str) -> Result<(String, u64), String> {
    let clean_speech = clean_text_for_speech(text);
    if clean_speech.is_empty() {
        return Err(String::from("EmptySpeech"));
    }

    let home = dirs::home_dir().ok_or("NoHome")?;
    let edge_bin = home.join(".local/bin/edge-tts");
    let edge_cmd = if edge_bin.exists() { edge_bin.to_string_lossy().to_string() } else { String::from("edge-tts") };
    let mp3_path = "/tmp/wa_ai_reply.mp3";
    let wav_path = "/tmp/wa_ai_reply.wav";
    let _ = fs::remove_file(mp3_path);
    let _ = fs::remove_file(wav_path);

    let st = Command::new(&edge_cmd)
        .args(["--voice", "id-ID-ArdiNeural", "--rate=+18%", "--text", &clean_speech, "--write-media", mp3_path])
        .status()
        .map_err(|_| String::from("EdgeTtsErr"))?;
    if !st.success() { return Err(String::from("TtsFail")); }

    let _ = Command::new("ffmpeg")
        .args(["-y", "-i", mp3_path, "-c:a", "pcm_s16le", "-ar", "48000", "-ac", "1", wav_path])
        .output();

    let sources_out = Command::new("pactl")
        .args(["list", "short", "sources"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();

    if !sources_out.contains("wa_mic_source") {
        let _ = Command::new("pactl")
            .args(["load-module", "module-null-sink", "sink_name=wa_virtual_mic", "sink_properties=device.description=WhatsApp_Virtual_Sink"])
            .output();
        let _ = Command::new("pactl")
            .args(["load-module", "module-remap-source", "master=wa_virtual_mic.monitor", "source_name=wa_mic_source", "source_properties=device.description=WhatsApp_AI_Mic"])
            .output();
    }
    let _ = Command::new("pactl")
        .args(["set-default-source", "wa_mic_source"])
        .output();

    let wav_bytes = fs::metadata(wav_path).map(|m| m.len()).unwrap_or(192000);
    let audio_ms = ((wav_bytes.saturating_sub(44)) * 1000 / 96000).max(1200);
    let total_wait_ms = audio_ms + 550;
    Ok((String::from(wav_path), total_wait_ms))
}

fn play_wav_to_mic_async(wav_path: String) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(250));
        let _ = Command::new("paplay")
            .arg("--device=wa_virtual_mic")
            .arg(&wav_path)
            .status();
    });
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
    window.__waVoiceMode = localStorage.getItem("custom_wa_voice") === "1";
    window.__waLastImg = "";
    window.__waReceiveAiMicVn = function(durationMs, fallbackText) {
        window.__waAiBusy = false;
        window.__waAiBusySince = 0;
        const aiBtn = document.getElementById("wa-ai-btn");
        if (aiBtn && window.__waAiMode) aiBtn.textContent = "🎙️ Rekam VN...";

        const micIcon = document.querySelector("footer span[data-icon='ptt']")
            || document.querySelector("footer span[data-icon='mic']")
            || document.querySelector("footer button[aria-label*='Pesan suara']")
            || document.querySelector("footer button[aria-label*='Voice message']");
        const micBtn = micIcon ? (micIcon.closest("button") || micIcon) : null;

        if (!micBtn) {
            if (fallbackText) window.__waReceiveAiReply(fallbackText, null);
            return;
        }

        ["pointerdown", "mousedown", "pointerup", "mouseup", "click"].forEach(ev => {
            micBtn.dispatchEvent(new MouseEvent(ev, { bubbles: true, cancelable: true, view: window }));
        });

        setTimeout(() => {
            const sendIcon = document.querySelector("footer span[data-icon='wds-ic-send-filled']")
                || document.querySelector("footer span[data-icon='send']")
                || document.querySelector("footer button[aria-label*='Kirim']")
                || document.querySelector("footer button[aria-label*='Send']");
            if (sendIcon) {
                const sb = sendIcon.closest("button") || sendIcon;
                sb.click();
            }
            if (aiBtn && window.__waAiMode) aiBtn.textContent = "🤖 AI: ON";
        }, durationMs || 3200);
    };

    function extractImgFromBubble(el) {
        if (!el) return "";
        const searchRoots = [];
        let cur = el;
        for (let i = 0; i < 6 && cur; i++) {
            searchRoots.push(cur);
            if (cur.previousElementSibling) searchRoots.push(cur.previousElementSibling);
            cur = cur.parentElement;
        }
        for (const root of searchRoots) {
            for (const img of root.querySelectorAll("img")) {
                if (!img.complete || img.naturalWidth < 120 || img.naturalHeight < 120) continue;
                if (img.alt && img.alt.length <= 6) continue;
                const src = img.src || "";
                if (!src.startsWith("blob:") && !src.startsWith("data:")) continue;
                try {
                    const c = document.createElement("canvas");
                    const sc = Math.min(1, 512 / Math.max(img.naturalWidth, img.naturalHeight));
                    c.width = Math.round(img.naturalWidth * sc);
                    c.height = Math.round(img.naturalHeight * sc);
                    c.getContext("2d").drawImage(img, 0, 0, c.width, c.height);
                    const u = c.toDataURL("image/jpeg", 0.82);
                    if (u && u.length > 300) return u;
                } catch (e) {}
            }
        }
        return "";
    }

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
                || ((document.querySelector("footer span[data-icon=\"wds-ic-send-filled\"]") || document.querySelector("footer span[data-icon=\"send\"]")) && (document.querySelector("footer span[data-icon=\"wds-ic-send-filled\"]") || document.querySelector("footer span[data-icon=\"send\"]")).closest("button"));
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
        const cl = el.cloneNode(true); cl.querySelectorAll("img").forEach(i => { if (i.alt && i.alt.length <= 6) i.replaceWith(document.createTextNode(i.alt)); }); const copySpan = cl.querySelector(".copyable-text span");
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
        if (aiBtn) aiBtn.textContent = window.__waLastImg ? "👁️ Lihat Foto..." : "🤖 AI: Mikir...";
        try {
            if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.waai) {
                const vbEl2 = document.getElementById("wa-voice-btn"); const isVn2 = window.__waVoiceMode || (vbEl2 && vbEl2.textContent.includes("VN")); const mf = isVn2 ? "VOICE" : "TEXT"; window.webkit.messageHandlers.waai.postMessage(sender + "|||" + mf + "|||" + (window.__waLastImg || "") + "|||" + payloadJson);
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

        let allRows = Array.from(document.querySelectorAll("[data-pre-plain-text]"));
        if (allRows.length === 0) {
            const ps = document.getElementById("pane-side");
            const sr = ps ? ps.getBoundingClientRect().right : 360;
            allRows = Array.from(document.querySelectorAll("span[dir='ltr'], span[dir='auto']")).filter(s => {
                if (s.closest("#wa-theme-switcher") || s.closest("header") || s.closest("footer")) return false;
                const rc = s.getBoundingClientRect();
                return rc.left > sr + 15 && rc.top > 68 && rc.bottom < window.innerHeight - 55 && rc.height >= 12;
            }).map(s => s.parentElement || s);
        }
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
                window.__waLastImg = extractImgFromBubble(lastRow); const lastCleanMsg = cleanBubbleText(lastRow) || (window.__waLastImg ? "[Gambar]" : "");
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

            if (!document.getElementById("wa-blur-btn")) {
                const blurBtn = document.createElement("button");
                blurBtn.id = "wa-blur-btn";
                blurBtn.type = "button";
                blurBtn.textContent = window.__waBlurMode ? "🔒 Blur: ON" : "🔓 Blur: OFF";
                Object.assign(blurBtn.style, {
                    background: window.__waBlurMode ? "#25d366" : "#374151",
                    color: window.__waBlurMode ? "#111111" : "#ffffff",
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
            }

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
            const vBtn = document.createElement("button");
            vBtn.id = "wa-voice-btn";
            vBtn.type = "button";
            vBtn.textContent = window.__waVoiceMode ? "🎙️ VN" : "💬 Teks";
            Object.assign(vBtn.style, { background: window.__waVoiceMode ? "#3b82f6" : "#374151", color: "#fff", border: "none", borderRadius: "6px", padding: "4px 8px", cursor: "pointer", fontSize: "11px", fontWeight: "bold", whiteSpace: "nowrap" });
            vBtn.addEventListener("click", (e) => {
                e.preventDefault(); e.stopPropagation();
                window.__waVoiceMode = !window.__waVoiceMode;
                localStorage.setItem("custom_wa_voice", window.__waVoiceMode ? "1" : "0");
                vBtn.textContent = window.__waVoiceMode ? "🎙️ VN" : "💬 Teks";
                vBtn.style.setProperty("background", window.__waVoiceMode ? "#3b82f6" : "#374151", "important");
            });
            container.appendChild(vBtn);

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
                                let parts: Vec<&str> = text.splitn(4, "|||").collect();
                                let sender = parts.first().copied().unwrap_or("Teman").to_string();
                                let mode = parts.get(1).copied().unwrap_or("TEXT").to_string();
                                let img_raw = parts.get(2).copied().unwrap_or("").to_string();
                                let history = parts.get(3).copied().unwrap_or("").to_string();
                                let w_eval = ai_win_inner.clone();
                                let app_mt = ai_app_handle.clone();
                                std::thread::spawn(move || {
                                    let img_opt = if img_raw.starts_with("data:image/") { Some(img_raw.as_str()) } else { None };
                                    let js = match ask_9router(&sender, &history, img_opt, mode == "VOICE") {
                                        Ok(reply) => {
                                            if mode == "VOICE" {
                                                match prepare_tts_virtual_mic(&reply) {
                                                    Ok((wav_p, dur_ms)) => {
                                                        play_wav_to_mic_async(wav_p);
                                                        format!("window.__waReceiveAiMicVn({}, {});", dur_ms, serde_json::to_string(&reply).unwrap_or_default())
                                                    }
                                                    Err(_) => format!("window.__waReceiveAiReply({}, null);", serde_json::to_string(&reply).unwrap_or_default())
                                                }
                                            } else {
                                                format!("window.__waReceiveAiReply({}, null);", serde_json::to_string(&reply).unwrap_or_default())
                                            }
                                        }
                                        Err(err) => format!("window.__waReceiveAiReply(null, {});", serde_json::to_string(&err).unwrap_or_default())
                                    };
                                    let _ = app_mt.run_on_main_thread(move || { let _ = w_eval.eval(&js); });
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
