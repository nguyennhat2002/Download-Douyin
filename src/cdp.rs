use serde::Deserialize;
use serde_json::{Value, json};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::Duration;
use tungstenite::{Message, WebSocket, connect};

pub const CDP_PORT: u16 = 9333;

const PAGE_DATA_SCRIPT: &str = r#"(() => {
  const meta = selector => document.querySelector(selector)?.content?.trim() || '';
  const httpUrl = value => {
    if (typeof value !== 'string' || !value.trim()) return '';
    try {
      const url = new URL(value, location.href);
      return ['http:', 'https:'].includes(url.protocol) ? url.href : '';
    } catch (_) {
      return '';
    }
  };
  const sourceUrls = value => {
    if (typeof value === 'string') return [value];
    if (Array.isArray(value)) return value.flatMap(sourceUrls);
    if (!value || typeof value !== 'object') return [];
    return [value.src, value.url, value.main_url, value.MainUrl].filter(Boolean).concat(sourceUrls(
      value.url_list || value.urlList || value.UrlList || []
    ));
  };
  const getAwemeInfo = video => {
    try {
      const currentInfo = JSON.parse(video.closest('[data-aweme-info]')?.getAttribute('data-aweme-info') || 'null');
      if (currentInfo?.video) return currentInfo;
    } catch (_) {}
    let node = video;
    let propsKey = '';
    while (node && !['BODY', 'HTML'].includes(node.tagName)) {
      if (!propsKey) {
        const fiberKey = Object.keys(node).find(key => key.startsWith('__reactFiber'));
        if (fiberKey) propsKey = '__reactProps' + fiberKey.slice('__reactFiber'.length);
      }
      const seen = new WeakSet();
      const find = (value, depth = 0) => {
        if (!value || typeof value !== 'object' || depth > 8 || seen.has(value)) return null;
        seen.add(value);
        if (value.props?.awemeInfo?.video) return value.props.awemeInfo;
        for (const child of [value.children, value.props?.children]) {
          const result = find(child, depth + 1);
          if (result) return result;
        }
        if (Array.isArray(value)) {
          for (const child of value) {
            const result = find(child, depth + 1);
            if (result) return result;
          }
        }
        return null;
      };
      const awemeInfo = find(node[propsKey]?.children);
      if (awemeInfo) return awemeInfo;
      node = node.parentElement;
    }
    return null;
  };
  const urlMatch = location.pathname.match(/\/video\/(\d+)/) || location.search.match(/[?&]modal_id=(\d+)/);
  const targetId = urlMatch ? urlMatch[1] : '';
  if (!targetId && /(?:^|\.)v\.douyin\.com$/i.test(location.hostname)) {
    return { title: '', mediaUrl: '', audioUrl: '', userAgent: navigator.userAgent };
  }
  const infoId = info => String(info?.awemeId || info?.aweme_id || '');
  const matchesTarget = info => !targetId || !infoId(info) || infoId(info) === targetId;

  const videos = Array.from(document.querySelectorAll('video'));
  let domAwemeInfo = null;
  let matchedPlayer = null;
  for (const video of videos) {
    const info = getAwemeInfo(video);
    if (info && matchesTarget(info)) {
      domAwemeInfo = info;
      matchedPlayer = video;
      break;
    }
  }

  let hydratedAwemeInfo = null;
  try {
    const hydratedText = document.getElementById('__UNIVERSAL_DATA_FOR_REHYDRATION__')?.textContent;
    const hydratedData = hydratedText ? JSON.parse(hydratedText) : null;
    const candidate = hydratedData?.__DEFAULT_SCOPE__?.['webapp.video-detail']?.itemInfo?.itemStruct || null;
    if (candidate && matchesTarget(candidate)) hydratedAwemeInfo = candidate;
  } catch (_) {}

  const awemeInfo = hydratedAwemeInfo || domAwemeInfo;
  if (targetId && !awemeInfo) {
    return { title: '', mediaUrl: '', audioUrl: '', userAgent: navigator.userAgent };
  }
  const awemeVideo = awemeInfo?.video || {};
  const candidates = [];
  const resolution = value => {
    const match = String(value || '').match(/(\d{3,4})/);
    return match ? Number(match[1]) : 0;
  };
  const addCandidate = (source, quality, bitRate, audioSource) => {
    const audioUrl = sourceUrls(audioSource).map(httpUrl).find(Boolean) || '';
    for (const rawUrl of sourceUrls(source)) {
      const mediaUrl = httpUrl(rawUrl);
      if (mediaUrl) candidates.push({ mediaUrl, audioUrl, height: resolution(quality), bitRate: Number(bitRate) || 0 });
    }
  };

  const bitRates = awemeVideo.bitRateList || awemeVideo.bit_rate || [];
  const audioRates = awemeVideo.bitRateAudioList || awemeVideo.bit_rate_audio || [];
  for (const item of bitRates) {
    const audioId = item.audioFileId || item.audio_file_id;
    const audio = audioRates.find(rate => (rate.fileId || rate.file_id) === audioId);
    const audioAddress = audio?.urlList || audio?.url_list || audio?.main_url;
    const quality = item.gearName || item.gear_name || item.definition || item.height || item.video_meta?.definition;
    const bitRate = item.bitRate || item.bit_rate;
    addCandidate(item.playAddr || item.play_addr, quality, bitRate, audioAddress);
    addCandidate(item.playApi || item.play_api, quality, bitRate, audioAddress);
  }
  const dynamic = awemeVideo.videoModel?.dynamicVideo || awemeVideo.video_model?.dynamic_video;
  const dynamicAudio = dynamic?.dynamic_audio_list || [];
  for (const item of dynamic?.dynamic_video_list || []) {
    addCandidate(item.main_url, item.definition || item.video_meta?.definition || item.video_meta?.height,
      item.bit_rate || item.bitrate, dynamicAudio[0]?.main_url);
  }
  addCandidate(awemeVideo.playAddr || awemeVideo.play_addr, awemeVideo.height, awemeVideo.bitRate || awemeVideo.bit_rate);
  addCandidate(awemeVideo.playApi || awemeVideo.play_api, awemeVideo.height, awemeVideo.bitRate || awemeVideo.bit_rate);
  candidates.sort((left, right) => right.height - left.height || right.bitRate - left.bitRate);

  const domMediaUrls = (!targetId && matchedPlayer)
    ? [
        matchedPlayer.currentSrc,
        matchedPlayer.src,
        ...Array.from(matchedPlayer.querySelectorAll('source'), source => source.src)
      ].map(httpUrl).filter(Boolean)
    : [];
  const mediaCandidates = [];
  const seenMediaUrls = new Set();
  for (const candidate of candidates.concat(domMediaUrls.map(mediaUrl => ({ mediaUrl, audioUrl: '' })))) {
    if (seenMediaUrls.has(candidate.mediaUrl)) continue;
    seenMediaUrls.add(candidate.mediaUrl);
    mediaCandidates.push({ mediaUrl: candidate.mediaUrl, audioUrl: candidate.audioUrl || '' });
  }
  const best = mediaCandidates[0];
  return {
    title: String(awemeInfo?.desc || '').trim() || meta('meta[property="og:title"]') || document.title || '',
    mediaUrl: best?.mediaUrl || '',
    audioUrl: best?.audioUrl || '',
    userAgent: navigator.userAgent
  };
})()"#;

#[derive(Debug, Deserialize)]
pub struct CdpCookie {
    pub domain: String,
    pub path: String,
    pub secure: bool,
    #[serde(rename = "httpOnly", default)]
    pub http_only: bool,
    #[serde(default)]
    pub expires: f64,
    pub name: String,
    pub value: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractedPageData {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub media_url: String,
    #[serde(default)]
    pub audio_url: String,
    #[serde(default)]
    pub user_agent: String,
}

pub struct TempCookieFile {
    pub path: PathBuf,
}

impl Drop for TempCookieFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

pub struct CdpBrowserGuard {
    child: Option<Child>,
}

impl Drop for CdpBrowserGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

struct CdpClient {
    ws: WebSocket<tungstenite::stream::MaybeTlsStream<TcpStream>>,
    next_id: u64,
}

impl CdpClient {
    fn connect(ws_url: &str) -> Result<Self, String> {
        let (ws, _) =
            connect(ws_url).map_err(|e| format!("Không kết nối được CDP WebSocket: {e}"))?;
        Ok(Self { ws, next_id: 1 })
    }

    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.next_id;
        self.next_id += 1;

        let payload = json!({
            "id": id,
            "method": method,
            "params": params,
        });
        self.ws
            .send(Message::Text(payload.to_string().into()))
            .map_err(|e| format!("Lỗi gửi lệnh CDP {method}: {e}"))?;

        loop {
            let msg = self
                .ws
                .read()
                .map_err(|e| format!("Lỗi đọc phản hồi CDP {method}: {e}"))?;
            let Message::Text(text) = msg else {
                continue;
            };
            let val: Value =
                serde_json::from_str(&text).map_err(|e| format!("Lỗi parse JSON CDP: {e}"))?;
            if val.get("id").and_then(Value::as_u64) != Some(id) {
                continue;
            }
            if let Some(err) = val.get("error") {
                return Err(format!("CDP {method} trả về lỗi: {err}"));
            }
            return Ok(val.get("result").cloned().unwrap_or(Value::Null));
        }
    }
}

pub fn ensure_cdp_browser(
    browser_exe: &Path,
    profile_dir: &Path,
) -> Result<CdpBrowserGuard, String> {
    if fetch_browser_ws_url().is_ok() {
        return Ok(CdpBrowserGuard { child: None });
    }

    fs::create_dir_all(profile_dir)
        .map_err(|e| format!("Không tạo được thư mục profile CDP: {e}"))?;

    let mut cmd = Command::new(browser_exe);
    cmd.arg("--headless=new")
        .arg(format!("--user-data-dir={}", profile_dir.display()))
        .arg(format!("--remote-debugging-port={CDP_PORT}"))
        .arg("--no-first-run")
        .arg("--disable-gpu")
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Không khởi động được trình duyệt chạy nền: {e}"))?;

    for _ in 0..30 {
        if fetch_browser_ws_url().is_ok() {
            return Ok(CdpBrowserGuard { child: Some(child) });
        }
        if let Ok(Some(status)) = child.try_wait() {
            return Err(format!(
                "Trình duyệt chạy nền thoát sớm (mã {status}). Hãy đóng cửa sổ trình duyệt đang dùng profile này rồi thử lại."
            ));
        }
        thread::sleep(Duration::from_millis(200));
    }

    let _ = child.kill();
    let _ = child.wait();
    Err("Hết thời gian chờ trình duyệt CDP khởi động.".to_owned())
}

fn fetch_browser_ws_url() -> Result<String, String> {
    let url = format!("http://127.0.0.1:{CDP_PORT}/json/version");
    let mut resp = ureq::get(&url)
        .call()
        .map_err(|e| format!("CDP chưa sẵn sàng: {e}"))?;
    let text = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("Không đọc được /json/version: {e}"))?;
    let json: Value =
        serde_json::from_str(&text).map_err(|e| format!("Lỗi parse JSON /json/version: {e}"))?;
    json.get("webSocketDebuggerUrl")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| "Thiếu webSocketDebuggerUrl trong /json/version".to_owned())
}

pub fn export_douyin_cookies_via_cdp() -> Result<Option<TempCookieFile>, String> {
    let ws_url = fetch_browser_ws_url()?;
    let mut client = CdpClient::connect(&ws_url)?;
    let result = client.call("Storage.getCookies", json!({}))?;
    let cookies_val = result
        .get("cookies")
        .cloned()
        .unwrap_or_else(|| Value::Array(Vec::new()));
    let cookies: Vec<CdpCookie> = serde_json::from_value(cookies_val)
        .map_err(|e| format!("Không đọc được danh sách cookies CDP: {e}"))?;

    let douyin_cookies: Vec<&CdpCookie> = cookies
        .iter()
        .filter(|c| is_relevant_douyin_domain(&c.domain))
        .collect();

    if douyin_cookies.is_empty() {
        return Ok(None);
    }

    let mut content = String::from("# Netscape HTTP Cookie File\n");
    for cookie in douyin_cookies {
        content.push_str(&netscape_cookie_line(cookie));
        content.push('\n');
    }

    let file_path = env_temp_cookie_path();
    fs::write(&file_path, content).map_err(|e| format!("Không ghi được file cookies tạm: {e}"))?;

    Ok(Some(TempCookieFile { path: file_path }))
}

pub fn extract_douyin_page_via_cdp(
    page_url: &str,
    cancel_flag: &AtomicBool,
) -> Result<ExtractedPageData, String> {
    let browser_ws_url = fetch_browser_ws_url()?;
    let mut browser_client = CdpClient::connect(&browser_ws_url)?;
    let target = browser_client.call("Target.createTarget", json!({ "url": page_url }))?;
    let target_id = target
        .get("targetId")
        .and_then(Value::as_str)
        .ok_or_else(|| "CDP không trả về targetId".to_owned())?
        .to_owned();

    let result = (|| {
        let page_ws_url = format!("ws://127.0.0.1:{CDP_PORT}/devtools/page/{target_id}");
        let mut page_client = CdpClient::connect(&page_ws_url)?;

        for _ in 0..30 {
            if cancel_flag.load(Ordering::Relaxed) {
                return Err("Đã hủy bởi người dùng.".to_owned());
            }
            let eval = page_client.call(
                "Runtime.evaluate",
                json!({
                    "expression": PAGE_DATA_SCRIPT,
                    "returnByValue": true
                }),
            )?;
            if let Some(val) = eval.pointer("/result/value")
                && let Ok(data) = serde_json::from_value::<ExtractedPageData>(val.clone())
                && !data.media_url.is_empty()
            {
                return Ok(data);
            }
            thread::sleep(Duration::from_millis(500));
        }
        Err("Đã mở trang Douyin qua CDP nhưng không tìm thấy luồng video.".to_owned())
    })();

    let _ = browser_client.call("Target.closeTarget", json!({ "targetId": target_id }));
    result
}

fn http_agent_with_timeout() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_body(Some(Duration::from_secs(20)))
        .build()
        .into()
}

pub fn download_stream_to_file<F>(
    stream_url: &str,
    referer: &str,
    user_agent: &str,
    dest_path: &Path,
    parallel_chunks: u64,
    cancel_flag: &AtomicBool,
    mut on_progress: F,
) -> Result<(), String>
where
    F: FnMut(f32),
{
    const PARALLEL_THRESHOLD: u64 = 2 * 1024 * 1024;
    let chunks = parallel_chunks.max(1);

    // Probe Range support with a 1-byte request
    if chunks > 1 {
        if let Some(total) = probe_range_total_bytes(stream_url, referer, user_agent)? {
            if total >= PARALLEL_THRESHOLD {
                if download_parallel_ranges(
                    stream_url,
                    referer,
                    user_agent,
                    dest_path,
                    total,
                    chunks,
                    cancel_flag,
                    &mut on_progress,
                )
                .is_ok()
                {
                    validate_media_file_header(dest_path)?;
                    return Ok(());
                }
            }
        }
    }

    download_single_stream(stream_url, referer, user_agent, dest_path, cancel_flag, on_progress)
}

fn probe_range_total_bytes(
    stream_url: &str,
    referer: &str,
    user_agent: &str,
) -> Result<Option<u64>, String> {
    let mut req = ureq::get(stream_url)
        .header("Referer", referer)
        .header("Accept-Encoding", "identity")
        .header("Range", "bytes=0-0");
    if !user_agent.is_empty() {
        req = req.header("User-Agent", user_agent);
    }
    let Ok(resp) = req.call() else {
        return Ok(None);
    };
    if resp.status().as_u16() != 206 {
        return Ok(None);
    }
    let total = resp
        .headers()
        .get("content-range")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.rsplit('/').next())
        .and_then(|s| s.trim().parse::<u64>().ok());
    Ok(total)
}

#[allow(clippy::too_many_arguments)]
fn download_parallel_ranges<F>(
    stream_url: &str,
    referer: &str,
    user_agent: &str,
    dest_path: &Path,
    total: u64,
    chunks: u64,
    cancel_flag: &AtomicBool,
    on_progress: &mut F,
) -> Result<(), String>
where
    F: FnMut(f32),
{
    let file = File::create(dest_path).map_err(|e| format!("Không tạo được file tạm: {e}"))?;
    file.set_len(total)
        .map_err(|e| format!("Không cấp phát được kích thước file: {e}"))?;
    drop(file);

    let chunk_size = total.div_ceil(chunks);
    let received_total = AtomicU64::new(0);
    let error_flag = AtomicBool::new(false);

    thread::scope(|scope| {
        let mut handles = Vec::new();
        for i in 0..chunks {
            let start = i * chunk_size;
            if start >= total {
                break;
            }
            let end = ((i + 1) * chunk_size - 1).min(total - 1);
            let received_ref = &received_total;
            let err_ref = &error_flag;

            handles.push(scope.spawn(move || {
                let mut pos = start;
                for attempt in 0..3 {
                    if cancel_flag.load(Ordering::Relaxed) || err_ref.load(Ordering::Relaxed) {
                        return Err("Đã hủy".to_owned());
                    }
                    let mut req = http_agent_with_timeout()
                        .get(stream_url)
                        .header("Referer", referer)
                        .header("Accept-Encoding", "identity")
                        .header("Range", &format!("bytes={pos}-{end}"));
                    if !user_agent.is_empty() {
                        req = req.header("User-Agent", user_agent);
                    }
                    let Ok(mut resp) = req.call() else {
                        if attempt < 2 {
                            thread::sleep(Duration::from_millis(300));
                            continue;
                        }
                        err_ref.store(true, Ordering::Relaxed);
                        return Err("Lỗi kết nối chunk".to_owned());
                    };
                    if resp.status().as_u16() != 206 {
                        err_ref.store(true, Ordering::Relaxed);
                        return Err("Server không trả 206".to_owned());
                    }

                    let mut f = OpenOptions::new()
                        .write(true)
                        .open(dest_path)
                        .map_err(|e| format!("Lỗi mở file ghi chunk: {e}"))?;
                    f.seek(SeekFrom::Start(pos))
                        .map_err(|e| format!("Lỗi seek chunk: {e}"))?;

                    let mut reader = resp.body_mut().as_reader();
                    let mut buf = [0u8; 64 * 1024];
                    loop {
                        if cancel_flag.load(Ordering::Relaxed) || err_ref.load(Ordering::Relaxed) {
                            return Err("Đã hủy".to_owned());
                        }
                        match reader.read(&mut buf) {
                            Ok(0) => break,
                            Ok(n) => {
                                f.write_all(&buf[..n])
                                    .map_err(|e| format!("Lỗi ghi chunk: {e}"))?;
                                pos += n as u64;
                                received_ref.fetch_add(n as u64, Ordering::Relaxed);
                            }
                            Err(_) => break,
                        }
                    }
                    let _ = f.flush();
                    if pos > end {
                        return Ok(());
                    }
                    if attempt < 2 {
                        thread::sleep(Duration::from_millis(300));
                    }
                }
                err_ref.store(true, Ordering::Relaxed);
                Err("Chunk chưa tải đủ".to_owned())
            }));
        }

        while handles.iter().any(|h| !h.is_finished()) {
            let done = received_total.load(Ordering::Relaxed);
            on_progress(((done as f64 / total as f64) * 100.0).min(100.0) as f32);
            thread::sleep(Duration::from_millis(100));
        }
        on_progress(100.0);

        for h in handles {
            match h.join() {
                Ok(Ok(())) => {}
                Ok(Err(e)) => return Err(e),
                Err(_) => return Err("Lỗi thread tải chunk".to_owned()),
            }
        }
        Ok(())
    })
}

fn download_single_stream<F>(
    stream_url: &str,
    referer: &str,
    user_agent: &str,
    dest_path: &Path,
    cancel_flag: &AtomicBool,
    mut on_progress: F,
) -> Result<(), String>
where
    F: FnMut(f32),
{
    const MAX_ATTEMPTS: usize = 4;
    let mut file = File::create(dest_path).map_err(|e| format!("Không tạo được file tạm: {e}"))?;
    let mut received: u64 = 0;
    let mut expected_total: Option<u64> = None;

    for attempt in 0..MAX_ATTEMPTS {
        if cancel_flag.load(Ordering::Relaxed) {
            return Err("Đã hủy bởi người dùng.".to_owned());
        }

        let mut req = http_agent_with_timeout()
            .get(stream_url)
            .header("Referer", referer)
            .header("Accept-Encoding", "identity");
        if !user_agent.is_empty() {
            req = req.header("User-Agent", user_agent);
        }
        if received > 0 {
            req = req.header("Range", &format!("bytes={received}-"));
        }

        let mut resp = match req.call() {
            Ok(r) => r,
            Err(_e) if attempt + 1 < MAX_ATTEMPTS => {
                thread::sleep(Duration::from_millis(500));
                continue;
            }
            Err(e) => return Err(format!("Lỗi tải luồng media từ Douyin: {e}")),
        };

        let status = resp.status().as_u16();
        if let Some(ct) = resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
        {
            let ct_lower = ct.to_ascii_lowercase();
            if ct_lower.contains("text/html") || ct_lower.contains("application/json") {
                return Err(format!(
                    "Douyin trả về trang lỗi/JSON thay vì video (Content-Type: {ct})."
                ));
            }
        }

        // If server ignored Range and returned 200 OK, restart from byte 0.
        if received > 0 && status == 200 {
            received = 0;
            file =
                File::create(dest_path).map_err(|e| format!("Không tạo lại được file tạm: {e}"))?;
        }

        if expected_total.is_none()
            && let Some(len) = resp
                .headers()
                .get("content-length")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok())
        {
            expected_total = Some(received + len);
        }

        let mut reader = resp.body_mut().as_reader();
        let mut buf = [0u8; 64 * 1024];
        let mut stream_err = None;

        loop {
            if cancel_flag.load(Ordering::Relaxed) {
                return Err("Đã hủy bởi người dùng.".to_owned());
            }
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    file.write_all(&buf[..n])
                        .map_err(|e| format!("Lỗi ghi file tạm: {e}"))?;
                    received += n as u64;
                    if let Some(total) = expected_total.filter(|&t| t > 0) {
                        on_progress(((received as f64 / total as f64) * 100.0).min(100.0) as f32);
                    }
                }
                Err(e) => {
                    stream_err = Some(e);
                    break;
                }
            }
        }

        if let Some(total) = expected_total {
            if received >= total {
                break;
            }
            if attempt + 1 < MAX_ATTEMPTS {
                thread::sleep(Duration::from_millis(500));
                continue;
            }
            return Err(format!(
                "Luồng tải bị ngắt giữa chừng ({received}/{total} bytes)."
            ));
        }

        if let Some(e) = stream_err {
            if attempt + 1 < MAX_ATTEMPTS {
                thread::sleep(Duration::from_millis(500));
                continue;
            }
            return Err(format!("Lỗi đọc dữ liệu tải về: {e}"));
        }

        break;
    }

    if received == 0 {
        return Err("File tải về bị rỗng (0 bytes).".to_owned());
    }
    file.flush().map_err(|e| format!("Lỗi lưu file tạm: {e}"))?;
    validate_media_file_header(dest_path)?;
    Ok(())
}

pub fn validate_media_file_header(path: &Path) -> Result<(), String> {
    let mut f = File::open(path).map_err(|e| format!("Không kiểm tra được file tạm: {e}"))?;
    let mut head = [0u8; 256];
    let n = f
        .read(&mut head)
        .map_err(|e| format!("Không đọc được header file tạm: {e}"))?;
    if n == 0 {
        return Err("File tải về bị rỗng.".to_owned());
    }
    let text = String::from_utf8_lossy(&head[..n])
        .trim_start()
        .to_ascii_lowercase();
    if text.starts_with("<!doctype") || text.starts_with("<html") || text.starts_with('{') {
        return Err(
            "Nội dung tải về là HTML/JSON (có thể bị Douyin chặn hoặc hết hạn link).".to_owned(),
        );
    }
    Ok(())
}

pub fn sanitize_filename(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            _ => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches(['.', ' ']);
    let limited: String = trimmed.chars().take(120).collect();
    if limited.is_empty() {
        "Douyin video".to_owned()
    } else {
        limited
    }
}

pub fn unique_output_path(output_dir: &Path, base_name: &str, ext: &str) -> PathBuf {
    let mut candidate = output_dir.join(format!("{base_name}.{ext}"));
    let mut counter = 1usize;
    while candidate.exists() {
        candidate = output_dir.join(format!("{base_name} ({counter}).{ext}"));
        counter += 1;
    }
    candidate
}

pub fn is_relevant_douyin_domain(domain: &str) -> bool {
    let host = domain.trim().trim_start_matches('.').to_ascii_lowercase();
    host == "douyin.com"
        || host.ends_with(".douyin.com")
        || host == "iesdouyin.com"
        || host.ends_with(".iesdouyin.com")
}

pub fn netscape_cookie_line(cookie: &CdpCookie) -> String {
    let prefix = if cookie.http_only { "#HttpOnly_" } else { "" };
    let include_subdomains = if cookie.domain.starts_with('.') {
        "TRUE"
    } else {
        "FALSE"
    };
    let path = if cookie.path.is_empty() {
        "/"
    } else {
        &cookie.path
    };
    let secure = if cookie.secure { "TRUE" } else { "FALSE" };
    let expiration = if cookie.expires > 0.0 {
        cookie.expires.floor() as i64
    } else {
        0
    };
    let clean = |s: &str| s.replace(['\t', '\r', '\n'], "");
    format!(
        "{prefix}{}\t{include_subdomains}\t{}\t{secure}\t{expiration}\t{}\t{}",
        clean(&cookie.domain),
        clean(path),
        clean(&cookie.name),
        clean(&cookie.value)
    )
}

fn env_temp_cookie_path() -> PathBuf {
    let pid = std::process::id();
    std::env::temp_dir().join(format!("ytd-douyin-cdp-{pid}.txt"))
}

pub fn is_douyin_403_or_cookie_error(lines: &[String]) -> bool {
    lines.iter().any(|line| {
        line.contains("HTTP Error 403")
            || line.contains("Fresh cookies")
            || line.contains("are needed")
    })
}

pub fn check_io_result(
    res: io::Result<std::process::ExitStatus>,
    label: &str,
) -> Result<(), String> {
    match res {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!(
            "{label} thất bại (mã {}).",
            status.code().unwrap_or(1)
        )),
        Err(err) => Err(format!("Không chạy được {label}: {err}")),
    }
}
