#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cdp;

use arboard::Clipboard;
use eframe::egui::{
    self, Align, Color32, ComboBox, CornerRadius, Frame, Layout, Margin, ProgressBar, RichText,
    Stroke, TextEdit,
};
use rfd::FileDialog;
use std::collections::{HashSet, VecDeque};
use std::env;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

const MAX_LOG_LINES: usize = 400;
const APP_GITHUB_REPO: &str = "nguyennhat2002/Download-Douyin";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QualityPreset {
    BestMp4,
    Max1080p,
    Max720p,
    AudioMp3,
    DefaultBest,
}

impl QualityPreset {
    const ALL: [Self; 5] = [
        Self::BestMp4,
        Self::Max1080p,
        Self::Max720p,
        Self::AudioMp3,
        Self::DefaultBest,
    ];

    fn short_label(self) -> &'static str {
        match self {
            Self::BestMp4 => "Tốt nhất (MP4)",
            Self::Max1080p => "1080p (MP4)",
            Self::Max720p => "720p (MP4)",
            Self::AudioMp3 => "Âm thanh (MP3)",
            Self::DefaultBest => "Mặc định",
        }
    }

    fn yt_dlp_args(self) -> &'static [&'static str] {
        match self {
            Self::BestMp4 => &["-f", "bv*+ba/b", "--merge-output-format", "mp4"],
            Self::DefaultBest => &[],
            Self::Max1080p => &[
                "-f",
                "bv*[height<=1080]+ba/b[height<=1080]/b",
                "--merge-output-format",
                "mp4",
            ],
            Self::Max720p => &[
                "-f",
                "bv*[height<=720]+ba/b[height<=720]/b",
                "--merge-output-format",
                "mp4",
            ],
            Self::AudioMp3 => &["-x", "--audio-format", "mp3"],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CookieSource {
    None,
    Chrome,
    Edge,
    Firefox,
    Brave,
    Opera,
    File,
}

impl CookieSource {
    const ALL: [Self; 7] = [
        Self::None,
        Self::Chrome,
        Self::Edge,
        Self::Firefox,
        Self::Brave,
        Self::Opera,
        Self::File,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::None => "Không dùng cookies",
            Self::Chrome => "Trình duyệt Chrome",
            Self::Edge => "Trình duyệt Edge",
            Self::Firefox => "Trình duyệt Firefox",
            Self::Brave => "Trình duyệt Brave",
            Self::Opera => "Trình duyệt Opera",
            Self::File => "File cookies (.txt)",
        }
    }

    fn browser_arg(self) -> Option<&'static str> {
        match self {
            Self::Chrome => Some("chrome"),
            Self::Edge => Some("edge"),
            Self::Firefox => Some("firefox"),
            Self::Brave => Some("brave"),
            Self::Opera => Some("opera"),
            Self::None | Self::File => None,
        }
    }

    fn is_chromium(self) -> bool {
        matches!(self, Self::Chrome | Self::Edge | Self::Brave | Self::Opera)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ItemState {
    Pending,
    Downloading,
    Done,
    Failed,
    Cancelled,
}

struct QueueItem {
    url: String,
    title: Option<String>,
    state: ItemState,
    progress: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StatusTone {
    Neutral,
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlatformMode {
    Douyin,
    YouTube,
}

impl PlatformMode {
    fn title(self) -> &'static str {
        match self {
            Self::Douyin => "Douyin DL",
            Self::YouTube => "YouTube DL",
        }
    }

    fn toggle_label(self) -> &'static str {
        match self {
            Self::Douyin => "📺 YouTube",
            Self::YouTube => "🎵 Douyin",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DownloadMode {
    MultiVideo,
    FastSingle,
}

impl DownloadMode {
    fn max_workers(self) -> usize {
        match self {
            Self::MultiVideo => 5,
            Self::FastSingle => 1,
        }
    }

    fn parallel_chunks(self) -> u64 {
        match self {
            Self::MultiVideo => 16,
            Self::FastSingle => 32,
        }
    }
}

struct DownloadConfig {
    jobs: Vec<(usize, String)>,
    output_dir: PathBuf,
    platform: PlatformMode,
    quality: QualityPreset,
    download_mode: DownloadMode,
    cookie_source: CookieSource,
    cookie_file: String,
    use_dedicated_profile: bool,
    profile_root: PathBuf,
    order_prefix: Option<String>,
    order_start_index: usize,
}

enum DownloadEvent {
    Log(String),
    ErrorHint(String),
    YtDlpStatus {
        local: Option<String>,
        latest: Option<String>,
        update_available: bool,
    },
    YtDlpUpdateFinished {
        success: bool,
        new_version: Option<String>,
    },
    AppUpdateStatus {
        latest: Option<String>,
        download_url: Option<String>,
        expected_sha256: Option<String>,
        size: Option<u64>,
    },
    AppUpdateFinished {
        success: bool,
        message: String,
    },
    Started {
        index: usize,
        total: usize,
    },
    ItemProgress {
        index: usize,
        percent: f32,
    },
    ItemTitle {
        index: usize,
        title: String,
    },
    FinishedOne {
        index: usize,
        total: usize,
        success: bool,
    },
    Finished {
        total: usize,
        failed: usize,
        cancelled: bool,
    },
}

struct ThemePalette {
    bg: Color32,
    card_bg: Color32,
    card_border: Color32,
    text_primary: Color32,
    text_muted: Color32,
    accent: Color32,
    accent_text: Color32,
    accent_button: Color32,
    success_text: Color32,
    warning_text: Color32,
    danger_text: Color32,
    pill_bg: Color32,
}

impl ThemePalette {
    fn light() -> Self {
        Self {
            bg: Color32::from_rgb(245, 246, 250),
            card_bg: Color32::WHITE,
            card_border: Color32::from_rgb(226, 230, 239),
            text_primary: Color32::from_rgb(24, 28, 38),
            text_muted: Color32::from_rgb(102, 110, 128),
            accent: Color32::from_rgb(232, 54, 84),
            accent_text: Color32::from_rgb(196, 42, 74),
            accent_button: Color32::from_rgb(196, 42, 74),
            success_text: Color32::from_rgb(27, 122, 70),
            warning_text: Color32::from_rgb(138, 90, 0),
            danger_text: Color32::from_rgb(180, 35, 35),
            pill_bg: Color32::from_rgb(238, 241, 248),
        }
    }

    fn dark() -> Self {
        Self {
            bg: Color32::from_rgb(20, 22, 28),
            card_bg: Color32::from_rgb(30, 33, 42),
            card_border: Color32::from_rgb(50, 55, 68),
            text_primary: Color32::from_rgb(236, 240, 248),
            text_muted: Color32::from_rgb(152, 160, 178),
            accent: Color32::from_rgb(240, 68, 96),
            accent_text: Color32::from_rgb(255, 122, 146),
            accent_button: Color32::from_rgb(217, 43, 75),
            success_text: Color32::from_rgb(95, 208, 138),
            warning_text: Color32::from_rgb(232, 180, 90),
            danger_text: Color32::from_rgb(255, 122, 122),
            pill_bg: Color32::from_rgb(42, 46, 58),
        }
    }
}

struct DownloaderApp {
    urls_text: String,
    output_dir: String,
    platform: PlatformMode,
    quality: QualityPreset,
    download_mode: DownloadMode,
    cookie_source: CookieSource,
    cookie_file: String,
    use_dedicated_profile: bool,
    profile_root: String,
    dark_mode: bool,
    applied_dark_mode: Option<bool>,
    rename_window_open: bool,
    rename_prefix: String,
    rename_start_index: usize,
    number_by_order: bool,
    rename_confirm: bool,
    rename_error: Option<String>,
    yt_dlp_local: Option<String>,
    yt_dlp_latest: Option<String>,
    yt_dlp_update_available: bool,
    yt_dlp_updating: bool,
    app_latest_version: Option<String>,
    app_download_url: Option<String>,
    app_sha256: Option<String>,
    app_size: Option<u64>,
    app_updating: bool,
    status: String,
    status_tone: StatusTone,
    error_hint: Option<String>,
    queue: Vec<QueueItem>,
    logs: VecDeque<String>,
    downloading: bool,
    cancel_flag: Option<Arc<AtomicBool>>,
    current_item: usize,
    total_items: usize,
    overall_progress: f32,
    valid_url_count: usize,
    urls_dirty: bool,
    download_started_at: Option<Instant>,
    sender: Sender<DownloadEvent>,
    receiver: Receiver<DownloadEvent>,
}

impl DownloaderApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_visuals(&cc.egui_ctx, false);

        let (sender, receiver) = mpsc::channel();
        let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let default_output_dir = cwd.join("downloads").display().to_string();
        let saved_settings = load_app_settings();
        let output_dir = saved_settings
            .output_dir
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(default_output_dir);
        let profile_root = cwd.join("douyin-profile").display().to_string();
        let urls_text = env::args().skip(1).collect::<Vec<_>>().join("\n");

        let sender_check = sender.clone();
        thread::spawn(move || check_yt_dlp_update(sender_check));
        let sender_app_check = sender.clone();
        thread::spawn(move || check_app_update(sender_app_check));

        Self {
            urls_text,
            output_dir,
            platform: PlatformMode::Douyin,
            quality: QualityPreset::BestMp4,
            download_mode: DownloadMode::MultiVideo,
            cookie_source: default_cookie_source(),
            cookie_file: String::new(),
            use_dedicated_profile: true,
            profile_root,
            dark_mode: false,
            applied_dark_mode: None,
            download_started_at: None,
            rename_window_open: false,
            rename_prefix: "Douyin".to_owned(),
            rename_start_index: 1,
            number_by_order: true,
            rename_confirm: false,
            rename_error: None,
            yt_dlp_local: None,
            yt_dlp_latest: None,
            yt_dlp_update_available: false,
            yt_dlp_updating: false,
            app_latest_version: None,
            app_download_url: None,
            app_sha256: None,
            app_size: None,
            app_updating: false,
            status: "Dán link hoặc văn bản chia sẻ Douyin rồi bấm Tải video.".to_owned(),
            status_tone: StatusTone::Neutral,
            error_hint: None,
            queue: Vec::new(),
            logs: VecDeque::new(),
            downloading: false,
            cancel_flag: None,
            current_item: 0,
            total_items: 0,
            overall_progress: 0.0,
            valid_url_count: 0,
            urls_dirty: true,
            sender,
            receiver,
        }
    }

    fn paste_from_clipboard(&mut self) {
        match Clipboard::new().and_then(|mut cb| cb.get_text()) {
            Ok(text) => {
                let trimmed = text.trim();
                if trimmed.is_empty() {
                    self.status = "Clipboard đang trống.".to_owned();
                    self.status_tone = StatusTone::Warning;
                    return;
                }
                if !self.urls_text.trim().is_empty() && !self.urls_text.ends_with('\n') {
                    self.urls_text.push('\n');
                }
                self.urls_text.push_str(trimmed);
                let count = extract_douyin_urls(&self.urls_text).len();
                self.valid_url_count = count;
                self.urls_dirty = false;
                if count > 0 {
                    self.status = format!("Đã dán từ clipboard ({count} link Douyin hợp lệ).");
                    self.status_tone = StatusTone::Info;
                } else {
                    self.status =
                        "Đã dán nội dung, nhưng chưa thấy link douyin.com hợp lệ.".to_owned();
                    self.status_tone = StatusTone::Warning;
                }
            }
            Err(err) => {
                self.status = format!("Không đọc được clipboard: {err}");
                self.status_tone = StatusTone::Error;
            }
        }
    }

    fn start_download(&mut self) {
        let urls = extract_platform_urls(&self.urls_text, self.platform);
        if urls.is_empty() {
            self.status = match self.platform {
                PlatformMode::Douyin => {
                    "Chưa có link Douyin hợp lệ. Hãy dán link từ douyin.com hoặc iesdouyin.com."
                }
                PlatformMode::YouTube => {
                    "Chưa có link YouTube hợp lệ. Hãy dán link từ youtube.com hoặc youtu.be."
                }
            }
            .to_owned();
            self.status_tone = StatusTone::Warning;
            return;
        }

        let output_dir = PathBuf::from(self.output_dir.trim());
        if output_dir.as_os_str().is_empty() {
            self.status = "Hãy chọn thư mục lưu video.".to_owned();
            self.status_tone = StatusTone::Warning;
            return;
        }

        if self.cookie_source == CookieSource::File {
            let cookie_path = Path::new(self.cookie_file.trim());
            if self.cookie_file.trim().is_empty() || !cookie_path.is_file() {
                self.status =
                    "File cookies (.txt) không tồn tại. Hãy kiểm tra lại đường dẫn.".to_owned();
                self.status_tone = StatusTone::Warning;
                return;
            }
        }

        self.logs.clear();
        self.error_hint = None;
        self.queue = urls
            .iter()
            .map(|url| QueueItem {
                url: url.clone(),
                title: None,
                state: ItemState::Pending,
                progress: 0.0,
            })
            .collect();
        self.downloading = true;
        self.current_item = 0;
        self.total_items = urls.len();
        self.overall_progress = 0.0;
        self.download_started_at = Some(Instant::now());
        self.status = format!("Đang chuẩn bị tải {} video...", urls.len());
        self.status_tone = StatusTone::Info;

        let cancel_flag = Arc::new(AtomicBool::new(false));
        self.cancel_flag = Some(Arc::clone(&cancel_flag));

        let order_prefix = if self.number_by_order {
            let clean = cdp::sanitize_filename(&self.rename_prefix);
            if clean.is_empty() {
                None
            } else {
                Some(clean)
            }
        } else {
            None
        };

        let jobs: Vec<(usize, String)> = urls
            .iter()
            .enumerate()
            .map(|(i, url)| (i + 1, url.clone()))
            .collect();

        let config = DownloadConfig {
            jobs,
            output_dir,
            platform: self.platform,
            quality: self.quality,
            download_mode: self.download_mode,
            cookie_source: self.cookie_source,
            cookie_file: self.cookie_file.trim().to_owned(),
            use_dedicated_profile: self.use_dedicated_profile,
            profile_root: PathBuf::from(self.profile_root.trim()),
            order_prefix,
            order_start_index: self.rename_start_index,
        };
        let sender = self.sender.clone();
        thread::spawn(move || download_batch(config, cancel_flag, sender));
    }

    fn retry_items(&mut self, indices: Vec<usize>) {
        if self.downloading || indices.is_empty() {
            return;
        }
        let output_dir = PathBuf::from(self.output_dir.trim());
        if output_dir.as_os_str().is_empty() {
            self.status = "Hãy chọn thư mục lưu video.".to_owned();
            self.status_tone = StatusTone::Warning;
            return;
        }

        let mut jobs = Vec::new();
        for idx in indices {
            if let Some(item) = self.queue.get_mut(idx.saturating_sub(1)) {
                item.state = ItemState::Pending;
                item.progress = 0.0;
                jobs.push((idx, item.url.clone()));
            }
        }
        if jobs.is_empty() {
            return;
        }

        let count = jobs.len();
        self.downloading = true;
        self.error_hint = None;
        self.download_started_at = Some(Instant::now());
        self.status = format!("Đang tải lại {count} video bị lỗi/gián đoạn...");
        self.status_tone = StatusTone::Info;

        let cancel_flag = Arc::new(AtomicBool::new(false));
        self.cancel_flag = Some(Arc::clone(&cancel_flag));

        let order_prefix = if self.number_by_order {
            let clean = cdp::sanitize_filename(&self.rename_prefix);
            if clean.is_empty() {
                None
            } else {
                Some(clean)
            }
        } else {
            None
        };

        let config = DownloadConfig {
            jobs,
            output_dir,
            platform: self.platform,
            quality: self.quality,
            download_mode: self.download_mode,
            cookie_source: self.cookie_source,
            cookie_file: self.cookie_file.trim().to_owned(),
            use_dedicated_profile: self.use_dedicated_profile,
            profile_root: PathBuf::from(self.profile_root.trim()),
            order_prefix,
            order_start_index: self.rename_start_index,
        };
        let sender = self.sender.clone();
        thread::spawn(move || download_batch(config, cancel_flag, sender));
    }

    fn cancel_download(&mut self) {
        if let Some(flag) = &self.cancel_flag {
            flag.store(true, Ordering::Relaxed);
            self.status = "Đang hủy tiến trình tải...".to_owned();
            self.status_tone = StatusTone::Warning;
        }
    }

    fn push_log(&mut self, line: String) {
        self.logs.push_back(line);
        while self.logs.len() > MAX_LOG_LINES {
            self.logs.pop_front();
        }
    }

    fn read_events(&mut self) {
        loop {
            match self.receiver.try_recv() {
                Ok(DownloadEvent::Log(line)) => self.push_log(line),
                Ok(DownloadEvent::ErrorHint(hint)) => {
                    self.error_hint = Some(hint);
                }
                Ok(DownloadEvent::YtDlpStatus {
                    local,
                    latest,
                    update_available,
                }) => {
                    self.yt_dlp_local = local;
                    self.yt_dlp_latest = latest.clone();
                    self.yt_dlp_update_available = update_available;
                    if update_available && let Some(ver) = latest {
                        self.push_log(format!("Thông báo: Có phiên bản yt-dlp mới ({ver})."));
                    }
                }
                Ok(DownloadEvent::YtDlpUpdateFinished {
                    success,
                    new_version,
                }) => {
                    self.yt_dlp_updating = false;
                    if success {
                        if let Some(ver) = new_version {
                            self.yt_dlp_local = Some(ver);
                        }
                        self.yt_dlp_update_available = false;
                        self.status = "Đã cập nhật yt-dlp thành công!".to_owned();
                        self.status_tone = StatusTone::Success;
                    } else {
                        self.status =
                            "Cập nhật yt-dlp thất bại. Xem Log để biết chi tiết.".to_owned();
                        self.status_tone = StatusTone::Error;
                    }
                }
                Ok(DownloadEvent::AppUpdateStatus {
                    latest,
                    download_url,
                    expected_sha256,
                    size,
                }) => {
                    self.app_latest_version = latest.clone();
                    self.app_download_url = download_url;
                    self.app_sha256 = expected_sha256;
                    self.app_size = size;
                    if let Some(ver) = latest {
                        self.push_log(format!("Thông báo: Có phiên bản App mới (v{ver})."));
                    }
                }
                Ok(DownloadEvent::AppUpdateFinished { success, message }) => {
                    self.app_updating = false;
                    self.status = message;
                    self.status_tone = if success {
                        StatusTone::Success
                    } else {
                        StatusTone::Error
                    };
                }
                Ok(DownloadEvent::Started { index, total }) => {
                    self.current_item = index;
                    self.total_items = total;
                    if let Some(item) = self.queue.get_mut(index.saturating_sub(1)) {
                        item.state = ItemState::Downloading;
                        item.progress = 0.0;
                    }
                    self.status = format!("Đang tải video {index}/{total}...");
                    self.status_tone = StatusTone::Info;
                }
                Ok(DownloadEvent::ItemProgress { index, percent }) => {
                    let frac = (percent / 100.0).clamp(0.0, 1.0);
                    if let Some(item) = self.queue.get_mut(index.saturating_sub(1)) {
                        item.progress = frac;
                    }
                    if self.total_items > 0 {
                        let sum: f32 = self
                            .queue
                            .iter()
                            .map(|i| {
                                if i.state == ItemState::Done {
                                    1.0
                                } else {
                                    i.progress
                                }
                            })
                            .sum();
                        self.overall_progress = (sum / self.total_items as f32).clamp(0.0, 1.0);
                    }
                }
                Ok(DownloadEvent::ItemTitle { index, title }) => {
                    if let Some(item) = self.queue.get_mut(index.saturating_sub(1)) {
                        item.title = Some(title);
                    }
                }
                Ok(DownloadEvent::FinishedOne {
                    index,
                    total,
                    success,
                }) => {
                    self.current_item = index;
                    self.total_items = total;
                    self.overall_progress = index as f32 / total.max(1) as f32;
                    if let Some(item) = self.queue.get_mut(index.saturating_sub(1)) {
                        item.state = if success {
                            item.progress = 1.0;
                            ItemState::Done
                        } else {
                            ItemState::Failed
                        };
                    }
                    if !success {
                        self.status = format!("Video {index}/{total} tải thất bại.");
                        self.status_tone = StatusTone::Warning;
                    }
                }
                Ok(DownloadEvent::Finished {
                    total,
                    failed,
                    cancelled,
                }) => {
                    self.downloading = false;
                    self.cancel_flag = None;
                    let elapsed_suffix = self
                        .download_started_at
                        .take()
                        .map(|t| format!(" (trong {})", format_elapsed(t.elapsed())))
                        .unwrap_or_default();
                    if cancelled {
                        for item in &mut self.queue {
                            if matches!(item.state, ItemState::Pending | ItemState::Downloading) {
                                item.state = ItemState::Cancelled;
                            }
                        }
                        self.status = format!("Đã hủy tải video{elapsed_suffix}.");
                        self.status_tone = StatusTone::Warning;
                    } else {
                        self.current_item = total;
                        self.total_items = total;
                        if failed == 0 {
                            self.overall_progress = 1.0;
                            self.status =
                                format!("Hoàn tất! Đã tải xong {total} video{elapsed_suffix}.");
                            self.status_tone = StatusTone::Success;
                        } else if failed == total {
                            self.status = self.error_hint.clone().unwrap_or_else(|| {
                                format!("Không tải được video nào{elapsed_suffix}. Mở Log bên dưới để xem lỗi.")
                            });
                            self.status_tone = StatusTone::Error;
                        } else {
                            let suffix = self
                                .error_hint
                                .as_deref()
                                .map(|hint| format!(" {hint}"))
                                .unwrap_or_default();
                            self.status = format!(
                                "Hoàn tất: {}/{total} video thành công ({failed} lỗi){elapsed_suffix}.{suffix}",
                                total - failed
                            );
                            self.status_tone = StatusTone::Warning;
                        }
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.downloading = false;
                    self.cancel_flag = None;
                    self.status = "Tiến trình tải đã dừng đột ngột.".to_owned();
                    self.status_tone = StatusTone::Error;
                    break;
                }
            }
        }
    }
}

impl eframe::App for DownloaderApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.read_events();
        if self.downloading {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }

        let palette = if self.dark_mode {
            ThemePalette::dark()
        } else {
            ThemePalette::light()
        };

        // eframe can reset the context visuals after `new`, so apply the
        // selected theme on the first frame and whenever it changes.
        if self.applied_dark_mode != Some(self.dark_mode) {
            apply_visuals(ui.ctx(), self.dark_mode);
            self.applied_dark_mode = Some(self.dark_mode);
        }

        if self.urls_dirty {
            self.valid_url_count = extract_douyin_urls(&self.urls_text).len();
            self.urls_dirty = false;
        }
        let valid_count = self.valid_url_count;

        // Left Sidebar: Settings, Cookies, Output Folder, Quick Actions
        let sidebar_frame = Frame::new()
            .fill(palette.card_bg)
            .stroke(Stroke::new(1.0, palette.card_border))
            .inner_margin(Margin::same(14));

        egui::Panel::left("settings_sidebar")
            .resizable(true)
            .default_size(250.0)
            .min_size(200.0)
            .max_size(380.0)
            .frame(sidebar_frame)
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 10.0);

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(self.platform.title())
                                .size(19.0)
                                .strong()
                                .color(palette.text_primary),
                        );
                        if ui
                            .add_enabled(
                                !self.downloading,
                                egui::Button::new(self.platform.toggle_label()),
                            )
                            .on_hover_text("Chuyển chế độ Douyin / YouTube")
                            .clicked()
                        {
                            self.platform = match self.platform {
                                PlatformMode::Douyin => PlatformMode::YouTube,
                                PlatformMode::YouTube => PlatformMode::Douyin,
                            };
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let mode_label = if self.dark_mode { "Sáng" } else { "Tối" };
                            if ui
                                .button(mode_label)
                                .on_hover_text("Đổi giao diện Sáng / Tối")
                                .clicked()
                            {
                                self.dark_mode = !self.dark_mode;
                                apply_visuals(ui.ctx(), self.dark_mode);
                                self.applied_dark_mode = Some(self.dark_mode);
                            }
                        });
                    });

                    ui.separator();

                    // Quality preset (clean ComboBox instead of 5 stacked buttons)
                    ui.label(
                        RichText::new("Chất lượng")
                            .size(12.5)
                            .strong()
                            .color(palette.text_muted),
                    );
                    ComboBox::from_id_salt("quality_preset")
                        .width(ui.available_width())
                        .selected_text(self.quality.short_label())
                        .show_ui(ui, |ui| {
                            for preset in QualityPreset::ALL {
                                ui.selectable_value(&mut self.quality, preset, preset.short_label());
                            }
                        });

                    ui.add_space(4.0);

                    // Download mode
                    ui.label(
                        RichText::new("Chế độ tải")
                            .size(12.5)
                            .strong()
                            .color(palette.text_muted),
                    );
                    ui.horizontal(|ui| {
                        let half_w = ((ui.available_width() - 6.0) / 2.0).max(70.0);
                        for (mode, label) in [
                            (DownloadMode::FastSingle, "⚡ Tải nhanh"),
                            (DownloadMode::MultiVideo, "📦 Tải đa luồng"),
                        ] {
                            let selected = self.download_mode == mode;
                            let btn = if selected {
                                egui::Button::new(
                                    RichText::new(label).color(Color32::WHITE).strong(),
                                )
                                .fill(palette.accent)
                                .min_size(egui::vec2(half_w, 28.0))
                            } else {
                                egui::Button::new(
                                    RichText::new(label).color(palette.text_primary),
                                )
                                .fill(palette.pill_bg)
                                .min_size(egui::vec2(half_w, 28.0))
                            };
                            if ui.add_enabled(!self.downloading, btn).clicked() {
                                self.download_mode = mode;
                            }
                        }
                    });
                    ui.label(
                        RichText::new("Video ngắn: dùng Tải đa luồng · Video dài: dùng Tải nhanh")
                            .size(11.0)
                            .color(palette.text_muted),
                    );

                    ui.add_space(4.0);

                    // Output directory
                    ui.label(
                        RichText::new("Thư mục lưu")
                            .size(12.5)
                            .strong()
                            .color(palette.text_muted),
                    );
                    let output_edit = ui.add_sized(
                        [ui.available_width(), 28.0],
                        TextEdit::singleline(&mut self.output_dir),
                    );
                    if output_edit.lost_focus() {
                        save_app_settings(&AppSettings {
                            output_dir: Some(self.output_dir.trim().to_owned()),
                        });
                    }
                    ui.horizontal(|ui| {
                        let button_width = (ui.available_width() - 8.0) / 2.0;
                        if ui
                            .add_enabled(
                                !self.downloading,
                                egui::Button::new("Chọn...")
                                    .min_size(egui::vec2(button_width, 28.0)),
                            )
                            .clicked()
                        {
                            let dialog = FileDialog::new().set_title("Chọn thư mục lưu video");
                            let directory = PathBuf::from(&self.output_dir);
                            let dialog = if directory.exists() {
                                dialog.set_directory(directory)
                            } else {
                                dialog
                            };
                            if let Some(path) = dialog.pick_folder() {
                                self.output_dir = path.display().to_string();
                                save_app_settings(&AppSettings {
                                    output_dir: Some(self.output_dir.clone()),
                                });
                            }
                        }
                        if ui
                            .add_sized([button_width, 28.0], egui::Button::new("Mở"))
                            .clicked()
                        {
                            let path = PathBuf::from(self.output_dir.trim());
                            if let Err(err) = open_folder(&path) {
                                self.status = format!("Không mở được thư mục: {err}");
                                self.status_tone = StatusTone::Error;
                            }
                        }
                    });

                    ui.add_space(4.0);

                    // Cookies & Login
                    ui.label(
                        RichText::new("Tài khoản & Cookies")
                            .size(12.5)
                            .strong()
                            .color(palette.text_muted),
                    );
                    ComboBox::from_id_salt("cookie_source")
                        .width(ui.available_width())
                        .selected_text(self.cookie_source.label())
                        .show_ui(ui, |ui| {
                            for source in CookieSource::ALL {
                                ui.selectable_value(&mut self.cookie_source, source, source.label());
                            }
                        });

                    if ui
                        .add_enabled(
                            !self.downloading,
                            egui::Button::new("Đăng nhập Douyin")
                                .min_size(egui::vec2(ui.available_width(), 30.0)),
                        )
                        .clicked()
                    {
                        let target_browser = if self.cookie_source.browser_arg().is_some() {
                            self.cookie_source
                        } else {
                            default_cookie_source()
                        };
                        if target_browser.browser_arg().is_none() {
                            self.status = "Không tìm thấy trình duyệt (Firefox/Edge/Chrome) trên máy. Hãy chọn File cookies (.txt).".to_owned();
                            self.status_tone = StatusTone::Warning;
                        } else {
                            self.cookie_source = target_browser;
                            self.use_dedicated_profile = true;
                            let root = PathBuf::from(self.profile_root.trim());
                            match launch_login_browser(target_browser, &root) {
                                Ok(msg) => {
                                    self.status = msg;
                                    self.status_tone = StatusTone::Info;
                                }
                                Err(err) => {
                                    self.status = err;
                                    self.status_tone = StatusTone::Error;
                                }
                            }
                        }
                    }

                    if self.cookie_source.browser_arg().is_some() {
                        ui.checkbox(&mut self.use_dedicated_profile, "Profile riêng (CDP)");
                    }

                    if self.cookie_source == CookieSource::File {
                        ui.add_sized(
                            [ui.available_width(), 28.0],
                            TextEdit::singleline(&mut self.cookie_file)
                                .hint_text("Đường dẫn cookies.txt"),
                        );
                        if ui.button("Chọn file cookies...").clicked()
                            && let Some(path) = FileDialog::new()
                                .set_title("Chọn file cookies (.txt)")
                                .add_filter("Text files", &["txt"])
                                .pick_file()
                            {
                                self.cookie_file = path.display().to_string();
                            }
                    }

                    ui.separator();

                    // Compact yt-dlp version & update row
                    let local_str = self.yt_dlp_local.as_deref().unwrap_or("...");
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("yt-dlp: {local_str}"))
                                .size(11.5)
                                .color(palette.text_muted),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add_enabled(
                                    !self.downloading && !self.yt_dlp_updating,
                                    egui::Button::new(
                                        RichText::new("Cập nhật").size(12.0),
                                    ),
                                )
                                .on_hover_text("Kiểm tra / Cập nhật yt-dlp")
                                .clicked()
                            {
                                self.yt_dlp_updating = true;
                                self.status = "Đang kiểm tra cập nhật yt-dlp...".to_owned();
                                self.status_tone = StatusTone::Info;
                                let sender_upd = self.sender.clone();
                                thread::spawn(move || run_yt_dlp_update(sender_upd));
                            }
                        });
                    });

                    if let (Some(latest), Some(dl_url)) =
                        (&self.app_latest_version, &self.app_download_url)
                    {
                        let btn_text = if self.app_updating {
                            "Đang cập nhật App...".to_owned()
                        } else {
                            format!("Cập nhật App (v{latest})")
                        };
                        if ui
                            .add_enabled(
                                !self.downloading && !self.app_updating,
                                egui::Button::new(
                                    RichText::new(btn_text).color(Color32::WHITE).strong(),
                                )
                                .fill(palette.accent_button)
                                .min_size(egui::vec2(ui.available_width(), 28.0)),
                            )
                            .clicked()
                        {
                            self.app_updating = true;
                            self.status = format!("Đang tải bản cập nhật App v{latest}...");
                            self.status_tone = StatusTone::Info;
                            let url = dl_url.clone();
                            let expected_sha256 = self.app_sha256.clone();
                            let expected_size = self.app_size;
                            let sender_app = self.sender.clone();
                            thread::spawn(move || {
                                run_msi_update(&url, expected_sha256, expected_size, sender_app)
                            });
                        }
                    }

                    if self.yt_dlp_update_available {
                        let latest = self.yt_dlp_latest.as_deref().unwrap_or("");
                        let btn_text = if self.yt_dlp_updating {
                            "Đang cập nhật...".to_owned()
                        } else {
                            format!("Cập nhật yt-dlp ({latest})")
                        };
                        if ui
                            .add_enabled(
                                !self.downloading && !self.yt_dlp_updating,
                                egui::Button::new(
                                    RichText::new(btn_text).color(Color32::WHITE).strong(),
                                )
                                .fill(Color32::from_rgb(150, 92, 12))
                                .min_size(egui::vec2(ui.available_width(), 28.0)),
                            )
                            .clicked()
                        {
                            self.yt_dlp_updating = true;
                            self.status = "Đang cập nhật yt-dlp...".to_owned();
                            self.status_tone = StatusTone::Info;
                            let sender_upd = self.sender.clone();
                            thread::spawn(move || run_yt_dlp_update(sender_upd));
                        }
                    }
                    ui.add_space((ui.available_height() - 44.0).max(0.0));
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                                .size(11.0)
                                .color(palette.text_muted),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.hyperlink_to(
                                RichText::new("GitHub").size(11.0),
                                format!("https://github.com/{APP_GITHUB_REPO}"),
                            );
                        });
                    });
                });
            });

        // Right Main Area: Top Capsule Input + Middle Status/Progress + Bottom Log
        let panel_frame = Frame::central_panel(ui.style())
            .fill(palette.bg)
            .inner_margin(Margin::same(12));
        egui::CentralPanel::default()
            .frame(panel_frame)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(10.0, 10.0);

                // 1. Top Bar: Compact toolbar (Paste / Clear / Batch Rename) + Capsule Link Input
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(!self.downloading, egui::Button::new("Dán"))
                        .clicked()
                    {
                        self.paste_from_clipboard();
                    }
                    if ui
                        .add_enabled(
                            !self.downloading && !self.urls_text.is_empty(),
                            egui::Button::new("Xóa"),
                        )
                        .clicked()
                    {
                        self.urls_text.clear();
                        self.valid_url_count = 0;
                        self.urls_dirty = false;
                        self.status = "Đã xóa danh sách link.".to_owned();
                        self.status_tone = StatusTone::Neutral;
                    }
                    ui.separator();
                    if ui
                        .add_enabled(!self.downloading, egui::Button::new("Đổi tên hàng loạt"))
                        .clicked()
                    {
                        self.rename_window_open = !self.rename_window_open;
                        if self.rename_window_open {
                            self.rename_confirm = false;
                            self.rename_error = None;
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if valid_count > 0 {
                            ui.label(
                                RichText::new(format!("{valid_count} link hợp lệ"))
                                    .size(12.0)
                                    .color(palette.success_text),
                            );
                        }
                    });
                });

                Frame::new()
                    .fill(palette.card_bg)
                    .stroke(Stroke::new(1.0, palette.card_border))
                    .corner_radius(CornerRadius::same(24))
                    .inner_margin(Margin::symmetric(14, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let button_width = 116.0;
                            let text_width = (ui.available_width() - button_width - 12.0).max(120.0);
                            let response = ui.add_sized(
                                [text_width, 32.0],
                                TextEdit::multiline(&mut self.urls_text)
                                    .desired_rows(1)
                                    .frame(Frame::NONE)
                                    .hint_text("Dán link Douyin hoặc văn bản chia sẻ..."),
                            );
                            if response.changed() {
                                self.urls_dirty = true;
                            }
                            if response.has_focus()
                                && !self.downloading
                                && ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift)
                            {
                                self.start_download();
                            }

                            let (btn_label, btn_fill) = if self.downloading {
                                ("Hủy", Color32::from_rgb(175, 52, 52))
                            } else if valid_count > 1 {
                                ("Tải tất cả", palette.accent_button)
                            } else {
                                ("Tải video", palette.accent_button)
                            };

                            let action_btn = egui::Button::new(
                                RichText::new(btn_label).size(14.0).strong().color(Color32::WHITE),
                            )
                            .fill(btn_fill)
                            .corner_radius(CornerRadius::same(18))
                            .min_size(egui::vec2(button_width, 36.0));

                            if ui.add(action_btn).clicked() {
                                if self.downloading {
                                    self.cancel_download();
                                } else {
                                    self.start_download();
                                }
                            }
                        });
                    });

                // 2. Bottom Area: "Log" anchored cleanly to bottom edge (never overflows)
                let log_frame = Frame::new()
                    .fill(palette.card_bg)
                    .stroke(Stroke::new(1.0, palette.card_border))
                    .corner_radius(CornerRadius::same(10))
                    .outer_margin(Margin {
                        top: 10,
                        left: 0,
                        right: 0,
                        bottom: 0,
                    })
                    .inner_margin(Margin::same(12));

                egui::Panel::bottom("log_panel")
                    .resizable(true)
                    .default_size(160.0)
                    .min_size(120.0)
                    .max_size(300.0)
                    .frame(log_frame)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Nhật ký")
                                    .size(13.5)
                                    .strong()
                                    .color(palette.text_primary),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .add_enabled(
                                        !self.downloading && !self.logs.is_empty(),
                                        egui::Button::new("Xóa"),
                                    )
                                    .clicked()
                                {
                                    self.logs.clear();
                                }
                            });
                        });

                        if self.logs.is_empty() {
                            ui.label(
                                RichText::new("Nhật ký yt-dlp / CDP sẽ hiện ở đây.")
                                    .size(12.0)
                                    .color(palette.text_muted),
                            );
                        } else {
                            egui::ScrollArea::vertical()
                                .id_salt("log_scroll")
                                .auto_shrink([false, false])
                                .stick_to_bottom(true)
                                .show(ui, |ui| {
                                    for line in &self.logs {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(line).monospace().size(12.0),
                                            )
                                            .wrap(),
                                        );
                                    }
                                });
                        }
                    });

                // 3. Middle Area: "Trạng thái và tiến độ" fills exact remaining space with 10px gap above Log
                card_frame(&palette).show(ui, |ui| {
                    let avail = ui.available_size();
                    ui.set_min_height((avail.y - 40.0).max(80.0));

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Trạng thái và tiến độ")
                                .size(14.5)
                                .strong()
                                .color(palette.text_primary),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if self.status_tone == StatusTone::Success && !self.downloading
                                && ui.button("Mở thư mục").clicked() {
                                    let path = PathBuf::from(self.output_dir.trim());
                                    let _ = open_folder(&path);
                                }
                        });
                    });

                    status_banner(&palette, self.status_tone).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(&self.status).size(13.0));
                            let failed_indices: Vec<usize> = self
                                .queue
                                .iter()
                                .enumerate()
                                .filter_map(|(i, item)| {
                                    matches!(item.state, ItemState::Failed | ItemState::Cancelled)
                                        .then_some(i + 1)
                                })
                                .collect();
                            if !self.downloading && !failed_indices.is_empty() {
                                let label = format!("🔄 Tải lại {} video lỗi", failed_indices.len());
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(label).color(Color32::WHITE).strong(),
                                        )
                                        .fill(Color32::from_rgb(200, 75, 45)),
                                    )
                                    .clicked()
                                {
                                    self.retry_items(failed_indices);
                                }
                            }
                        });
                        if self.downloading || self.overall_progress > 0.0 {
                            ui.add_space(4.0);
                            ui.add(
                                ProgressBar::new(self.overall_progress)
                                    .desired_width(ui.available_width().max(80.0))
                                    .show_percentage(),
                            );
                        }
                    });

                    ui.add_space(4.0);

                    if self.queue.is_empty() {
                        ui.centered_and_justified(|ui| {
                            ui.label(
                                RichText::new("Chưa có video nào trong hàng đợi.\nDán link vào ô phía trên rồi bấm nút Tải video để bắt đầu.")
                                    .color(palette.text_muted),
                            );
                        });
                    } else {
                        let mut single_retry: Option<usize> = None;
                        egui::ScrollArea::vertical()
                            .id_salt("queue_scroll")
                            .show(ui, |ui| {
                                for (idx, item) in self.queue.iter().enumerate() {
                                    let (badge, badge_color) = match item.state {
                                        ItemState::Pending => ("Đang chờ", palette.text_muted),
                                        ItemState::Downloading => ("Đang tải", palette.accent_text),
                                        ItemState::Done => ("Hoàn tất", palette.success_text),
                                        ItemState::Failed => ("Lỗi", palette.danger_text),
                                        ItemState::Cancelled => {
                                            ("Đã hủy", palette.warning_text)
                                        }
                                    };

                                    Frame::new()
                                        .fill(palette.pill_bg)
                                        .corner_radius(CornerRadius::same(8))
                                        .inner_margin(Margin::symmetric(10, 8))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(format!("#{}", idx + 1))
                                                        .strong()
                                                        .color(palette.text_muted),
                                                );
                                                let display_name =
                                                    item.title.as_deref().unwrap_or(&item.url);
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(display_name)
                                                            .color(palette.text_primary),
                                                    )
                                                    .truncate(),
                                                );
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        if !self.downloading
                                                            && matches!(
                                                                item.state,
                                                                ItemState::Failed
                                                                    | ItemState::Cancelled
                                                            )
                                                            && ui
                                                                .button("🔄")
                                                                .on_hover_text("Tải lại video này")
                                                                .clicked()
                                                        {
                                                            single_retry = Some(idx + 1);
                                                        }
                                                        ui.label(
                                                            RichText::new(badge)
                                                                .strong()
                                                                .size(12.5)
                                                                .color(badge_color),
                                                        );
                                                    },
                                                );
                                            });
                                            if item.state == ItemState::Downloading {
                                                ui.add_space(4.0);
                                                ui.add(
                                                    ProgressBar::new(item.progress)
                                                        .desired_width(ui.available_width().max(80.0))
                                                        .show_percentage(),
                                                );
                                            }
                                        });
                                }
                            });
                        if let Some(idx) = single_retry {
                            self.retry_items(vec![idx]);
                        }
                    }
                });
            });

        if self.rename_window_open {
            let mut open = self.rename_window_open;
            egui::Window::new("Đổi tên video hàng loạt")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .default_width(420.0)
                .show(ui.ctx(), |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 10.0);
                    ui.label("Đổi tên toàn bộ file video/nhạc trong thư mục lưu hiện tại:");
                    ui.label(
                        RichText::new(
                            "Thao tác này áp dụng cho mọi file media trong thư mục, không chỉ file vừa tải.",
                        )
                        .size(12.0)
                        .color(palette.danger_text),
                    );
                    ui.horizontal(|ui| {
                        ui.label("Tiền tố tên:");
                        ui.add_sized(
                            [240.0, 28.0],
                            TextEdit::singleline(&mut self.rename_prefix)
                                .hint_text("Ví dụ: Douyin"),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label("Bắt đầu từ số:");
                        ui.add(egui::DragValue::new(&mut self.rename_start_index).range(1..=9999));
                    });

                    let clean_prefix = cdp::sanitize_filename(&self.rename_prefix);
                    let prefix_ok = !clean_prefix.is_empty();
                    if prefix_ok {
                        ui.label(
                            RichText::new(format!(
                                "Ví dụ: {clean_prefix}_{:02}.<phần mở rộng gốc>",
                                self.rename_start_index
                            ))
                            .size(12.0)
                            .color(palette.text_muted),
                        );
                    } else {
                        ui.label(
                            RichText::new("Tiền tố không được để trống.")
                                .size(12.0)
                                .color(palette.danger_text),
                        );
                    }

                    ui.checkbox(
                        &mut self.rename_confirm,
                        "Tôi hiểu: đổi tên toàn bộ file media trong thư mục.",
                    );

                    if let Some(err) = &self.rename_error {
                        ui.label(RichText::new(err).size(12.0).color(palette.danger_text));
                    }

                    ui.horizontal(|ui| {
                        let can_apply = prefix_ok && self.rename_confirm;
                        if ui
                            .add_enabled(
                                can_apply,
                                egui::Button::new(
                                    RichText::new("Áp dụng đổi tên")
                                        .color(Color32::WHITE)
                                        .strong(),
                                )
                                .fill(palette.accent_button),
                            )
                            .clicked()
                        {
                            let dir = PathBuf::from(self.output_dir.trim());
                            match batch_rename_media_files(
                                &dir,
                                &self.rename_prefix,
                                self.rename_start_index,
                            ) {
                                Ok(count) => {
                                    self.status =
                                        format!("Đã đổi tên xong {count} file trong thư mục lưu.");
                                    self.status_tone = StatusTone::Success;
                                    self.rename_window_open = false;
                                    self.rename_confirm = false;
                                    self.rename_error = None;
                                }
                                Err(err) => {
                                    self.status = err.clone();
                                    self.status_tone = StatusTone::Error;
                                    self.rename_error = Some(err);
                                }
                            }
                        }
                        if ui.button("Đóng").clicked() {
                            self.rename_window_open = false;
                        }
                    });
                });
            self.rename_window_open = open;
        }
    }
}

fn apply_visuals(ctx: &egui::Context, dark: bool) {
    let palette = if dark {
        ThemePalette::dark()
    } else {
        ThemePalette::light()
    };
    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };

    visuals.panel_fill = palette.bg;
    visuals.window_fill = palette.card_bg;
    visuals.extreme_bg_color = palette.card_bg;
    visuals.faint_bg_color = palette.pill_bg;
    visuals.hyperlink_color = palette.accent_text;
    visuals.selection.bg_fill = palette.accent.gamma_multiply(0.25);

    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, palette.card_border);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    for widget in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = CornerRadius::same(8);
        widget.bg_stroke = Stroke::new(1.0, palette.card_border);
    }

    visuals.widgets.inactive.bg_fill = palette.card_bg;
    visuals.widgets.inactive.weak_bg_fill = palette.pill_bg;

    visuals.widgets.hovered.bg_fill = palette.pill_bg;
    visuals.widgets.hovered.weak_bg_fill = palette.pill_bg;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, palette.accent);

    visuals.widgets.active.bg_fill = palette.pill_bg;
    visuals.widgets.active.weak_bg_fill = palette.pill_bg;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, palette.accent);

    ctx.set_visuals(visuals);
}

fn card_frame(palette: &ThemePalette) -> Frame {
    Frame::new()
        .fill(palette.card_bg)
        .stroke(Stroke::new(1.0, palette.card_border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(14))
}

fn status_banner(palette: &ThemePalette, tone: StatusTone) -> Frame {
    let (fill, stroke_color) = match tone {
        StatusTone::Neutral => (palette.card_bg, palette.card_border),
        StatusTone::Info => (
            Color32::from_rgba_unmultiplied(45, 125, 220, 22),
            Color32::from_rgba_unmultiplied(45, 125, 220, 90),
        ),
        StatusTone::Success => (
            Color32::from_rgba_unmultiplied(34, 160, 90, 24),
            Color32::from_rgba_unmultiplied(34, 160, 90, 100),
        ),
        StatusTone::Warning => (
            Color32::from_rgba_unmultiplied(215, 145, 30, 24),
            Color32::from_rgba_unmultiplied(215, 145, 30, 100),
        ),
        StatusTone::Error => (
            Color32::from_rgba_unmultiplied(210, 55, 55, 24),
            Color32::from_rgba_unmultiplied(210, 55, 55, 100),
        ),
    };
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, stroke_color))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(12, 10))
}

fn main() -> eframe::Result {
    let args: Vec<String> = env::args().collect();
    if args.get(1).map(String::as_str) == Some("--apply-msi-update") {
        run_msi_update_helper(&args[2..]);
    }
    cleanup_old_exe();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([960.0, 680.0])
            .with_min_inner_size([740.0, 540.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Douyin Downloader",
        options,
        Box::new(|cc| Ok(Box::new(DownloaderApp::new(cc)))),
    )
}

fn extract_platform_urls(input: &str, platform: PlatformMode) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut urls = Vec::new();

    for token in input.split_whitespace() {
        let Some(pos) = token.find("http://").or_else(|| token.find("https://")) else {
            continue;
        };
        let candidate = token[pos..].trim_end_matches(|c: char| {
            matches!(
                c,
                ',' | '.' | ';' | ')' | ']' | '}' | '"' | '\'' | '>' | '!' | '，' | '。'
            )
        });
        let valid = match platform {
            PlatformMode::Douyin => is_douyin_url(candidate) || is_tiktok_url(candidate),
            PlatformMode::YouTube => is_youtube_url(candidate),
        };
        if valid && seen.insert(candidate.to_owned()) {
            urls.push(candidate.to_owned());
        }
    }

    urls
}

/// Extract unique Douyin URLs from raw lines or Douyin app share text.
fn extract_douyin_urls(input: &str) -> Vec<String> {
    extract_platform_urls(input, PlatformMode::Douyin)
}

fn is_youtube_url(input: &str) -> bool {
    let Some((scheme, rest)) = input.trim().split_once("://") else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return false;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority
        .rsplit('@')
        .next()
        .unwrap_or_default()
        .split(':')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();

    host == "youtube.com" || host.ends_with(".youtube.com") || host == "youtu.be"
}

fn is_tiktok_url(input: &str) -> bool {
    let Some((scheme, rest)) = input.trim().split_once("://") else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return false;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority
        .rsplit('@')
        .next()
        .unwrap_or_default()
        .split(':')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();

    host == "tiktok.com" || host.ends_with(".tiktok.com")
}

fn is_douyin_url(input: &str) -> bool {
    let Some((scheme, rest)) = input.trim().split_once("://") else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return false;
    }

    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority
        .rsplit('@')
        .next()
        .unwrap_or_default()
        .split(':')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();

    host == "douyin.com"
        || host.ends_with(".douyin.com")
        || host == "iesdouyin.com"
        || host.ends_with(".iesdouyin.com")
}

fn resolve_js_runtime_arg() -> Option<&'static str> {
    static JS_RUNTIME: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    JS_RUNTIME
        .get_or_init(|| {
            if let Ok(exe) = env::current_exe() {
                if let Some(dir) = exe.parent() {
                    let local_deno = dir.join(if cfg!(windows) { "deno.exe" } else { "deno" });
                    if local_deno.is_file() {
                        return Some(format!("deno:{}", local_deno.display()));
                    }
                }
            }
            if hidden_command("deno")
                .arg("--version")
                .output()
                .is_ok_and(|o| o.status.success())
            {
                return Some("deno".to_owned());
            }
            if hidden_command("node")
                .arg("--version")
                .output()
                .is_ok_and(|o| o.status.success())
            {
                return Some("node".to_owned());
            }
            None
        })
        .as_deref()
}

fn resolve_aria2c_program() -> Option<&'static PathBuf> {
    static ARIA2C_PATH: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    ARIA2C_PATH
        .get_or_init(|| {
            if let Ok(exe) = env::current_exe() {
                if let Some(dir) = exe.parent() {
                    let local = dir.join(if cfg!(windows) { "aria2c.exe" } else { "aria2c" });
                    if local.is_file() {
                        return Some(local);
                    }
                }
            }
            if hidden_command("aria2c")
                .arg("--version")
                .output()
                .is_ok_and(|o| o.status.success())
            {
                return Some(PathBuf::from("aria2c"));
            }
            None
        })
        .as_ref()
}

fn build_yt_dlp_args(
    url: &str,
    output_dir: &Path,
    quality: QualityPreset,
    cookie_source: CookieSource,
    cookie_file: &str,
    use_dedicated_profile: bool,
    profile_root: &Path,
    output_template: Option<&str>,
) -> Result<Vec<String>, String> {
    let url = url.trim();
    if !is_douyin_url(url) && !is_tiktok_url(url) && !is_youtube_url(url) {
        return Err("Link không phải Douyin, TikTok hoặc YouTube hợp lệ.".to_owned());
    }

    let template = output_template.unwrap_or("%(title).200B [%(id)s].%(ext)s");
    let mut args = vec![
        "--newline".to_owned(),
        "--no-playlist".to_owned(),
        "--socket-timeout".to_owned(),
        "15".to_owned(),
        "--retries".to_owned(),
        "5".to_owned(),
        "--concurrent-fragments".to_owned(),
        "8".to_owned(),
        "--paths".to_owned(),
        output_dir.to_string_lossy().into_owned(),
        "--output".to_owned(),
        template.to_owned(),
    ];

    for arg in quality.yt_dlp_args() {
        args.push((*arg).to_owned());
    }

    if let Some(js_rt) = resolve_js_runtime_arg() {
        args.push("--js-runtimes".to_owned());
        args.push(js_rt.to_owned());
    }

    if let Some(aria2c_path) = resolve_aria2c_program() {
        args.push("--downloader".to_owned());
        args.push(aria2c_path.to_string_lossy().into_owned());
        args.push("--downloader-args".to_owned());
        args.push("aria2c:-x 8 -s 8 -k 1M --connect-timeout=10 --timeout=15".to_owned());
    }

    if let Some(browser_spec) =
        yt_dlp_browser_spec(cookie_source, use_dedicated_profile, profile_root)
    {
        args.push("--cookies-from-browser".to_owned());
        args.push(browser_spec);
    } else if cookie_source == CookieSource::File && !cookie_file.is_empty() {
        args.push("--cookies".to_owned());
        args.push(cookie_file.to_owned());
    }

    // End option parsing so the URL can never be interpreted as a flag.
    args.push("--".to_owned());
    args.push(url.to_owned());
    Ok(args)
}

fn dedicated_profile_dir(profile_root: &Path, source: CookieSource) -> Option<PathBuf> {
    let browser = source.browser_arg()?;
    Some(profile_root.join(browser))
}

fn yt_dlp_browser_spec(
    source: CookieSource,
    use_dedicated_profile: bool,
    profile_root: &Path,
) -> Option<String> {
    let browser = source.browser_arg()?;
    if !use_dedicated_profile {
        return Some(browser.to_owned());
    }

    let dir = dedicated_profile_dir(profile_root, source)?;
    let profile_path = if source == CookieSource::Firefox {
        dir
    } else {
        let default_sub = dir.join("Default");
        if default_sub.exists() {
            default_sub
        } else {
            dir
        }
    };
    Some(format!("{browser}:{}", profile_path.display()))
}

fn default_cookie_source() -> CookieSource {
    for source in [
        CookieSource::Firefox,
        CookieSource::Edge,
        CookieSource::Chrome,
        CookieSource::Brave,
        CookieSource::Opera,
    ] {
        if find_installed_browser(source).is_some() {
            return source;
        }
    }
    CookieSource::None
}

fn find_installed_browser(source: CookieSource) -> Option<PathBuf> {
    let candidates = match source {
        CookieSource::Chrome => browser_candidates(&[
            ("ProgramFiles", r"Google\Chrome\Application\chrome.exe"),
            ("ProgramFiles(x86)", r"Google\Chrome\Application\chrome.exe"),
            ("LOCALAPPDATA", r"Google\Chrome\Application\chrome.exe"),
        ]),
        CookieSource::Edge => browser_candidates(&[
            (
                "ProgramFiles(x86)",
                r"Microsoft\Edge\Application\msedge.exe",
            ),
            ("ProgramFiles", r"Microsoft\Edge\Application\msedge.exe"),
        ]),
        CookieSource::Firefox => browser_candidates(&[
            ("ProgramFiles", r"Mozilla Firefox\firefox.exe"),
            ("ProgramFiles(x86)", r"Mozilla Firefox\firefox.exe"),
        ]),
        CookieSource::Brave => browser_candidates(&[
            (
                "ProgramFiles",
                r"BraveSoftware\Brave-Browser\Application\brave.exe",
            ),
            (
                "LOCALAPPDATA",
                r"BraveSoftware\Brave-Browser\Application\brave.exe",
            ),
        ]),
        CookieSource::Opera => browser_candidates(&[
            ("LOCALAPPDATA", r"Programs\Opera\opera.exe"),
            ("ProgramFiles", r"Opera\opera.exe"),
        ]),
        CookieSource::None | CookieSource::File => return None,
    };

    candidates.into_iter().find(|path| path.is_file())
}

fn find_browser_executable(source: CookieSource) -> Option<PathBuf> {
    if let Some(found) = find_installed_browser(source) {
        return Some(found);
    }

    let exe_name = match source {
        CookieSource::Chrome => "chrome",
        CookieSource::Edge => "msedge",
        CookieSource::Firefox => "firefox",
        CookieSource::Brave => "brave",
        CookieSource::Opera => "opera",
        CookieSource::None | CookieSource::File => return None,
    };
    Some(PathBuf::from(exe_name))
}

fn browser_candidates(entries: &[(&str, &str)]) -> Vec<PathBuf> {
    entries
        .iter()
        .filter_map(|(env_key, rel)| env::var_os(env_key).map(|base| PathBuf::from(base).join(rel)))
        .collect()
}

fn launch_login_browser(source: CookieSource, profile_root: &Path) -> Result<String, String> {
    let Some(profile_dir) = dedicated_profile_dir(profile_root, source) else {
        return Err("Hãy chọn một trình duyệt trước khi mở đăng nhập.".to_owned());
    };
    if let Err(err) = std::fs::create_dir_all(&profile_dir) {
        return Err(format!("Không tạo được thư mục profile: {err}"));
    }

    let Some(exe) = find_browser_executable(source) else {
        return Err("Không xác định được trình duyệt.".to_owned());
    };

    let mut command = Command::new(&exe);
    if source == CookieSource::Firefox {
        command
            .arg("-profile")
            .arg(&profile_dir)
            .arg("-no-remote")
            .arg("https://www.douyin.com");
    } else {
        command
            .arg(format!("--user-data-dir={}", profile_dir.display()))
            .arg(format!("--remote-debugging-port={}", cdp::CDP_PORT))
            .arg("--no-first-run")
            .arg("https://www.douyin.com");
    }

    command.spawn().map_err(|err| {
        format!(
            "Không mở được {} ({}). Hãy kiểm tra trình duyệt đã được cài đặt chưa: {err}",
            source.label(),
            exe.display()
        )
    })?;

    Ok(format!(
        "Đã mở {} với profile riêng tới douyin.com. Đăng nhập xong có thể giữ mở hoặc đóng trình duyệt rồi bấm Tải video.",
        source.label()
    ))
}

fn open_folder(path: &Path) -> std::io::Result<()> {
    if !path.exists() {
        std::fs::create_dir_all(path)?;
    }

    #[cfg(target_os = "windows")]
    {
        Command::new("explorer").arg(path).spawn()?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg(path).spawn()?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open").arg(path).spawn()?;
    }

    Ok(())
}

fn download_batch(
    config: DownloadConfig,
    cancel_flag: Arc<AtomicBool>,
    sender: Sender<DownloadEvent>,
) {
    let total = config.jobs.len();

    if let Err(error) = std::fs::create_dir_all(&config.output_dir) {
        let _ = sender.send(DownloadEvent::Log(format!(
            "Không tạo được thư mục lưu video: {error}"
        )));
        let _ = sender.send(DownloadEvent::Finished {
            total,
            failed: total,
            cancelled: false,
        });
        return;
    }

    let version = match hidden_command(resolve_yt_dlp_program())
        .arg("--version")
        .output()
    {
        Ok(output) if output.status.success() => {
            String::from_utf8_lossy(&output.stdout).trim().to_owned()
        }
        Ok(_) => {
            let _ = sender.send(DownloadEvent::Log(
                "Không chạy được yt-dlp. Hãy kiểm tra lại cài đặt.".to_owned(),
            ));
            let _ = sender.send(DownloadEvent::Finished {
                total,
                failed: total,
                cancelled: false,
            });
            return;
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let _ = sender.send(DownloadEvent::Log(
                "Không tìm thấy yt-dlp. Hãy cài đặt và thêm vào PATH.".to_owned(),
            ));
            let _ = sender.send(DownloadEvent::Finished {
                total,
                failed: total,
                cancelled: false,
            });
            return;
        }
        Err(error) => {
            let _ = sender.send(DownloadEvent::Log(format!(
                "Không thể khởi động yt-dlp: {error}"
            )));
            let _ = sender.send(DownloadEvent::Finished {
                total,
                failed: total,
                cancelled: false,
            });
            return;
        }
    };
    let _ = sender.send(DownloadEvent::Log(format!("yt-dlp {version}")));

    // If using a dedicated Chromium profile, connect via CDP (headless or existing login browser)
    // to export decrypted Netscape cookies.txt and enable page-extraction fallback.
    let mut cdp_guard: Option<cdp::CdpBrowserGuard> = None;
    let mut cdp_cookie_file: Option<cdp::TempCookieFile> = None;

    if config.platform == PlatformMode::Douyin
        && config.use_dedicated_profile
        && config.cookie_source.is_chromium()
        && let (Some(exe), Some(profile_dir)) = (
            find_browser_executable(config.cookie_source),
            dedicated_profile_dir(&config.profile_root, config.cookie_source),
        )
    {
        match cdp::ensure_cdp_browser(&exe, &profile_dir) {
            Ok(guard) => {
                cdp_guard = Some(guard);
                match cdp::export_douyin_cookies_via_cdp() {
                    Ok(Some(temp_cookies)) => {
                        let _ = sender.send(DownloadEvent::Log(
                            "Đã xuất cookies Douyin từ profile qua CDP.".to_owned(),
                        ));
                        cdp_cookie_file = Some(temp_cookies);
                    }
                    Ok(None) => {
                        let _ = sender.send(DownloadEvent::Log(
                                "Chưa thấy cookies Douyin trong profile; vẫn thử tải và sẵn sàng fallback qua CDP.".to_owned(),
                            ));
                    }
                    Err(err) => {
                        let _ = sender.send(DownloadEvent::Log(format!(
                            "Không xuất được cookies CDP: {err}"
                        )));
                    }
                }
            }
            Err(err) => {
                let _ = sender.send(DownloadEvent::Log(format!(
                    "Không khởi động được CDP ({err}); dùng chế độ yt-dlp thông thường."
                )));
            }
        }
    }

    let max_workers = config.download_mode.max_workers();
    let failed_count = std::sync::atomic::AtomicUsize::new(0);
    let next_index = std::sync::atomic::AtomicUsize::new(0);
    let worker_count = total.min(max_workers);

    thread::scope(|scope| {
        for _ in 0..worker_count {
            let jobs_ref = &config.jobs;
            let config_ref = &config;
            let cancel_ref = &cancel_flag;
            let sender_ref = &sender;
            let cdp_active = cdp_guard.is_some();
            let temp_cookie_path = cdp_cookie_file.as_ref().map(|f| &f.path);
            let failed_ref = &failed_count;
            let next_ref = &next_index;

            scope.spawn(move || {
                let mut completed_in_slot = 0usize;
                loop {
                    if cancel_ref.load(Ordering::Relaxed) {
                        break;
                    }

                    if completed_in_slot > 0 {
                        const COOLDOWN_SECS: u64 = 3;
                        let _ = sender_ref.send(DownloadEvent::Log(format!(
                            "Luồng nghỉ {COOLDOWN_SECS}s trước khi nhận video tiếp theo..."
                        )));
                        for _ in 0..COOLDOWN_SECS * 10 {
                            if cancel_ref.load(Ordering::Relaxed) {
                                break;
                            }
                            thread::sleep(Duration::from_millis(100));
                        }
                        if cancel_ref.load(Ordering::Relaxed) {
                            break;
                        }
                    }

                    let idx = next_ref.fetch_add(1, Ordering::Relaxed);
                    if idx >= jobs_ref.len() {
                        break;
                    }

                    let (job_index, ref url) = jobs_ref[idx];
                    let ok = download_single_url(
                        url,
                        job_index,
                        total,
                        config_ref,
                        cdp_active,
                        temp_cookie_path,
                        cancel_ref,
                        sender_ref,
                    );
                    if !ok {
                        failed_ref.fetch_add(1, Ordering::Relaxed);
                    }
                    completed_in_slot += 1;
                }
            });
        }
    });

    let cancelled = cancel_flag.load(Ordering::Relaxed);
    let failed = failed_count.load(Ordering::Relaxed);
    drop(cdp_cookie_file);
    drop(cdp_guard);

    let _ = sender.send(DownloadEvent::Finished {
        total,
        failed,
        cancelled,
    });
}

#[allow(clippy::too_many_arguments)]
fn download_single_url(
    url: &str,
    index: usize,
    total: usize,
    config: &DownloadConfig,
    cdp_active: bool,
    temp_cookie_path: Option<&PathBuf>,
    cancel_flag: &AtomicBool,
    sender: &Sender<DownloadEvent>,
) -> bool {
    let _ = sender.send(DownloadEvent::Started { index, total });
    let _ = sender.send(DownloadEvent::Log(format!("Đang tải #{index}: {url}")));

    if cdp_active && is_douyin_url(url) && !cancel_flag.load(Ordering::Relaxed) {
        let _ = sender.send(DownloadEvent::Log(format!(
            "#{index} đang trích xuất & tải bằng CDP ({} luồng)...",
            config.download_mode.parallel_chunks()
        )));
        match fallback_download_via_cdp(url, config, index, cancel_flag, sender) {
            Ok(()) => {
                let _ = sender.send(DownloadEvent::Log(format!("Tải xong #{index}: {url}")));
                let _ = sender.send(DownloadEvent::FinishedOne {
                    index,
                    total,
                    success: true,
                });
                return true;
            }
            Err(err) => {
                if cancel_flag.load(Ordering::Relaxed) {
                    let _ = sender.send(DownloadEvent::Log(format!("#{index} đã hủy.")));
                    let _ = sender.send(DownloadEvent::FinishedOne {
                        index,
                        total,
                        success: false,
                    });
                    return false;
                }
                let _ = sender.send(DownloadEvent::Log(format!(
                    "#{index} CDP lỗi ({err}), đang fallback sang yt-dlp..."
                )));
            }
        }
    }

    let (effective_cookie_source, effective_cookie_file, effective_dedicated) =
        if let Some(path) = temp_cookie_path {
            (
                CookieSource::File,
                path.to_string_lossy().into_owned(),
                false,
            )
        } else {
            (
                config.cookie_source,
                config.cookie_file.clone(),
                config.use_dedicated_profile,
            )
        };

    let output_template = config.order_prefix.as_ref().map(|prefix| {
        let seq = config.order_start_index + index - 1;
        format!("{prefix}_{seq:02}.%(ext)s")
    });

    let args = match build_yt_dlp_args(
        url,
        &config.output_dir,
        config.quality,
        effective_cookie_source,
        &effective_cookie_file,
        effective_dedicated,
        &config.profile_root,
        output_template.as_deref(),
    ) {
        Ok(args) => args,
        Err(error) => {
            let _ = sender.send(DownloadEvent::Log(format!("#{index} {error}")));
            let _ = sender.send(DownloadEvent::FinishedOne {
                index,
                total,
                success: false,
            });
            return false;
        }
    };

    let mut command = hidden_command(resolve_yt_dlp_program());
    command
        .args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            let _ = sender.send(DownloadEvent::Log(format!(
                "#{index} không thể khởi động yt-dlp: {error}"
            )));
            let _ = sender.send(DownloadEvent::FinishedOne {
                index,
                total,
                success: false,
            });
            return false;
        }
    };

    let stdout_reader = child
        .stdout
        .take()
        .map(|pipe| forward_lines(pipe, index, sender.clone()));
    let stderr_reader = child
        .stderr
        .take()
        .map(|pipe| forward_lines(pipe, index, sender.clone()));

    let result = loop {
        if cancel_flag.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }

        match child.try_wait() {
            Ok(Some(status)) => break Some(Ok(status)),
            Ok(None) => thread::sleep(Duration::from_millis(100)),
            Err(error) => break Some(Err(error)),
        }
    };

    let mut collected_lines = Vec::new();
    if let Some(reader) = stdout_reader
        && let Ok(lines) = reader.join()
    {
        collected_lines.extend(lines);
    }
    if let Some(reader) = stderr_reader
        && let Ok(lines) = reader.join()
    {
        collected_lines.extend(lines);
    }

    let Some(result) = result else {
        let _ = sender.send(DownloadEvent::Log(format!("#{index} đã hủy.")));
        return false;
    };

    let success = match result {
        Ok(status) if status.success() => true,
        Ok(status) => {
            let _ = sender.send(DownloadEvent::Log(format!(
                "#{index} yt-dlp thất bại, mã thoát {}.",
                status.code().unwrap_or(1)
            )));
            false
        }
        Err(error) => {
            let _ = sender.send(DownloadEvent::Log(format!(
                "#{index} lỗi khi đợi tiến trình tải: {error}"
            )));
            false
        }
    };

    if success {
        let _ = sender.send(DownloadEvent::Log(format!("Tải xong #{index}: {url}")));
    }
    let _ = sender.send(DownloadEvent::FinishedOne {
        index,
        total,
        success,
    });
    success
}

fn fallback_download_via_cdp(
    url: &str,
    config: &DownloadConfig,
    item_index: usize,
    cancel_flag: &AtomicBool,
    sender: &Sender<DownloadEvent>,
) -> Result<(), String> {
    let page = cdp::extract_douyin_page_via_cdp(url, cancel_flag)?;
    let title = if let Some(prefix) = &config.order_prefix {
        let seq = config.order_start_index + item_index - 1;
        format!("{prefix}_{seq:02}")
    } else {
        cdp::sanitize_filename(&page.title)
    };
    let _ = sender.send(DownloadEvent::ItemTitle {
        index: item_index,
        title: title.clone(),
    });
    let _ = sender.send(DownloadEvent::Log(format!(
        "CDP đã trích xuất luồng video: {title}"
    )));

    let pid = std::process::id();
    let temp_dir = std::env::temp_dir();
    let temp_video = temp_dir.join(format!("ytd-cdp-video-{pid}-{item_index}.mp4"));
    let temp_audio = temp_dir.join(format!("ytd-cdp-audio-{pid}-{item_index}.m4a"));

    struct TempCleanup(Vec<PathBuf>);
    impl Drop for TempCleanup {
        fn drop(&mut self) {
            for p in &self.0 {
                let _ = std::fs::remove_file(p);
            }
        }
    }
    let _cleanup = TempCleanup(vec![temp_video.clone(), temp_audio.clone()]);

    cdp::download_stream_to_file(
        &page.media_url,
        url,
        &page.user_agent,
        &temp_video,
        config.download_mode.parallel_chunks(),
        cancel_flag,
        |pct| {
            let scaled = if page.audio_url.is_empty() {
                pct * 0.95
            } else {
                pct * 0.70
            };
            let _ = sender.send(DownloadEvent::ItemProgress {
                index: item_index,
                percent: scaled,
            });
        },
    )?;

    let has_audio = !page.audio_url.is_empty();
    if has_audio {
        cdp::download_stream_to_file(
            &page.audio_url,
            url,
            &page.user_agent,
            &temp_audio,
            config.download_mode.parallel_chunks(),
            cancel_flag,
            |pct| {
                let _ = sender.send(DownloadEvent::ItemProgress {
                    index: item_index,
                    percent: 70.0 + pct * 0.25,
                });
            },
        )?;
    }

    if config.quality == QualityPreset::AudioMp3 {
        let output_path = cdp::unique_output_path(&config.output_dir, &title, "mp3");
        let input_path = if has_audio { &temp_audio } else { &temp_video };
        let status = hidden_command("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
            .arg(input_path)
            .args(["-vn", "-acodec", "libmp3lame"])
            .arg(&output_path)
            .status();
        cdp::check_io_result(status, "ffmpeg (xuất MP3)")?;
        return Ok(());
    }

    let output_path = cdp::unique_output_path(&config.output_dir, &title, "mp4");
    if has_audio {
        let status = hidden_command("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
            .arg(&temp_video)
            .arg("-i")
            .arg(&temp_audio)
            .args([
                "-map",
                "0:v:0",
                "-map",
                "1:a:0?",
                "-c",
                "copy",
                "-movflags",
                "+faststart",
            ])
            .arg(&output_path)
            .status();
        cdp::check_io_result(status, "ffmpeg (ghép video+audio)")?;
    } else {
        std::fs::copy(&temp_video, &output_path)
            .map_err(|e| format!("Không lưu được file video: {e}"))?;
    }

    Ok(())
}

fn forward_lines<R: Read + Send + 'static>(
    pipe: R,
    item_index: usize,
    sender: Sender<DownloadEvent>,
) -> thread::JoinHandle<Vec<String>> {
    thread::spawn(move || {
        let mut collected = Vec::new();
        for line in BufReader::new(pipe).lines() {
            match line {
                Ok(line) if !line.trim().is_empty() => {
                    if let Some(percent) = extract_percent(&line) {
                        let _ = sender.send(DownloadEvent::ItemProgress {
                            index: item_index,
                            percent,
                        });
                    }
                    if let Some(title) = extract_filename_from_log(&line) {
                        let _ = sender.send(DownloadEvent::ItemTitle {
                            index: item_index,
                            title,
                        });
                    }
                    if let Some(hint) = diagnose_error_hint(&line) {
                        let _ = sender.send(DownloadEvent::ErrorHint(hint.to_owned()));
                    }
                    collected.push(line.clone());
                    let _ = sender.send(DownloadEvent::Log(line));
                }
                Ok(_) => {}
                Err(error) => {
                    let _ = sender.send(DownloadEvent::Log(format!(
                        "Không đọc được nhật ký tiến trình: {error}"
                    )));
                    break;
                }
            }
        }
        collected
    })
}

fn extract_filename_from_log(line: &str) -> Option<String> {
    let raw_path = if let Some(rest) = line.strip_prefix("[download] Destination: ") {
        rest.trim()
    } else if let Some(rest) = line.strip_prefix("[Merger] Merging formats into \"") {
        rest.trim_end_matches('"').trim()
    } else {
        let rest = line.strip_prefix("[download] ")?;
        rest.strip_suffix(" has already been downloaded")?.trim()
    };

    Path::new(raw_path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
}

fn diagnose_error_hint(line: &str) -> Option<&'static str> {
    if line.contains("Fresh cookies") || line.contains("HTTP Error 403") {
        return Some(
            "Douyin yêu cầu cookies mới (không cần đăng nhập). Hãy mở douyin.com trên trình duyệt rồi chọn trình duyệt đó ở mục Cookies, hoặc dùng file cookies.txt.",
        );
    }
    if line.contains("Could not copy")
        || line.contains("cookie database")
        || line.contains("DPAPI")
        || line.contains("App-Bound")
    {
        return Some(
            "Không đọc được cookies từ trình duyệt đang mở. Hãy đóng trình duyệt đó rồi thử lại, dùng Firefox, hoặc xuất file cookies.txt.",
        );
    }
    None
}

fn extract_percent(line: &str) -> Option<f32> {
    let percent_index = line.find('%')?;
    let prefix = &line[..percent_index];
    let start = prefix
        .rfind(|character: char| !(character.is_ascii_digit() || character == '.'))
        .map_or(0, |index| index + 1);
    let value = prefix[start..].parse::<f32>().ok()?;
    (0.0..=100.0).contains(&value).then_some(value)
}

fn batch_rename_media_files(dir: &Path, prefix: &str, start_index: usize) -> Result<usize, String> {
    if !dir.is_dir() {
        return Err("Thư mục lưu chưa tồn tại.".to_owned());
    }
    let clean_prefix = cdp::sanitize_filename(prefix);
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("Không đọc được thư mục lưu: {e}"))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| {
                        matches!(
                            ext.to_ascii_lowercase().as_str(),
                            "mp4" | "mp3" | "mkv" | "webm" | "mov" | "m4a"
                        )
                    })
        })
        .collect();

    files.sort();
    if files.is_empty() {
        return Err("Không tìm thấy file video/nhạc nào trong thư mục lưu.".to_owned());
    }

    let mut renamed = 0usize;
    let mut seq = start_index;
    for path in files {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("mp4");
        let mut target = dir.join(format!("{clean_prefix}_{seq:02}.{ext}"));
        while target.exists() && target != path {
            seq += 1;
            target = dir.join(format!("{clean_prefix}_{seq:02}.{ext}"));
        }
        if target != path {
            std::fs::rename(&path, &target)
                .map_err(|e| format!("Lỗi đổi tên {}: {e}", path.display()))?;
            renamed += 1;
        }
        seq += 1;
    }

    Ok(renamed)
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct AppSettings {
    output_dir: Option<String>,
}

fn app_settings_path() -> PathBuf {
    if let Some(appdata) = env::var_os("APPDATA") {
        return PathBuf::from(appdata).join("douyin-dl").join("settings.json");
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            return dir.join("settings.json");
        }
    }
    PathBuf::from("settings.json")
}

fn load_app_settings() -> AppSettings {
    let path = app_settings_path();
    let Ok(text) = std::fs::read_to_string(path) else {
        return AppSettings::default();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

fn save_app_settings(settings: &AppSettings) {
    let path = app_settings_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(settings) {
        let _ = std::fs::write(path, json);
    }
}

fn format_elapsed(d: Duration) -> String {
    let total_secs = d.as_secs();
    if total_secs < 60 {
        format!("{:.1}s", d.as_secs_f32())
    } else {
        let mins = total_secs / 60;
        let secs = total_secs % 60;
        format!("{mins}m {secs:02}s")
    }
}

fn cleanup_old_exe() {
    if let Ok(exe) = env::current_exe() {
        let old = exe.with_extension("exe.old");
        if old.exists() {
            let _ = std::fs::remove_file(old);
        }
    }
}

fn check_app_update(sender: Sender<DownloadEvent>) {
    if APP_GITHUB_REPO.trim().is_empty() {
        return;
    }
    let url = format!("https://api.github.com/repos/{APP_GITHUB_REPO}/releases/latest");
    let Ok(mut resp) = ureq::get(&url).header("User-Agent", "douyin-dl").call() else {
        return;
    };
    let Ok(text) = resp.body_mut().read_to_string() else {
        return;
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else {
        return;
    };
    let Some(tag) = json
        .get("tag_name")
        .and_then(serde_json::Value::as_str)
        .map(|s| s.trim().trim_start_matches('v').to_owned())
    else {
        return;
    };
    let current = env!("CARGO_PKG_VERSION");
    if !is_newer_version(current, &tag) {
        return;
    }

    let Some((url, expected_sha256, size)) = find_msi_update_asset(&json) else {
        return;
    };
    let _ = sender.send(DownloadEvent::AppUpdateStatus {
        latest: Some(tag),
        download_url: Some(url),
        expected_sha256: Some(expected_sha256),
        size: Some(size),
    });
}

fn find_msi_update_asset(json: &serde_json::Value) -> Option<(String, String, u64)> {
    json.get("assets")
        .and_then(serde_json::Value::as_array)
        .and_then(|assets| {
            assets.iter().find_map(|asset| {
                let name = asset.get("name")?.as_str()?;
                let lower = name.to_ascii_lowercase();
                if !lower.ends_with(".msi")
                    || !(lower.contains("x64")
                        || lower.contains("amd64")
                        || lower.contains("x86_64"))
                    || !lower.contains("windows")
                {
                    return None;
                }
                let url = asset.get("browser_download_url")?.as_str()?.to_owned();
                let digest = asset
                    .get("digest")?
                    .as_str()?
                    .strip_prefix("sha256:")?
                    .to_ascii_lowercase();
                if digest.len() != 64 || !digest.chars().all(|c| c.is_ascii_hexdigit()) {
                    return None;
                }
                let size = asset.get("size")?.as_u64()?;
                if size == 0 {
                    return None;
                }
                Some((url, digest, size))
            })
        })
}

fn run_msi_update(
    download_url: &str,
    expected_sha256: Option<String>,
    expected_size: Option<u64>,
    sender: Sender<DownloadEvent>,
) {
    let fail = |message: String| {
        let _ = sender.send(DownloadEvent::AppUpdateFinished {
            success: false,
            message,
        });
    };
    let Some(expected_sha256) = expected_sha256
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| value.len() == 64 && value.chars().all(|c| c.is_ascii_hexdigit()))
    else {
        fail("Bản cập nhật thiếu SHA-256; đã hủy để an toàn.".to_owned());
        return;
    };
    let Some(expected_size) = expected_size.filter(|size| *size > 0) else {
        fail("Bản cập nhật thiếu kích thước; đã hủy để an toàn.".to_owned());
        return;
    };

    let exe_path = match env::current_exe() {
        Ok(path) => path,
        Err(error) => {
            fail(format!("Không xác định được đường dẫn app: {error}"));
            return;
        }
    };
    let msi_path = env::temp_dir().join("douyin-dl-update.msi");
    let _ = std::fs::remove_file(&msi_path);

    let mut response = match ureq::get(download_url)
        .header("User-Agent", "douyin-dl")
        .call()
    {
        Ok(response) => response,
        Err(error) => {
            fail(format!("Không tải được bản cập nhật: {error}"));
            return;
        }
    };

    let mut file = match std::fs::File::create(&msi_path) {
        Ok(file) => file,
        Err(error) => {
            fail(format!("Không tạo được file tạm: {error}"));
            return;
        }
    };

    let mut hasher = Sha256::new();
    let mut reader = response.body_mut().as_reader();
    let mut buffer = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let read = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) => {
                drop(file);
                let _ = std::fs::remove_file(&msi_path);
                fail(format!("Lỗi tải file cập nhật: {error}"));
                return;
            }
        };
        total = total.saturating_add(read as u64);
        if total > expected_size {
            drop(file);
            let _ = std::fs::remove_file(&msi_path);
            fail("File cập nhật lớn hơn kích thước công bố; đã hủy.".to_owned());
            return;
        }
        hasher.update(&buffer[..read]);
        if let Err(error) = file.write_all(&buffer[..read]) {
            drop(file);
            let _ = std::fs::remove_file(&msi_path);
            fail(format!("Lỗi ghi file cập nhật: {error}"));
            return;
        }
    }
    drop(file);

    if total != expected_size {
        let _ = std::fs::remove_file(&msi_path);
        fail("File cập nhật không đúng kích thước công bố; đã hủy.".to_owned());
        return;
    }
    let actual_sha256 = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    if actual_sha256 != expected_sha256 {
        let _ = std::fs::remove_file(&msi_path);
        fail("SHA-256 của bản cập nhật không khớp; đã hủy.".to_owned());
        return;
    }

    let helper = env::temp_dir().join(format!("douyin-dl-updater-{}.exe", std::process::id()));
    let _ = std::fs::remove_file(&helper);
    if let Err(error) = std::fs::copy(&exe_path, &helper) {
        let _ = std::fs::remove_file(&msi_path);
        fail(format!("Không tạo được tiến trình cập nhật: {error}"));
        return;
    }

    let target = msi_install_exe();
    let spawned = hidden_command(&helper)
        .arg("--apply-msi-update")
        .arg(&msi_path)
        .arg(&expected_sha256)
        .arg(expected_size.to_string())
        .arg(std::process::id().to_string())
        .arg(&target)
        .spawn();
    if let Err(error) = spawned {
        let _ = std::fs::remove_file(&helper);
        let _ = std::fs::remove_file(&msi_path);
        fail(format!("Không chạy được tiến trình cập nhật: {error}"));
        return;
    }

    std::process::exit(0);
}

fn msi_install_exe() -> PathBuf {
    env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join("Douyin Downloader")
        .join("douyin-dl.exe")
}

fn process_running(pid: u32) -> bool {
    hidden_command("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH"])
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).contains(&pid.to_string()))
        .unwrap_or(false)
}

fn run_msi_update_helper(args: &[String]) -> ! {
    if args.len() < 5 {
        std::process::exit(2);
    }
    let msi = PathBuf::from(&args[0]);
    let expected_sha256 = args[1].trim().to_ascii_lowercase();
    let Some(expected_size) = args[2].parse::<u64>().ok().filter(|size| *size > 0) else {
        std::process::exit(2);
    };
    let Some(parent_pid) = args[3].parse::<u32>().ok() else {
        std::process::exit(2);
    };
    let target = PathBuf::from(&args[4]);

    for _ in 0..600 {
        if !process_running(parent_pid) {
            break;
        }
        thread::sleep(Duration::from_millis(200));
    }

    let verified = std::fs::read(&msi)
        .ok()
        .filter(|bytes| bytes.len() as u64 == expected_size)
        .map(|bytes| {
            Sha256::digest(&bytes)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        })
        .is_some_and(|actual| actual == expected_sha256);
    if !verified {
        std::process::exit(3);
    }

    let status = Command::new("msiexec.exe")
        .arg("/i")
        .arg(&msi)
        .arg("/passive")
        .arg("/norestart")
        .status();
    let success = matches!(
        status.map(|status| status.code()),
        Ok(Some(0)) | Ok(Some(3010)) | Ok(Some(1641))
    );
    if success && target.is_file() {
        let _ = Command::new(&target).spawn();
    }
    let _ = std::fs::remove_file(&msi);
    if let Ok(self_path) = env::current_exe() {
        let _ = hidden_command("cmd")
            .args([
                "/c",
                &format!(
                    "ping -n 3 127.0.0.1 >nul & del /f /q \"{}\"",
                    self_path.display()
                ),
            ])
            .spawn();
    }
    std::process::exit(if success { 0 } else { 4 });
}

fn check_yt_dlp_update(sender: Sender<DownloadEvent>) {
    let local = hidden_command(resolve_yt_dlp_program())
        .arg("--version")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .filter(|s| !s.is_empty());

    let latest = fetch_latest_yt_dlp_tag();
    let update_available = match (&local, &latest) {
        (Some(l), Some(r)) => is_newer_version(l, r),
        _ => false,
    };

    let _ = sender.send(DownloadEvent::YtDlpStatus {
        local,
        latest,
        update_available,
    });
}

fn fetch_latest_yt_dlp_tag() -> Option<String> {
    let mut resp = ureq::get("https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest")
        .header("User-Agent", "douyin-dl")
        .call()
        .ok()?;
    let text = resp.body_mut().read_to_string().ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    json.get("tag_name")
        .and_then(serde_json::Value::as_str)
        .map(|s| s.trim().trim_start_matches('v').to_owned())
        .filter(|s| !s.is_empty())
}

fn parse_version(value: &str) -> Option<(u64, u64, u64)> {
    let core = value.trim().trim_start_matches(['v', 'V']);
    let core = core.split(['-', '+']).next().unwrap_or(core);
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

fn is_newer_version(local: &str, latest: &str) -> bool {
    match (parse_version(local), parse_version(latest)) {
        (Some(local), Some(latest)) => latest > local,
        _ => false,
    }
}

fn local_yt_dlp_path() -> PathBuf {
    let file_name = if cfg!(windows) {
        "yt-dlp.exe"
    } else {
        "yt-dlp"
    };
    env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(file_name)))
        .unwrap_or_else(|| PathBuf::from(file_name))
}

fn resolve_yt_dlp_program() -> PathBuf {
    let local = local_yt_dlp_path();
    if local.is_file() {
        return local;
    }
    PathBuf::from("yt-dlp")
}

fn download_standalone_yt_dlp(dest: &Path) -> Result<(), String> {
    let url = if cfg!(windows) {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe"
    } else {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp"
    };
    let mut resp = ureq::get(url)
        .header("User-Agent", "douyin-dl")
        .call()
        .map_err(|e| format!("Không tải được yt-dlp từ GitHub: {e}"))?;

    if let Some(parent) = dest.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp_path = dest.with_extension("tmp");
    let mut file = std::fs::File::create(&tmp_path)
        .map_err(|e| format!("Không tạo được file tạm yt-dlp: {e}"))?;
    let mut reader = resp.body_mut().as_reader();
    std::io::copy(&mut reader, &mut file).map_err(|e| format!("Lỗi ghi file yt-dlp: {e}"))?;
    use std::io::Write;
    file.flush()
        .map_err(|e| format!("Lỗi lưu file yt-dlp: {e}"))?;
    drop(file);

    std::fs::rename(&tmp_path, dest)
        .map_err(|e| format!("Không thể lưu yt-dlp vào {}: {e}", dest.display()))?;
    Ok(())
}

fn run_yt_dlp_update(sender: Sender<DownloadEvent>) {
    let program = resolve_yt_dlp_program();
    let _ = sender.send(DownloadEvent::Log(format!(
        "Đang chạy {} -U...",
        program.display()
    )));
    let output = hidden_command(&program).arg("-U").output();
    let mut needs_pip_fallback = false;
    let mut succeeded = false;

    match output {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            for line in stdout.lines().chain(stderr.lines()) {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    if trimmed.contains("installed yt-dlp with pip")
                        || trimmed.contains("wheel from PyPi")
                    {
                        needs_pip_fallback = true;
                    }
                    let _ = sender.send(DownloadEvent::Log(trimmed.to_owned()));
                }
            }
            succeeded = out.status.success();
        }
        Err(err) => {
            let _ = sender.send(DownloadEvent::Log(format!(
                "Không chạy được yt-dlp -U: {err}"
            )));
        }
    }

    if !succeeded && needs_pip_fallback {
        let _ = sender.send(DownloadEvent::Log(
            "Đang thử cập nhật bằng pip install -U yt-dlp...".to_owned(),
        ));
        let pip_res = hidden_command("python")
            .args(["-m", "pip", "install", "-U", "yt-dlp"])
            .output()
            .or_else(|_| {
                hidden_command("pip")
                    .args(["install", "-U", "yt-dlp"])
                    .output()
            });

        if let Ok(out) = pip_res {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            for line in stdout.lines().chain(stderr.lines()) {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    let _ = sender.send(DownloadEvent::Log(trimmed.to_owned()));
                }
            }
            succeeded = out.status.success();
        }
    }

    if !succeeded {
        let dest = local_yt_dlp_path();
        let _ = sender.send(DownloadEvent::Log(format!(
            "Đang tải bản yt-dlp độc lập về {}...",
            dest.display()
        )));
        match download_standalone_yt_dlp(&dest) {
            Ok(()) => {
                let _ = sender.send(DownloadEvent::Log(
                    "Đã tải xong bản yt-dlp độc lập.".to_owned(),
                ));
                succeeded = true;
            }
            Err(err) => {
                let _ = sender.send(DownloadEvent::Log(err));
            }
        }
    }

    let new_version = hidden_command(resolve_yt_dlp_program())
        .arg("--version")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .filter(|s| !s.is_empty());

    let _ = sender.send(DownloadEvent::YtDlpUpdateFinished {
        success: succeeded,
        new_version,
    });
}

fn random_cooldown_seconds(min_secs: u64, max_secs: u64) -> u64 {
    if max_secs <= min_secs {
        return min_secs;
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as u64)
        .unwrap_or(0);
    min_secs + (nanos % (max_secs - min_secs + 1))
}

fn hidden_command<S: AsRef<std::ffi::OsStr>>(program: S) -> Command {
    let mut command = Command::new(program);

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_urls_from_share_text_and_deduplicates() {
        let input = "\
            4.89 复制打开抖音，看看【测试】 https://v.douyin.com/iRNBho6U/ 复制此链接\n\
            https://www.douyin.com/video/7123456789012345678,\n\
            https://v.douyin.com/iRNBho6U/\n\
            https://www.iesdouyin.com/share/video/12345/\n\
            https://example.com/not-douyin\n";

        let urls = extract_douyin_urls(input);
        assert_eq!(
            urls,
            vec![
                "https://v.douyin.com/iRNBho6U/",
                "https://www.douyin.com/video/7123456789012345678",
                "https://www.iesdouyin.com/share/video/12345/",
            ]
        );
    }

    #[test]
    fn parses_progress_percent() {
        assert_eq!(
            extract_percent("[download]  42.5% of   12.34MiB at  2.00MiB/s ETA 00:04"),
            Some(42.5)
        );
        assert_eq!(extract_percent("[download] 100% of 10.00MiB"), Some(100.0));
        assert_eq!(extract_percent("no progress here"), None);
    }

    #[test]
    fn extracts_filename_from_yt_dlp_logs() {
        assert_eq!(
            extract_filename_from_log(
                "[download] Destination: D:\\Tool\\downloads\\Video Test [12345].mp4"
            ),
            Some("Video Test [12345].mp4".to_owned())
        );
        assert_eq!(
            extract_filename_from_log(
                "[Merger] Merging formats into \"D:\\Tool\\downloads\\Merged [999].mp4\""
            ),
            Some("Merged [999].mp4".to_owned())
        );
        assert_eq!(
            extract_filename_from_log(
                "[download] D:\\Tool\\downloads\\Existing [111].mp4 has already been downloaded"
            ),
            Some("Existing [111].mp4".to_owned())
        );
        assert_eq!(extract_filename_from_log("[info] Extracting URL"), None);
    }

    #[test]
    fn builds_yt_dlp_args_with_quality_and_cookies() {
        let args = build_yt_dlp_args(
            "https://v.douyin.com/abc/",
            Path::new("D:\\Videos"),
            QualityPreset::AudioMp3,
            CookieSource::Chrome,
            "",
            false,
            Path::new("D:\\Tool\\douyin-profile"),
            Some("Douyin_01.%(ext)s"),
        )
        .expect("valid douyin url");

        assert!(args.contains(&"Douyin_01.%(ext)s".to_owned()));

        assert!(args.contains(&"-x".to_owned()));
        assert!(args.contains(&"--audio-format".to_owned()));
        assert!(args.contains(&"mp3".to_owned()));
        assert!(args.contains(&"--cookies-from-browser".to_owned()));
        assert!(args.contains(&"chrome".to_owned()));
        assert_eq!(
            args.last().map(String::as_str),
            Some("https://v.douyin.com/abc/")
        );
        assert_eq!(
            args.get(args.len() - 2).map(String::as_str),
            Some("--"),
            "URL phải nằm sau dấu kết thúc option"
        );
    }

    #[test]
    fn trims_url_before_passing_to_yt_dlp() {
        let args = build_yt_dlp_args(
            "  https://v.douyin.com/abc/  ",
            Path::new("D:\\Videos"),
            QualityPreset::BestMp4,
            CookieSource::None,
            "",
            false,
            Path::new("D:\\Tool\\douyin-profile"),
            None,
        )
        .expect("valid douyin url");

        assert_eq!(
            args.last().map(String::as_str),
            Some("https://v.douyin.com/abc/")
        );
    }

    #[test]
    fn rejects_non_douyin_url_before_building_args() {
        let error = build_yt_dlp_args(
            "--exec=calc",
            Path::new("D:\\Videos"),
            QualityPreset::BestMp4,
            CookieSource::None,
            "",
            false,
            Path::new("D:\\Tool\\douyin-profile"),
            None,
        )
        .expect_err("input bắt đầu bằng dấu gạch phải bị từ chối");

        assert!(error.contains("Douyin"));
    }

    #[test]
    fn validates_douyin_hosts_and_rejects_lookalikes() {
        for valid in [
            "https://v.douyin.com/abc/",
            "https://www.douyin.com/video/7123456789012345678",
            "http://douyin.com/video/1",
            "https://douyin.com:443/video/1",
            "https://www.iesdouyin.com/share/video/12345/",
        ] {
            assert!(is_douyin_url(valid), "phải chấp nhận: {valid}");
        }

        for invalid in [
            "",
            "--exec=calc",
            "https://douyin.com.evil.com/video/1",
            "https://evil.com/?next=https://douyin.com",
            "ftp://douyin.com/video/1",
            "https://notdouyin.com/video/1",
        ] {
            assert!(!is_douyin_url(invalid), "phải từ chối: {invalid}");
        }
    }

    #[test]
    fn builds_dedicated_profile_browser_spec() {
        let spec = yt_dlp_browser_spec(
            CookieSource::Firefox,
            true,
            Path::new("D:\\Tool\\douyin-profile"),
        );
        assert_eq!(
            spec.as_deref(),
            Some("firefox:D:\\Tool\\douyin-profile\\firefox")
        );
    }

    #[test]
    fn diagnoses_douyin_cookie_and_browser_errors() {
        let cookie_msg = diagnose_error_hint(
            "ERROR: [Douyin] 7674090608729787654: Fresh cookies (not necessarily logged in) are needed",
        );
        assert!(cookie_msg.is_some());

        let dpapi_msg = diagnose_error_hint("ERROR: Could not copy Chrome cookie database");
        assert!(dpapi_msg.is_some());

        assert_eq!(diagnose_error_hint("[Douyin] Extracting URL"), None);
    }

    #[test]
    fn formats_netscape_cookies_and_filters_domains() {
        assert!(cdp::is_relevant_douyin_domain(".douyin.com"));
        assert!(cdp::is_relevant_douyin_domain("www.iesdouyin.com"));
        assert!(!cdp::is_relevant_douyin_domain(".google.com"));

        let cookie = cdp::CdpCookie {
            domain: ".douyin.com".to_owned(),
            path: "/".to_owned(),
            secure: true,
            http_only: true,
            expires: 1_800_000_000.0,
            name: "ttwid".to_owned(),
            value: "abc123".to_owned(),
        };
        assert_eq!(
            cdp::netscape_cookie_line(&cookie),
            "#HttpOnly_.douyin.com\tTRUE\t/\tTRUE\t1800000000\tttwid\tabc123"
        );
        assert_eq!(cdp::sanitize_filename("a/b:c*d?"), "a_b_c_d_");
    }

    #[test]
    fn rejects_html_or_json_in_media_header() {
        let dir = std::env::temp_dir();
        let html_file = dir.join("ytd-test-html-check.tmp");
        std::fs::write(&html_file, "<!DOCTYPE html><html></html>").unwrap();
        assert!(cdp::validate_media_file_header(&html_file).is_err());
        let _ = std::fs::remove_file(&html_file);

        let mp4_file = dir.join("ytd-test-mp4-check.tmp");
        std::fs::write(&mp4_file, b"\x00\x00\x00\x18ftypmp42\x00\x00\x00\x00").unwrap();
        assert!(cdp::validate_media_file_header(&mp4_file).is_ok());
        let _ = std::fs::remove_file(&mp4_file);
    }

    #[test]
    fn generates_cooldown_within_expected_range() {
        for _ in 0..20 {
            let secs = random_cooldown_seconds(10, 20);
            assert!((10..=20).contains(&secs));
        }
    }

    #[test]
    fn msi_update_asset_requires_windows_x64_digest_and_size() {
        let json = serde_json::json!({"assets": [
            {"name": "notes.txt", "size": 1},
            {"name": "Douyin-DL-windows-x64-0.1.3.msi", "browser_download_url": "https://example/msi", "digest": format!("sha256:{}", "a".repeat(64)), "size": 42u64},
            {"name": "douyin-dl.exe", "browser_download_url": "https://example/exe", "digest": format!("sha256:{}", "a".repeat(64)), "size": 42u64}
        ]});
        let (url, sha256, size) = find_msi_update_asset(&json).unwrap();
        assert_eq!(url, "https://example/msi");
        assert_eq!(sha256.len(), 64);
        assert_eq!(size, 42);
        assert!(
            find_msi_update_asset(&serde_json::json!({"assets": [
                {"name": "Douyin-DL-windows-x64-0.1.3.msi"}
            ]}))
            .is_none()
        );
    }

    #[test]
    fn detects_newer_yt_dlp_version() {
        assert!(is_newer_version("2026.10.26", "2026.11.15"));
        assert!(!is_newer_version("2026.10.26", "2026.10.26"));
        assert!(!is_newer_version("2026.11.15", "2026.10.26"));
    }
}
