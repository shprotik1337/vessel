//! Нативный YouTube signature / `n` decipher в изолированном V8.
//!
//! WEB_REMIX (единственный клиент, отдающий Premium 256к аудио залогиненному
//! аккаунту) возвращает форматы в `signatureCipher`: у `url` нет параметра
//! `sig`, а throttle-параметр `n` нужно трансформировать. Обе трансформации —
//! обфусцированный JS внутри player `base.js` (~2.5 MB, ротация каждые
//! несколько часов).
//!
//! ## Безопасность (v1.8.2+)
//! 1. Строгая проверка `jsUrl`: только `https://`, хост из белого списка
//!    (`www.youtube.com`, `music.youtube.com`, `s.ytimg.com`), путь `/s/player/...js`,
//!    без `userinfo` и с ограничением размера `base.js` до 8 МиБ.
//! 2. Исполнение JS происходит **внутри изолированного встроенного V8 (`deno_core`)**
//!    с пустым списком расширений: **нулевой доступ к ФС, сети, процессам и env**,
//!    никаких внешних `node`/`deno`/`bun`/`qjs`, никаких временных файлов в `%TEMP%`,
//!    и жёсткий аппаратный watchdog `terminate_execution()` (15 сек) против зависаний.

use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot};
use url::Url;

const LIB: &str = include_str!("solver-lib.min.js");
const CORE: &str = include_str!("solver-core.min.js");
const WEB_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:140.0) Gecko/20100101 Firefox/140.0";

const ALLOWED_JS_HOSTS: &[&str] = &["www.youtube.com", "music.youtube.com", "s.ytimg.com"];
const MAX_PLAYER_JS_BYTES: usize = 8 * 1024 * 1024;
const V8_SOLVE_TIMEOUT: Duration = Duration::from_secs(15);
const V8_HEAP_INITIAL_BYTES: usize = 8 * 1024 * 1024;
const V8_HEAP_MAX_BYTES: usize = 256 * 1024 * 1024;
const V8_HEAP_UNWIND_HEADROOM_BYTES: usize = 32 * 1024 * 1024;
const V8_THREAD_STACK_BYTES: usize = 8 * 1024 * 1024;

// ---- base.js (player JS) fetch + signatureTimestamp cache -----------------

type CachedPlayerJs = (String, u64);

static PLAYER_JS: Mutex<Option<(Instant, CachedPlayerJs)>> = Mutex::new(None);
const PLAYER_JS_TTL: Duration = Duration::from_secs(60 * 60);

/// Строго валидирует и нормализует `jsUrl`, извлечённый со страницы YouTube Music.
pub fn validate_youtube_js_url(raw: &str) -> Result<Url> {
    let trimmed = raw.trim();
    ensure!(!trimmed.is_empty(), "пустой jsUrl");

    let candidate = if trimmed.starts_with("https://") {
        trimmed.to_string()
    } else if trimmed.starts_with('/') && !trimmed.starts_with("//") {
        format!("https://www.youtube.com{trimmed}")
    } else {
        bail!("недопустимый формат jsUrl (разрешены только относительные пути /s/player/... или https://)");
    };

    let parsed = Url::parse(&candidate).context("некорректный jsUrl")?;
    ensure!(parsed.scheme() == "https", "jsUrl должен использовать HTTPS");
    ensure!(
        parsed.username().is_empty() && parsed.password().is_none(),
        "jsUrl не должен содержать учётные данные"
    );
    ensure!(parsed.port().is_none(), "jsUrl не должен содержать нестандартный порт");

    let host = parsed.host_str().context("jsUrl без хоста")?;
    ensure!(
        ALLOWED_JS_HOSTS
            .iter()
            .any(|allowed| host.eq_ignore_ascii_case(allowed)),
        "недоверенный хост jsUrl: {host}"
    );

    let path = parsed.path();
    ensure!(
        path.starts_with("/s/player/") && path.ends_with(".js") && !path.contains(".."),
        "недоверенный путь jsUrl: {path}"
    );

    Ok(parsed)
}

/// Качает YouTube player `base.js` и его `signatureTimestamp` (кэш 1 час,
/// base.js ротируется каждые несколько часов).
pub async fn player_js(
    http: &reqwest::Client,
    video_id: &str,
    cookie: Option<&str>,
) -> Result<CachedPlayerJs> {
    if let Ok(g) = PLAYER_JS.lock()
        && let Some((at, data)) = g.as_ref()
        && at.elapsed() < PLAYER_JS_TTL
    {
        return Ok(data.clone());
    }
    let data = fetch_player_js(http, video_id, cookie).await?;
    if let Ok(mut g) = PLAYER_JS.lock() {
        *g = Some((Instant::now(), data.clone()));
    }
    Ok(data)
}

async fn fetch_player_js(
    http: &reqwest::Client,
    _video_id: &str,
    cookie: Option<&str>,
) -> Result<CachedPlayerJs> {
    let mut current = url::Url::parse(super::clients::ORIGIN_YOUTUBE_MUSIC)
        .context("music.youtube.com invalid origin")?;
    let mut music_home = None;
    for _hop in 0..=4 {
        let host = current
            .host_str()
            .unwrap_or_default()
            .trim_end_matches('.')
            .to_ascii_lowercase();
        let mut req = http
            .get(current.clone())
            .header("User-Agent", WEB_UA)
            .header("Accept-Language", "en-US,en;q=0.9");
        if host != "consent.youtube.com" {
            let cookie_header = match cookie.filter(|c| !c.is_empty()) {
                Some(c) if c.contains("SOCS=") => c.to_string(),
                Some(c) => format!("{c}; SOCS=CAI"),
                None => "SOCS=CAI".to_string(),
            };
            req = req.header("Cookie", cookie_header);
        }
        let home_resp = req
            .send()
            .await
            .context("music.youtube.com fetch")?;
        if home_resp.status().is_redirection() {
            let Some(loc) = home_resp
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
            else {
                bail!("music.youtube.com redirect without Location");
            };
            let next = current
                .join(loc.trim())
                .context("music.youtube.com invalid redirect Location")?;
            let next_host = next
                .host_str()
                .unwrap_or_default()
                .trim_end_matches('.')
                .to_ascii_lowercase();
            if next.scheme() != "https"
                || (next_host != "youtube.com" && !next_host.ends_with(".youtube.com"))
            {
                bail!("music.youtube.com redirect to untrusted host");
            }
            current = next;
            continue;
        }
        let home_resp = home_resp
            .error_for_status()
            .context("music.youtube.com HTTP status")?;
        let home_bytes = crate::provider::download::read_response_bytes_capped(
            home_resp,
            MAX_PLAYER_JS_BYTES,
        )
        .await
        .context("music.youtube.com body too large or truncated")?;
        music_home = Some(String::from_utf8(home_bytes).context("music.youtube.com utf8")?);
        break;
    }
    let music_home = music_home.context("music.youtube.com too many redirects")?;

    let raw = str_between(&music_home, "\"jsUrl\":\"", "\"")
        .context("no jsUrl in music home")?
        .replace("\\/", "/");
    let js_url = validate_youtube_js_url(&raw)?;

    let js_resp = http
        .get(js_url)
        .header("User-Agent", WEB_UA)
        .send()
        .await
        .context("base.js fetch")?
        .error_for_status()
        .context("base.js HTTP status")?;
    let js_bytes = crate::provider::download::read_response_bytes_capped(
        js_resp,
        MAX_PLAYER_JS_BYTES,
    )
    .await
    .context("base.js превышает лимит 8 МиБ или повреждён")?;
    let base_js = String::from_utf8(js_bytes).context("base.js utf8")?;

    let sts = base_js
        .split("signatureTimestamp:")
        .nth(1)
        .and_then(|s| {
            s.split(|c: char| !c.is_ascii_digit())
                .find(|x| !x.is_empty())
        })
        .and_then(|s| s.parse::<u64>().ok())
        .context("no signatureTimestamp in base.js")?;
    Ok((base_js, sts))
}

fn str_between<'a>(haystack: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let i = haystack.find(start)? + start.len();
    let rest = &haystack[i..];
    let j = rest.find(end)?;
    Some(&rest[..j])
}

// ---- decipher --------------------------------------------------------------

/// Строит проигрываемый URL одного `adaptiveFormats[]` элемента.
/// Обрабатывает и `signatureCipher` (решить `sig` + `n`), и plain `url`
/// с `n`-throttle (решить только `n`).
pub async fn deciphered_url(
    http: &reqwest::Client,
    base_js: &str,
    format: &Value,
) -> Result<String> {
    let (mut url, sig, sp) = extract_cipher(format)?;
    let n = query_param(&url, "n");

    let mut requests = Vec::new();
    if let Some(n) = &n {
        requests.push(json!({ "type": "n", "challenges": [n] }));
    }
    if let Some(s) = &sig {
        requests.push(json!({ "type": "sig", "challenges": [s] }));
    }
    if requests.is_empty() {
        return Ok(url);
    }

    let responses = solve(http, base_js, &requests).await?;

    if let Some(n) = &n {
        let solved = lookup(&responses, n);
        let n_preview: String = n.chars().take(24).collect();
        let solved_preview: Option<String> =
            solved.as_ref().map(|s| s.chars().take(24).collect());
        crate::dlog!("[decipher] n: in={n_preview} out={solved_preview:?}");
        if let Some(new) = solved {
            url = replace_query_value(&url, "n", n, &new);
        } else {
            crate::dlog!("[decipher] WARNING: n-challenge solve failed! n was NOT transformed!");
        }
    }

    if let Some(s) = &sig {
        let solved = lookup(&responses, s).context("signature solve produced no result")?;
        let mut parsed = Url::parse(&url).context("decipher produced invalid stream URL")?;
        parsed.query_pairs_mut().append_pair(&sp, &solved);
        url = parsed.into();
    }
    Ok(url)
}

fn patched_core() -> String {
    CORE.replace("globalThis.location =", "globalThis.__vessel_loc =")
}

fn solver_bootstrap() -> String {
    format!(
        "const __vesselJsonStringify = JSON.stringify;\n\
         try {{ delete globalThis.Deno; }} catch (_) {{ globalThis.Deno = undefined; }}\n\
         {LIB}\nObject.assign(globalThis, lib);\n{}\n\
         globalThis.window = globalThis;\n\
         globalThis.self = globalThis;\n\
         globalThis.document = Object.create(null);\n\
         globalThis.navigator = {{ userAgent: 'Mozilla/5.0' }};\n\
         globalThis.XMLHttpRequest = {{ prototype: {{}} }};\n\
         globalThis.location = {{\n\
           hash: '', host: 'music.youtube.com', hostname: 'music.youtube.com',\n\
           href: 'https://music.youtube.com/', origin: 'https://music.youtube.com',\n\
           password: '', pathname: '/', port: '', protocol: 'https:', search: '', username: ''\n\
         }};\n",
        patched_core()
    )
}

async fn solve(_http: &reqwest::Client, base_js: &str, requests: &[Value]) -> Result<Value> {
    let payload = json!({
        "type": "player",
        "player": base_js,
        "requests": requests,
    });
    let payload_json = serde_json::to_string(&payload).context("encode solver data")?;
    let raw_json = V8SolverEngine::solve(payload_json).await?;
    serde_json::from_str(&raw_json).with_context(|| {
        let preview: String = raw_json.chars().take(160).collect();
        format!("solver output parse; got: {preview}")
    })
}

fn lookup(responses: &Value, key: &str) -> Option<String> {
    responses.as_array()?.iter().find_map(|r| {
        r.pointer("/data")?
            .as_object()?
            .get(key)
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
    })
}

fn extract_cipher(format: &Value) -> Result<(String, Option<String>, String)> {
    if let Some(sc) = format.get("signatureCipher").and_then(|v| v.as_str()) {
        let (mut s, mut url, mut sp) = (String::new(), String::new(), String::from("sig"));
        for kv in sc.split('&') {
            if let Some((k, v)) = kv.split_once('=') {
                let v = pct_decode(v);
                match k {
                    "s" => s = v,
                    "url" => url = v,
                    "sp" => sp = v,
                    _ => {}
                }
            }
        }
        if url.is_empty() {
            bail!("signatureCipher missing url");
        }
        Ok((url, Some(s), sp))
    } else if let Some(u) = format.get("url").and_then(|v| v.as_str()) {
        Ok((u.to_string(), None, "sig".into()))
    } else {
        bail!("format has neither signatureCipher nor url");
    }
}

fn query_param(url: &str, key: &str) -> Option<String> {
    url.split(['?', '&']).find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == key).then(|| pct_decode(v))
    })
}

fn replace_query_value(url: &str, key: &str, _old: &str, new: &str) -> String {
    // Заменяем ТОЛЬКО нужный параметр, не перекодируя остальные подписанные параметры
    // (sparams, sig, lsig и т.д.), при этом строго percent-кодируя новое значение.
    let encoded_new = pct_encode(new);
    let (base_and_query, fragment) = match url.split_once('#') {
        Some((before, frag)) => (before, Some(frag)),
        None => (url, None),
    };
    let Some((base, query)) = base_and_query.split_once('?') else {
        let mut out = format!("{base_and_query}?{key}={encoded_new}");
        if let Some(frag) = fragment {
            out.push('#');
            out.push_str(frag);
        }
        return out;
    };
    let mut replaced = false;
    let mut out = String::with_capacity(url.len() + encoded_new.len() + 8);
    out.push_str(base);
    out.push('?');
    for (idx, part) in query.split('&').enumerate() {
        if idx > 0 {
            out.push('&');
        }
        if !replaced && let Some((k, _)) = part.split_once('=') && k == key {
            replaced = true;
            out.push_str(key);
            out.push('=');
            out.push_str(&encoded_new);
        } else {
            out.push_str(part);
        }
    }
    if !replaced {
        if !query.is_empty() {
            out.push('&');
        }
        out.push_str(key);
        out.push('=');
        out.push_str(&encoded_new);
    }
    if let Some(frag) = fragment {
        out.push('#');
        out.push_str(frag);
    }
    out
}

fn pct_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                let hex_ok = std::str::from_utf8(&b[i + 1..i + 3])
                    .ok()
                    .and_then(|pair| u8::from_str_radix(pair, 16).ok());
                if let Some(h) = hex_ok {
                    out.push(h);
                    i += 3;
                } else {
                    out.push(b'%');
                    i += 1;
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn pct_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

// ---- Изолированный встроенный V8 движок (deno_core без расширений ОС) -------

struct SolveJob {
    payload_json: String,
    reply: oneshot::Sender<Result<String>>,
}

static V8_SOLVER_TX: OnceLock<mpsc::Sender<SolveJob>> = OnceLock::new();

pub struct V8SolverEngine;

impl V8SolverEngine {
    fn sender() -> &'static mpsc::Sender<SolveJob> {
        V8_SOLVER_TX.get_or_init(|| {
            let (tx, rx) = mpsc::channel::<SolveJob>(16);
            std::thread::Builder::new()
                .name("vessel-yt-decipher".into())
                .stack_size(V8_THREAD_STACK_BYTES)
                .spawn(move || run_v8_solver_loop(rx))
                .expect("spawn vessel-yt-decipher V8 thread");
            tx
        })
    }

    pub async fn solve(payload_json: String) -> Result<String> {
        let (reply_tx, reply_rx) = oneshot::channel();
        tokio::time::timeout(
            V8_SOLVE_TIMEOUT,
            Self::sender().send(SolveJob {
                payload_json,
                reply: reply_tx,
            }),
        )
        .await
        .context("очередь V8 decipher перегружена")?
        .map_err(|_| anyhow::anyhow!("поток V8 decipher остановлен"))?;

        tokio::time::timeout(V8_SOLVE_TIMEOUT + Duration::from_secs(2), reply_rx)
            .await
            .context("превышено время ожидания V8 decipher")?
            .context("задача V8 decipher была прервана")?
    }
}

struct HeapCallbackState {
    handle: deno_core::v8::IsolateHandle,
    headroom_granted: AtomicBool,
}

extern "C" fn near_heap_limit_callback(
    data: *mut std::ffi::c_void,
    current_heap_limit: usize,
    _initial_heap_limit: usize,
) -> usize {
    if !data.is_null() {
        // SAFETY: `data` points to a `HeapCallbackState` owned by `SandboxedV8Runtime`
        // and removed before drop.
        let state = unsafe { &*(data as *const HeapCallbackState) };
        state.handle.terminate_execution();
        // Однократное выделение unwind-headroom (защита от неограниченного роста кучи).
        if !state.headroom_granted.swap(true, Ordering::AcqRel) {
            return current_heap_limit.saturating_add(V8_HEAP_UNWIND_HEADROOM_BYTES);
        }
    }
    current_heap_limit
}

struct SandboxedV8Runtime {
    runtime: deno_core::JsRuntime,
    callback_data: *mut HeapCallbackState,
}

impl SandboxedV8Runtime {
    fn heap_limit_triggered(&self) -> bool {
        if self.callback_data.is_null() {
            return false;
        }
        // SAFETY: `callback_data` is valid for the entire lifetime of `SandboxedV8Runtime`.
        unsafe { (*self.callback_data).headroom_granted.load(Ordering::Acquire) }
    }
}

impl Drop for SandboxedV8Runtime {
    fn drop(&mut self) {
        self.runtime.v8_isolate().remove_near_heap_limit_callback(
            near_heap_limit_callback,
            V8_HEAP_MAX_BYTES,
        );
        if !self.callback_data.is_null() {
            // SAFETY: `callback_data` was created via `Box::into_raw` in `create_sandboxed_runtime`
            // and the callback has just been removed.
            unsafe {
                drop(Box::from_raw(self.callback_data));
            }
            self.callback_data = std::ptr::null_mut();
        }
    }
}

fn create_sandboxed_runtime() -> Result<SandboxedV8Runtime> {
    let create_params = deno_core::v8::CreateParams::default()
        .heap_limits(V8_HEAP_INITIAL_BYTES, V8_HEAP_MAX_BYTES);
    let mut runtime = deno_core::JsRuntime::new(deno_core::RuntimeOptions {
        create_params: Some(create_params),
        ..Default::default()
    });
    let callback_data = Box::into_raw(Box::new(HeapCallbackState {
        handle: runtime.v8_isolate().thread_safe_handle(),
        headroom_granted: AtomicBool::new(false),
    }));
    runtime.v8_isolate().add_near_heap_limit_callback(
        near_heap_limit_callback,
        callback_data as *mut std::ffi::c_void,
    );
    let mut sandboxed = SandboxedV8Runtime {
        runtime,
        callback_data,
    };
    let bootstrap = solver_bootstrap();
    sandboxed
        .runtime
        .execute_script("vessel:yt_solver_bootstrap.js", bootstrap)
        .context("инициализация V8 solver bootstrap")?;
    Ok(sandboxed)
}

fn execute_solve_in_v8(
    runtime: &mut deno_core::JsRuntime,
    payload_json: &str,
) -> (Result<String>, bool) {
    let handle = runtime.v8_isolate().thread_safe_handle();
    let watchdog_handle = handle.clone();
    let finished = Arc::new(AtomicBool::new(false));
    let terminated = Arc::new(AtomicBool::new(false));
    let finished_w = Arc::clone(&finished);
    let terminated_w = Arc::clone(&terminated);
    let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();

    // Watchdog принудительно обрывает бесконечные циклы в недоверенном base.js,
    // не трогая последующие вызовы благодаря флагу `finished`.
    std::thread::spawn(move || {
        if done_rx.recv_timeout(V8_SOLVE_TIMEOUT).is_err() && !finished_w.load(Ordering::Acquire) {
            terminated_w.store(true, Ordering::Release);
            watchdog_handle.terminate_execution();
        }
    });

    let script = format!("__vesselJsonStringify(jsc({payload_json}).responses)");
    let eval_res = runtime.execute_script("vessel:yt_solve_job.js", script);
    finished.store(true, Ordering::Release);
    let _ = done_tx.send(());

    let was_terminated = terminated.load(Ordering::Acquire);
    if was_terminated {
        handle.cancel_terminate_execution();
    }

    let result = (|| {
        let global_val = eval_res.context("выполнение jsc() в V8")?;
        let scope = &mut runtime.handle_scope();
        let local_val = deno_core::v8::Local::new(scope, global_val);
        let str_val = local_val
            .to_string(scope)
            .context("результат V8 solver не приводится к строке")?;
        Ok(str_val.to_rust_string_lossy(scope))
    })();

    (result, was_terminated)
}

fn run_v8_solver_loop(mut rx: mpsc::Receiver<SolveJob>) {
    let mut runtime_opt: Option<SandboxedV8Runtime> = None;

    while let Some(job) = rx.blocking_recv() {
        if runtime_opt.is_none() {
            match create_sandboxed_runtime() {
                Ok(rt) => runtime_opt = Some(rt),
                Err(e) => {
                    let _ = job.reply.send(Err(e));
                    continue;
                }
            }
        }

        let rt = runtime_opt.as_mut().unwrap();
        let (res, was_terminated) = execute_solve_in_v8(&mut rt.runtime, &job.payload_json);
        let needs_recreate = was_terminated || rt.heap_limit_triggered() || res.is_err();
        if needs_recreate {
            // После ошибки, watchdog terminate_execution или срабатывания heap limit
            // всегда пересоздаём чистый изолят на следующий запрос.
            runtime_opt = None;
        }
        let _ = job.reply.send(res);
    }
}

// ---- тесты ----------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pct_roundtrip_and_url() {
        assert_eq!(pct_decode("a%3Db%2Fc"), "a=b/c");
        assert_eq!(pct_encode("a=b/c+d"), "a%3Db%2Fc%2Bd");
        let _ = url::Url::parse("https://music.youtube.com/").unwrap();
        let _ = super::super::clients::clients_http();
    }

    #[test]
    fn validate_js_url_blocks_ssrf_and_authority_confusion() {
        assert!(validate_youtube_js_url("/s/player/1f8742dc/player_ias.vflset/en_US/base.js").is_ok());
        assert!(validate_youtube_js_url(
            "https://www.youtube.com/s/player/1f8742dc/player_ias.vflset/en_US/base.js"
        )
        .is_ok());

        // Запрещены http://, чужие домены, @attacker (userinfo confusion), //protocol-relative и ..
        assert!(validate_youtube_js_url("http://www.youtube.com/s/player/abc/base.js").is_err());
        assert!(validate_youtube_js_url("https://evil.example/s/player/abc/base.js").is_err());
        assert!(validate_youtube_js_url("@evil.example/s/player/abc/base.js").is_err());
        assert!(validate_youtube_js_url("//evil.example/s/player/abc/base.js").is_err());
        assert!(validate_youtube_js_url("/s/player/../watch.js").is_err());
    }

    #[test]
    fn v8_sandbox_has_no_os_or_network_globals_and_bootstraps_solver() {
        let mut rt = create_sandboxed_runtime().expect("bootstrap V8 solver");
        let check = rt
            .runtime
            .execute_script(
                "test:sandbox_check.js",
                "JSON.stringify({\
                    hasJsc: typeof jsc === 'function',\
                    hasDeno: typeof Deno !== 'undefined',\
                    hasProcess: typeof process !== 'undefined',\
                    hasRequire: typeof require !== 'undefined',\
                    hasFetch: typeof fetch !== 'undefined'\
                })",
            )
            .expect("eval check");
        let scope = &mut rt.runtime.handle_scope();
        let local = deno_core::v8::Local::new(scope, check);
        let s = local.to_string(scope).unwrap().to_rust_string_lossy(scope);
        let v: Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["hasJsc"], Value::Bool(true));
        assert_eq!(v["hasDeno"], Value::Bool(false));
        assert_eq!(v["hasProcess"], Value::Bool(false));
        assert_eq!(v["hasRequire"], Value::Bool(false));
        assert_eq!(v["hasFetch"], Value::Bool(false));
    }

    #[test]
    fn extract_signature_cipher() {
        let f = json!({
            "signatureCipher": "s=SCRAMBLED&sp=sig&url=https%3A%2F%2Fr1.googlevideo.com%2Fvideoplayback%3Fn%3DTOKEN"
        });
        let (url, sig, sp) = extract_cipher(&f).unwrap();
        assert_eq!(sig.as_deref(), Some("SCRAMBLED"));
        assert_eq!(sp, "sig");
        assert_eq!(url, "https://r1.googlevideo.com/videoplayback?n=TOKEN");
        assert_eq!(query_param(&url, "n").as_deref(), Some("TOKEN"));
    }

    #[test]
    fn replace_n_and_lookup() {
        let url = "https://r1.googlevideo.com/videoplayback?n=OLD&mime=audio%2Fmp4&sparams=expire%2Cei%2Cip&sig=ABC%3D%3D";
        assert_eq!(
            replace_query_value(url, "n", "OLD", "NEW"),
            "https://r1.googlevideo.com/videoplayback?n=NEW&mime=audio%2Fmp4&sparams=expire%2Cei%2Cip&sig=ABC%3D%3D"
        );
        assert_eq!(
            replace_query_value(url, "n", "OLD", "A&evil=1#x"),
            "https://r1.googlevideo.com/videoplayback?n=A%26evil%3D1%23x&mime=audio%2Fmp4&sparams=expire%2Cei%2Cip&sig=ABC%3D%3D"
        );
        let responses = json!([
            { "type": "result", "data": { "OLD": "NEW" } },
            { "type": "result", "data": { "SCRAMBLED": "UNSCRAMBLED" } }
        ]);
        assert_eq!(lookup(&responses, "OLD").as_deref(), Some("NEW"));
        assert_eq!(lookup(&responses, "MISSING"), None);
    }
}
