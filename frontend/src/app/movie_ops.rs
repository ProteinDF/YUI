//! アニメーションの書き出し（File → Export Animation...）を、1 枚ずつ順に進める。
//!
//! フレームごとに、UI のスレッドで「描くものの準備」（視点を決める、再生のフレームを表示する、
//! `offscreen_primitive_with`）をして、描画と PNG の書き出しは非同期で行う。終わったら、次のフレームへ進む。
//! 途中で取り消せる。進行中は、ウィンドウを操作しないこと（再生のフレームの書き出しは、アプリの表示を
//! 実際にフレームへ動かして描くため）。分子表面は、視点の回転では今のものを入れ、再生のフレームの書き出しでは、
//! フレームごとに、そのフレームの原子で、描く直前に作る（`SurfaceWork`。作る処理は描画と同じスレッドで行う）。

use std::path::PathBuf;

use crate::zip_store::ZipEntry;

use iced::Task;

use super::{Message, Yui};
use crate::i18n::status::Status;
use crate::movie_export::{
    MovieDialogAction, MovieOptions, MovieSource, SharedRenderer, SurfaceWork, camera_for_frame,
    even_size, frame_file_name,
};
use crate::status_bar::StatusMessage;
use yui_core::state::CameraState;

/// 進行中の書き出し
pub(crate) struct MovieJob {
    pub options: MovieOptions,
    /// 書き出すフレームの数
    pub total: usize,
    /// 次に描くフレーム（0 始まり）
    pub next: usize,
    /// 画像の大きさ（偶数）
    pub size: (u32, u32),
    /// 書き出しを始めたときの視点
    pub base_camera: CameraState,
    /// 書き出しを始めたときに表示していたフレーム（再生のフレームの書き出しが終わったら戻す）
    pub restore_frame: Option<usize>,
    pub dir: Option<PathBuf>,
    /// フォルダに書かず、PNG をメモリに溜めて、終わったら zip にする（ブラウザ版）
    pub to_memory: bool,
    /// メモリに溜めた PNG（`to_memory` のとき）と、その合計の大きさ（バイト）
    pub frames: Vec<ZipEntry>,
    pub bytes_kept: usize,
    pub renderer: Option<SharedRenderer>,
    /// 動きのファイルの書き出しで、読み込んだ動き（`options.source` が `Motion` のとき）
    pub motion: Option<std::sync::Arc<crate::motion::Motion>>,
    /// `set` の手順がある動きで、書き出しを始める前の表現（終わったら、これに戻す）
    pub base_reps: Option<Vec<yui_core::representation::Representation>>,
    /// 再生のフレームの書き出しで、分子表面の表現があるときの、頂点の色の情報
    pub surface_ctx: Option<std::sync::Arc<crate::surface_render::SurfaceColorContext>>,
}

impl MovieJob {
    /// モデルや軌跡のフレームを進めながら描く書き出しか（再生のフレーム、またはフレームを進める動き）
    fn uses_frames(&self) -> bool {
        self.options.source == MovieSource::Playback
            || self.motion.as_ref().is_some_and(|m| m.uses_frames())
    }
}

/// 1 枚ぶんの依頼（描くものの準備ができたもの）
pub(crate) struct FrameRequest {
    pub primitive: crate::viewport::primitive::ViewportPrimitive,
    /// 立体視（SBS）のときの右目側の描画準備（`StereoMode::Off` では `None`）
    pub right_primitive: Option<crate::viewport::primitive::ViewportPrimitive>,
    pub stereo_mode: crate::stereo::StereoMode,
    /// 書き込み先のファイル。メモリに溜める書き出しでは `None`（ブラウザ版は、いつも `None`）
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub path: Option<PathBuf>,
    pub size: (u32, u32),
    pub smoothing: u32,
    /// そのフレームの分子表面（再生のフレームの書き出しで、分子表面の表現があるとき）
    pub surface_work: Option<SurfaceWork>,
}

impl Yui {
    /// File → Export Animation... : 設定のダイアログを開く
    pub(super) fn open_movie_dialog(&mut self) {
        if !super::has_structure(&self.state) {
            self.status_message = Some(StatusMessage::warning(
                Status::NoStructureToExport.text(self.lang),
            ));
            return;
        }
        if self.movie.is_some() {
            self.status_message = Some(StatusMessage::warning(
                Status::AnimationAlreadyExporting.text(self.lang),
            ));
            return;
        }
        // フレームが 2 つ未満なら、再生のフレームは選べない。動きのファイルがなければ、それも選べない
        if (self.movie_options.source == MovieSource::Playback && self.frame_count() < 2)
            || (self.movie_options.source == MovieSource::Motion
                && self.movie_motion.motion().is_none())
        {
            self.movie_options.source = MovieSource::Spin;
        }
        self.movie_dialog = true;
    }

    /// ダイアログの操作。「Choose folder...」で、保存先のフォルダの選択へ進む。
    pub(super) fn handle_movie_dialog(&mut self, action: MovieDialogAction) -> Task<Message> {
        match action {
            MovieDialogAction::Cancel => {
                self.movie_dialog = false;
                Task::none()
            }
            MovieDialogAction::ChooseMotionFile => Task::perform(
                crate::movie_export::open_motion_dialog(self.lang),
                Message::MovieMotionOpened,
            ),
            MovieDialogAction::Start => {
                self.movie_dialog = false;
                let mut options = self.movie_options;
                // 動きのファイルでは、枚数と 1 秒あたりの枚数をファイルが決める
                let motion = if options.source == MovieSource::Motion {
                    let Some(m) = self.movie_motion.motion().cloned() else {
                        let reason = Status::ChooseMotionFileFirst.text(self.lang);
                        return self.movie_not_started(reason);
                    };
                    let frames = self.frame_count();
                    if m.max_frame() > frames {
                        let reason = Status::MotionFrameOutOfRange {
                            frame: m.max_frame(),
                            frames,
                        }
                        .text(self.lang);
                        return self.movie_not_started(reason);
                    }
                    // `set` が指す表現が、ワークスペースにあるか
                    if let Err(e) = crate::motion::check_sets(&m, &self.state.representations) {
                        return self.movie_not_started(e.text(self.lang));
                    }
                    options.fps = m.fps;
                    Some(m)
                } else {
                    None
                };
                let (size, camera) = match self
                    .export_canvas(&options.canvas, options.width)
                    .map_err(|e| e.text(self.lang))
                    .and_then(|((w, h), cam)| {
                        even_size(w, h)
                            .map(|s| (s, cam))
                            .ok_or_else(|| Status::AnimationImageTooSmall.text(self.lang))
                    }) {
                    Ok(v) => v,
                    Err(e) => return self.movie_not_started(e),
                };
                let total = options.frame_count(self.frame_count(), motion.as_deref());
                if total == 0 {
                    let reason = Status::NoFramesToExport.text(self.lang);
                    return self.movie_not_started(reason);
                }
                let base_reps = motion
                    .as_deref()
                    .is_some_and(|m| m.uses_set())
                    .then(|| self.state.representations.clone());
                self.movie = Some(MovieJob {
                    options,
                    total,
                    next: 0,
                    size,
                    base_camera: camera,
                    restore_frame: None,
                    dir: None,
                    to_memory: cfg!(target_arch = "wasm32"),
                    frames: Vec::new(),
                    bytes_kept: 0,
                    renderer: None,
                    motion,
                    base_reps,
                    surface_ctx: None,
                });
                // デスクトップ版は、保存先のフォルダを選ぶ。ブラウザ版は、選ぶものがないので、そのまま始める
                #[cfg(not(target_arch = "wasm32"))]
                {
                    Task::perform(
                        crate::movie_export::choose_folder(self.lang),
                        Message::MovieFolderChosen,
                    )
                }
                #[cfg(target_arch = "wasm32")]
                {
                    self.movie_after_destination()
                }
            }
            other => {
                self.movie_options.apply(other);
                Task::none()
            }
        }
    }

    /// 書き出しを始められない理由を、ステータスバーに出す
    fn movie_not_started(&mut self, reason: String) -> Task<Message> {
        self.status_message = Some(StatusMessage::error(
            Status::AnimationNotStarted { error: &reason }.text(self.lang),
        ));
        Task::none()
    }

    /// 動きのファイルを選んだ。読めて、検査も通れば、Motion file を選んだ状態にする。誤りは、ダイアログに出す。
    pub(super) fn handle_movie_motion_opened(
        &mut self,
        result: Result<Option<(String, String)>, crate::i18n::error::UiError>,
    ) {
        match result {
            Ok(Some((name, text))) => {
                self.movie_motion = crate::movie_export::MotionState::from_text(name, &text);
                if self.movie_motion.motion().is_some() {
                    self.movie_options.source = MovieSource::Motion;
                }
            }
            Ok(None) => {}
            Err(error) => {
                self.movie_motion = crate::movie_export::MotionState::Failed {
                    name: String::new(),
                    error,
                };
            }
        }
    }

    /// 保存先のフォルダが決まった（キャンセルなら、やめる）。次は、GPU の用意。
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn handle_movie_folder_chosen(
        &mut self,
        result: Result<Option<PathBuf>, String>,
    ) -> Task<Message> {
        let Some(job) = self.movie.as_mut() else {
            return Task::none();
        };
        match result {
            Ok(Some(dir)) => {
                job.dir = Some(dir);
            }
            Ok(None) => {
                self.movie = None;
                return Task::none();
            }
            Err(e) => return self.movie_failed(e),
        }
        self.movie_after_destination()
    }

    /// 書き出し先が決まった（フォルダ、またはメモリ）。次は、GPU の用意。
    fn movie_after_destination(&mut self) -> Task<Message> {
        let Some(job) = self.movie.as_mut() else {
            return Task::none();
        };
        // フレームを進めながら書き出すときは、再生を止め、終わったら今のフレームに戻す
        if job.uses_frames() {
            let restore = self.current_frame();
            self.reset_playback();
            // 分子表面の表現があれば、フレームごとに作り直す（色の情報は、フレームが変わっても同じ）
            let ctx = (!self.surface_build_requests().is_empty()).then(|| {
                std::sync::Arc::new(crate::surface_render::SurfaceColorContext::new(
                    &self.state.molecule.atoms,
                    self.state.atom_group.as_ref(),
                    &self.state.secondary_structure_map,
                ))
            });
            if let Some(job) = self.movie.as_mut() {
                job.restore_frame = restore;
                job.surface_ctx = ctx;
            }
        }
        self.status_message = Some(StatusMessage::info(
            Status::PreparingAnimationRenderer.text(self.lang),
        ));
        let lang = self.lang;
        Task::perform(crate::movie_export::create_renderer(), move |r| {
            Message::MovieRendererReady(r.map_err(|e| e.text(lang)))
        })
    }

    pub(super) fn handle_movie_renderer_ready(
        &mut self,
        result: Result<SharedRenderer, String>,
    ) -> Task<Message> {
        if self.movie.is_none() {
            return Task::none(); // 準備の間に取り消された
        }
        match result {
            Ok(renderer) => {
                if let Some(job) = self.movie.as_mut() {
                    job.renderer = Some(renderer);
                }
                self.movie_step()
            }
            Err(e) => self.movie_failed(e),
        }
    }

    pub(super) fn handle_movie_frame_done(
        &mut self,
        result: Result<Option<Vec<u8>>, String>,
    ) -> Task<Message> {
        let Some(job) = self.movie.as_mut() else {
            return Task::none(); // 取り消したあとに、描いていた 1 枚が終わった
        };
        match result {
            Ok(png) => {
                // メモリに溜める書き出しでは、PNG を zip の 1 ファイルとして持つ。溜めすぎるなら、止める
                if let Some(data) = png {
                    job.bytes_kept += data.len();
                    if job.bytes_kept > crate::movie_export::WEB_MAX_FRAME_BYTES {
                        let (n, mb) = (job.next + 1, job.bytes_kept / (1024 * 1024));
                        let reason = Status::AnimationTooLarge {
                            frames: n,
                            mb,
                            max_mb: crate::movie_export::WEB_MAX_FRAME_BYTES / (1024 * 1024),
                        }
                        .text(self.lang);
                        return self.movie_failed(reason);
                    }
                    job.frames.push(ZipEntry {
                        name: frame_file_name(job.next),
                        data,
                    });
                }
                job.next += 1;
                self.movie_step()
            }
            Err(e) => self.movie_failed(e),
        }
    }

    /// 次の 1 枚を描かせる。全部描いたら、MP4 にして（頼まれていれば）終わる。
    fn movie_step(&mut self) -> Task<Message> {
        let Some(job) = self.movie.as_ref() else {
            return Task::none();
        };
        if job.next >= job.total {
            return self.movie_encode();
        }
        let (k, total) = (job.next, job.total);
        let Some(request) = self.movie_next_request() else {
            return self.movie_failed(Status::AnimationJobIncomplete.text(self.lang));
        };
        let renderer = self
            .movie
            .as_ref()
            .and_then(|j| j.renderer.clone())
            .expect("the renderer is ready before the first frame");
        self.status_message = Some(StatusMessage::info(
            Status::ExportingFrame {
                frame: k + 1,
                total,
            }
            .text(self.lang),
        ));
        let lang = self.lang;
        Task::perform(render_one(renderer, request), move |r| {
            Message::MovieFrameDone(r.map_err(|e| e.text(lang)))
        })
    }

    /// 次のフレームの準備（視点を決める、再生のフレームを表示する、描くものを作る）
    pub(super) fn movie_next_request(&mut self) -> Option<FrameRequest> {
        let job = self.movie.as_ref()?;
        let (k, total, size, options) = (job.next, job.total, job.size, job.options);
        // フォルダへ書くときは、先にフォルダが決まっている。メモリに溜めるときは、いらない
        let path = if job.to_memory {
            None
        } else {
            Some(job.dir.clone()?.join(frame_file_name(k)))
        };
        let uses_frames = job.uses_frames();
        let base = job.base_camera.clone();
        let shown_frame = match job.motion.as_deref() {
            Some(motion) if options.source == MovieSource::Motion => {
                crate::motion::frame_for_frame(motion, k)
            }
            _ if options.source == MovieSource::Playback => Some(k),
            _ => None,
        };
        let camera = match job.motion.as_deref() {
            Some(motion) if options.source == MovieSource::Motion => {
                crate::motion::camera_for_frame(&base, motion, k)
            }
            _ => camera_for_frame(&base, options.source, k, total),
        };
        // `set` のある動きは、そのフレームの表現にして描く（もとの表現は、終わったら戻す）
        let reps_now = match (job.motion.as_deref(), job.base_reps.as_deref()) {
            (Some(motion), Some(base)) => {
                Some(crate::motion::representations_for_frame(base, motion, k))
            }
            _ => None,
        };
        if let Some(reps) = reps_now {
            self.state.representations = reps;
        }
        let set_in_use = self.movie.as_ref().is_some_and(|j| j.base_reps.is_some());
        let mut surface_work = None;
        let surfaces = if uses_frames {
            if let Some(frame) = shown_frame {
                self.show_frame(frame);
            }
            // 分子表面は、そのフレームの原子で、描く直前に作る（`render_frame_to_file`）。ここでは CUBE の面だけ。
            if let Some(ctx) = self.movie.as_ref().and_then(|j| j.surface_ctx.clone()) {
                let requests = self.surface_build_requests();
                if !requests.is_empty() {
                    surface_work = Some(SurfaceWork {
                        requests,
                        ctx,
                        cube_entries: self.cube_entries.clone(),
                    });
                }
            }
            crate::surface_render::SurfaceBatches::build_from_groups(&[&self.cube_entries])
        } else if set_in_use {
            // 作ってある分子表面の、表示と不透明度だけを、このフレームの表現に合わせる
            self.surface_batches_for_representations()
        } else {
            self.surface_batches.clone()
        };
        let (primitive, right_primitive) = if options.stereo.mode == crate::stereo::StereoMode::Off
        {
            (
                self.offscreen_primitive_with(size.0, size.1, false, &camera, &surfaces),
                None,
            )
        } else {
            let (left_cam, right_cam) = crate::stereo::eye_cameras(
                &camera,
                options.stereo.angle_deg,
                options.stereo.swap_eyes,
            );
            (
                self.offscreen_primitive_with(size.0, size.1, false, &left_cam, &surfaces),
                Some(self.offscreen_primitive_with(size.0, size.1, false, &right_cam, &surfaces)),
            )
        };
        Some(FrameRequest {
            primitive,
            right_primitive,
            stereo_mode: options.stereo.mode,
            path,
            size,
            smoothing: options.smoothing,
            surface_work,
        })
    }

    /// 全部描いた。ffmpeg で MP4 にするよう頼まれていれば、それを行う。
    fn movie_encode(&mut self) -> Task<Message> {
        let Some(job) = self.movie.as_ref() else {
            return Task::none();
        };
        // メモリに溜めたものは、zip にして、ブラウザにダウンロードさせる
        if job.to_memory {
            #[cfg(target_arch = "wasm32")]
            {
                return self.movie_download_zip();
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                return self.movie_failed(Status::MemorySavingOnlyInBrowser.text(self.lang));
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.movie_failed(Status::AnimationJobIncomplete.text(self.lang))
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.movie_encode_to_folder()
    }

    /// 溜めた PNG を、zip の 1 つのファイルにして返す（名前つき）。溜めたものは、取り出して空にする。
    #[cfg(any(target_arch = "wasm32", test))]
    pub(super) fn movie_zip(&mut self) -> Result<(Vec<u8>, String), String> {
        let lang = self.lang;
        let job = self
            .movie
            .as_mut()
            .ok_or_else(|| Status::AnimationJobIncomplete.text(lang))?;
        let entries = std::mem::take(&mut job.frames);
        job.bytes_kept = 0;
        let zip = crate::zip_store::build_zip(&entries).map_err(|e| e.text(lang))?;
        Ok((
            zip,
            crate::movie_export::zip_file_name(env!("CARGO_PKG_VERSION")),
        ))
    }

    /// （ブラウザ版）全部描いた。zip にして、ダウンロードさせる。
    #[cfg(target_arch = "wasm32")]
    fn movie_download_zip(&mut self) -> Task<Message> {
        let (zip, name) = match self.movie_zip() {
            Ok(v) => v,
            Err(e) => return self.movie_failed(e),
        };
        self.status_message = Some(StatusMessage::info(
            Status::SavingZip {
                file: &name,
                mb: zip.len() / (1024 * 1024),
            }
            .text(self.lang),
        ));
        Task::perform(
            crate::movie_export::save_zip(self.lang, zip, name),
            Message::MovieZipSaved,
        )
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn handle_movie_zip_saved(
        &mut self,
        result: Result<Option<String>, String>,
    ) -> Task<Message> {
        let Some(job) = self.movie.as_ref() else {
            return Task::none();
        };
        let (total, fps) = (job.total, job.options.fps);
        let message = match result {
            Ok(Some(name)) => StatusMessage::info(
                Status::AnimationDownloaded {
                    file: &name,
                    total,
                    fps,
                }
                .text(self.lang),
            ),
            Ok(None) => StatusMessage::warning(Status::AnimationNotSaved.text(self.lang)),
            Err(e) => StatusMessage::error(Status::AnimationFailed { error: &e }.text(self.lang)),
        };
        self.restore_after_movie();
        self.movie = None;
        self.status_message = Some(message);
        Task::none()
    }

    /// （デスクトップ版）全部描いた。ffmpeg で MP4 にするよう頼まれていれば、それを行う。
    #[cfg(not(target_arch = "wasm32"))]
    fn movie_encode_to_folder(&mut self) -> Task<Message> {
        let Some(job) = self.movie.as_ref() else {
            return Task::none();
        };
        let (dir, fps, make_mp4) = (job.dir.clone(), job.options.fps, job.options.make_mp4);
        let Some(dir) = dir else {
            return self.movie_failed(Status::AnimationJobIncomplete.text(self.lang));
        };
        if !make_mp4 {
            return self.movie_finished(None);
        }
        self.status_message = Some(StatusMessage::info(Status::MakingMp4.text(self.lang)));
        let lang = self.lang;
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || crate::movie_export::run_ffmpeg(&dir, fps))
                    .await
                    .map_err(|e| {
                        Status::FfmpegNotRun {
                            error: &e.to_string(),
                        }
                        .text(lang)
                    })?
                    .map_err(|e| e.text(lang))
            },
            Message::MovieEncoded,
        )
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn handle_movie_encoded(
        &mut self,
        result: Result<Option<PathBuf>, String>,
    ) -> Task<Message> {
        if self.movie.is_none() {
            return Task::none();
        }
        match result {
            Ok(mp4) => self.movie_finished(Some(mp4)),
            // PNG はできている。MP4 だけ失敗したことを、エラーとして知らせる
            Err(e) => {
                let dir = self.movie.as_ref().and_then(|j| j.dir.clone());
                self.restore_after_movie();
                self.movie = None;
                let dir = dir.map(|d| d.display().to_string());
                self.status_message = Some(StatusMessage::error(
                    Status::Mp4Failed {
                        dir: dir.as_deref(),
                        error: &e,
                    }
                    .text(self.lang),
                ));
                Task::none()
            }
        }
    }

    /// 終わった。`mp4` は、MP4 を頼んだときだけ `Some`（ffmpeg がなければ中身が `None`）。
    #[cfg(not(target_arch = "wasm32"))]
    fn movie_finished(&mut self, mp4: Option<Option<PathBuf>>) -> Task<Message> {
        let Some(job) = self.movie.as_ref() else {
            return Task::none();
        };
        let (total, fps) = (job.total, job.options.fps);
        let dir = job.dir.clone().unwrap_or_default();
        let dir_shown = dir.display().to_string();
        let message = match mp4 {
            Some(Some(path)) => Status::ExportedMp4 {
                total,
                path: &path.display().to_string(),
                fps,
            }
            .text(self.lang),
            Some(None) => Status::ExportedFramesNoFfmpeg {
                total,
                dir: &dir_shown,
                command: &ffmpeg_hint(&dir, fps),
            }
            .text(self.lang),
            None => Status::ExportedFrames {
                total,
                dir: &dir_shown,
                command: &ffmpeg_hint(&dir, fps),
            }
            .text(self.lang),
        };
        self.restore_after_movie();
        self.movie = None;
        self.status_message = Some(StatusMessage::info(message));
        Task::none()
    }

    /// 取り消し（上のバーのボタン）。書き出したフレームのファイルは、そのまま残す。
    pub(super) fn handle_movie_cancel(&mut self) -> Task<Message> {
        if let Some(job) = self.movie.as_ref() {
            let written = job.next;
            self.restore_after_movie();
            self.movie = None;
            self.status_message = Some(StatusMessage::warning(
                Status::AnimationCancelled { written }.text(self.lang),
            ));
        }
        Task::none()
    }

    fn movie_failed(&mut self, error: String) -> Task<Message> {
        self.restore_after_movie();
        self.movie = None;
        self.status_message = Some(StatusMessage::error(
            Status::AnimationFailed { error: &error }.text(self.lang),
        ));
        Task::none()
    }

    /// 作ってある分子表面（と CUBE の面）を、今の表現の `visible` と `opacity` で描くバッチにする。
    /// メッシュも色も作り直さず、頂点の透明度だけを置き換える（`set` のフェード用）。
    fn surface_batches_for_representations(&self) -> crate::surface_render::SurfaceBatches {
        let entries: Vec<crate::surface_render::SurfaceMeshEntry> = self
            .surface_entries
            .iter()
            .map(|entry| {
                let mut e = entry.clone();
                if let Some(rep) = self
                    .state
                    .representations
                    .iter()
                    .find(|r| r.id == entry.rep_id)
                {
                    e.visible = rep.visible;
                    e.opacity = rep.opacity;
                    for v in &mut e.vertices {
                        v.color[3] = rep.opacity;
                    }
                }
                e
            })
            .collect();
        crate::surface_render::SurfaceBatches::build_from_groups(&[&entries, &self.cube_entries])
    }

    /// 再生のフレームの書き出しで動かした表示を、元のフレームに戻す
    fn restore_after_movie(&mut self) {
        // `set` で変えた表現を、もとに戻す
        if let Some(base) = self.movie.as_mut().and_then(|j| j.base_reps.take()) {
            self.state.representations = base;
        }
        let restore = self
            .movie
            .as_ref()
            .and_then(|j| j.uses_frames().then_some(j.restore_frame).flatten());
        if let Some(frame) = restore {
            self.show_frame(frame);
        }
    }
}

/// 1 枚ぶんを描いて返す。フォルダへ書く書き出しでは、ファイルに書いて `None`。
/// メモリに溜める書き出しでは、PNG のバイト列を `Some` で返す。
async fn render_one(
    renderer: SharedRenderer,
    request: FrameRequest,
) -> Result<Option<Vec<u8>>, crate::i18n::error::UiError> {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(path) = request.path {
        return match request.right_primitive {
            None => crate::movie_export::render_frame_to_file(
                renderer,
                request.primitive,
                request.size.0,
                request.size.1,
                request.smoothing,
                path,
                request.surface_work,
            )
            .await
            .map(|()| None),
            Some(right) => crate::movie_export::render_frame_stereo_to_file(
                renderer,
                crate::movie_export::StereoFramePair {
                    left: request.primitive,
                    right,
                    mode: request.stereo_mode,
                },
                request.size.0,
                request.size.1,
                request.smoothing,
                path,
                request.surface_work,
            )
            .await
            .map(|()| None),
        };
    }
    match request.right_primitive {
        None => crate::movie_export::render_frame_png(
            renderer,
            request.primitive,
            request.size.0,
            request.size.1,
            request.smoothing,
            request.surface_work,
        )
        .await
        .map(Some),
        Some(right) => crate::movie_export::render_frame_stereo_png(
            renderer,
            crate::movie_export::StereoFramePair {
                left: request.primitive,
                right,
                mode: request.stereo_mode,
            },
            request.size.0,
            request.size.1,
            request.smoothing,
            request.surface_work,
        )
        .await
        .map(Some),
    }
}

/// ffmpeg を自分で動かすための、1 行の例
#[cfg(not(target_arch = "wasm32"))]
fn ffmpeg_hint(dir: &std::path::Path, fps: u32) -> String {
    let args = crate::movie_export::ffmpeg_args(dir, fps, &dir.join("movie.mp4"));
    format!("ffmpeg {}", args.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_open_dispatch::FileOpenHandler;
    use crate::menu_bar::MenuAction;

    fn app_with(file: &str) -> Yui {
        let mut app = Yui::default();
        let path = format!("{}/../core/tests/data/{file}", env!("CARGO_MANIFEST_DIR"));
        let bytes = std::fs::read(path).expect("read test structure");
        let _ = app.update(Message::FileContentFetched {
            path: file.to_string(),
            handler: FileOpenHandler::StructureViewer,
            result: Ok(bytes),
        });
        app
    }

    fn job(app: &Yui, source: MovieSource, total: usize, dir: PathBuf) -> MovieJob {
        MovieJob {
            options: MovieOptions {
                source,
                smoothing: 1,
                ..MovieOptions::default()
            },
            total,
            next: 0,
            size: (128, 96),
            base_camera: app.state.camera.clone(),
            restore_frame: None,
            dir: Some(dir),
            to_memory: false,
            frames: Vec::new(),
            bytes_kept: 0,
            renderer: None,
            motion: None,
            base_reps: None,
            surface_ctx: None,
        }
    }

    #[test]
    fn test_dialog_needs_a_structure_and_goes_on_to_the_folder_choice() {
        use MovieDialogAction as A;
        let mut app = Yui::default();
        let _ = app.update(Message::MenuAction(MenuAction::FileExportAnimation));
        assert!(!app.movie_dialog, "no structure");

        let mut app = app_with("1hls.pdb");
        let _ = app.update(Message::MenuAction(MenuAction::FileExportAnimation));
        assert!(app.movie_dialog);
        // 1 つのモデルしかないので、再生のフレームは選べない。選んであっても Spin に戻す
        app.movie_options.source = MovieSource::Playback;
        app.movie_dialog = false;
        let _ = app.update(Message::MenuAction(MenuAction::FileExportAnimation));
        assert_eq!(app.movie_options.source, MovieSource::Spin);

        let _ = app.update(Message::MovieDialog(A::SetFps(30)));
        let _ = app.update(Message::MovieDialog(A::Cancel));
        assert!(!app.movie_dialog && app.movie.is_none());
        assert_eq!(app.movie_options.fps, 30, "the choice is remembered");

        let _ = app.update(Message::MenuAction(MenuAction::FileExportAnimation));
        let _ = app.update(Message::MovieDialog(A::Start));
        let job = app.movie.as_ref().expect("a job waits for the folder");
        assert_eq!(job.total, 30 * 8);
        assert_eq!(job.size.0 % 2 + job.size.1 % 2, 0);
        // フォルダの選択を取り消すと、やめる
        let _ = app.update(Message::MovieFolderChosen(Ok(None)));
        assert!(app.movie.is_none());
        // 進行中は、もう 1 つ始められない
        app.movie = Some(job_stub(&app));
        let _ = app.update(Message::MenuAction(MenuAction::FileExportAnimation));
        assert!(!app.movie_dialog);
        // 取り消しと、取り消したあとに届いた結果
        let _ = app.update(Message::MovieCancel);
        assert!(app.movie.is_none());
        let _ = app.update(Message::MovieFrameDone(Ok(None)));
        let _ = app.update(Message::MovieEncoded(Ok(None)));
        assert!(app.movie.is_none());
    }

    const MOTION_TEXT: &str = "schema: yui-motion/1\nfps: 10\nsteps:\n  - turn: {axis: y, angle: 360, seconds: 2}\n  - wait: 1\n";

    #[test]
    fn test_a_motion_file_sets_the_frames_and_the_frame_rate() {
        use MovieDialogAction as A;
        let mut app = app_with("1hls.pdb");
        let _ = app.update(Message::MenuAction(MenuAction::FileExportAnimation));
        // まだ選んでいないので、Motion file は選べない（設定を直接変えてあっても、開くときに Spin へ戻す）
        app.movie_options.source = MovieSource::Motion;
        app.movie_dialog = false;
        let _ = app.update(Message::MenuAction(MenuAction::FileExportAnimation));
        assert_eq!(app.movie_options.source, MovieSource::Spin);

        // 選んだファイルが読めれば、Motion file を選んだ状態になる
        let _ = app.update(Message::MovieMotionOpened(Ok(Some((
            "turn.yaml".to_string(),
            MOTION_TEXT.to_string(),
        )))));
        assert_eq!(app.movie_options.source, MovieSource::Motion);
        assert!(app.movie_motion.motion().is_some());

        let _ = app.update(Message::MovieDialog(A::Start));
        let job = app.movie.as_ref().expect("a job waits for the folder");
        assert_eq!(job.total, 30, "3 s at 10 fps");
        assert_eq!(job.options.fps, 10, "the frame rate comes from the file");
        assert!(job.motion.is_some());
        // フォルダを選ぶ前は、描くものを作れない
        assert!(app.movie_next_request().is_none(), "no folder yet");
        // 1 枚目は、書き出しを始めたときの視点。動きの途中（Y 軸に 360° を 2 秒）では、視点が変わる
        let mut j = job_for_motion(&app);
        j.dir = Some(PathBuf::from("."));
        let base = j.base_camera.clone();
        app.movie = Some(j);
        let first = app.movie_next_request().expect("frame 1");
        assert_eq!(first.primitive.camera, base);
        app.movie.as_mut().unwrap().next = 5;
        let later = app.movie_next_request().expect("frame 6");
        assert_ne!(later.primitive.camera, base);
        // 動きのファイルの視点は、そのまま使う（Spin のように、フレームの数で割らない）
        let motion = app.movie.as_ref().unwrap().motion.clone().unwrap();
        assert_eq!(
            later.primitive.camera,
            crate::motion::camera_for_frame(&base, &motion, 5)
        );
        let _ = app.update(Message::MovieCancel);
        assert!(app.movie.is_none());
    }

    fn job_for_motion(app: &Yui) -> MovieJob {
        let source = app.movie.as_ref().expect("a job");
        let mut j = job(app, MovieSource::Motion, source.total, PathBuf::from("."));
        j.options.fps = source.options.fps;
        j.motion = source.motion.clone();
        j.dir = None;
        j
    }

    #[test]
    fn test_a_bad_motion_file_is_shown_and_does_not_start_an_export() {
        use MovieDialogAction as A;
        let mut app = app_with("1hls.pdb");
        let _ = app.update(Message::MenuAction(MenuAction::FileExportAnimation));
        let _ = app.update(Message::MovieMotionOpened(Ok(Some((
            "bad.yaml".to_string(),
            "schema: yui-motion/1\nfps: 10\nsteps: [{wait: -1}]".to_string(),
        )))));
        match &app.movie_motion {
            crate::movie_export::MotionState::Failed { name, error } => {
                assert_eq!(name, "bad.yaml");
                assert!(error.contains("step 1"), "{error}");
            }
            other => panic!("expected a failure, got {other:?}"),
        }
        assert_eq!(app.movie_options.source, MovieSource::Spin, "not selected");

        // 読めなかったとき（文字コードなど）も、状態に残る
        let _ = app.update(Message::MovieMotionOpened(Err("not UTF-8".into())));
        assert!(matches!(
            app.movie_motion,
            crate::movie_export::MotionState::Failed { .. }
        ));
        // ファイルを選ぶのを取り消しても、状態は変わらない
        let _ = app.update(Message::MovieMotionOpened(Ok(None)));
        assert!(matches!(
            app.movie_motion,
            crate::movie_export::MotionState::Failed { .. }
        ));

        // 動きのファイルがないまま Motion で始めようとすると、書き出しは始まらない
        app.movie_options.source = MovieSource::Motion;
        let _ = app.update(Message::MovieDialog(A::Start));
        assert!(app.movie.is_none());
        assert!(!app.movie_dialog);
    }

    fn load_motion(app: &mut Yui, text: &str) {
        let _ = app.update(Message::MovieMotionOpened(Ok(Some((
            "m.yaml".to_string(),
            text.to_string(),
        )))));
        assert!(
            app.movie_motion.motion().is_some(),
            "{:?}",
            app.movie_motion
        );
    }

    #[test]
    fn test_a_motion_steps_through_the_models_and_the_view_is_restored() {
        use MovieDialogAction as A;
        let mut app = app_with("1HLS.cif");
        assert!(app.frame_count() >= 3);
        let before = app.state.active_model.clone();
        assert_eq!(before.as_deref(), Some("model_1"));
        // 2 fps で 2 秒 = 4 枚。時刻 0, 0.5, 1, 1.5 秒で、モデル 1, 2, 2, 3
        load_motion(
            &mut app,
            "schema: yui-motion/1\nfps: 2\nsteps: [{show_frame: {from: 1, to: 3, seconds: 2}}]",
        );
        let _ = app.update(Message::MenuAction(MenuAction::FileExportAnimation));
        let _ = app.update(Message::MovieDialog(A::Start));
        let job = app.movie.as_ref().expect("a job waits for the folder");
        assert_eq!(job.total, 4);
        assert!(job.uses_frames());
        app.movie.as_mut().unwrap().dir = Some(PathBuf::from("."));
        app.movie.as_mut().unwrap().restore_frame = app.current_frame();
        let mut seen = Vec::new();
        for k in 0..4 {
            app.movie.as_mut().unwrap().next = k;
            let _ = app.movie_next_request().expect("a request");
            seen.push(app.state.active_model.clone());
        }
        let model = |n: usize| Some(format!("model_{n}"));
        assert_eq!(seen, vec![model(1), model(2), model(2), model(3)]);
        // 取り消すと、書き出しの前のフレームに戻る
        let _ = app.update(Message::MovieCancel);
        assert_eq!(app.state.active_model, before);
    }

    #[test]
    fn test_a_motion_changes_representations_and_they_are_put_back() {
        use MovieDialogAction as A;
        let mut app = app_with("1hls.pdb");
        let original = app.state.representations.clone();
        let visible = |app: &Yui, id: &str| {
            app.state
                .representations
                .iter()
                .find(|r| r.id == id)
                .map(|r| r.visible)
        };
        // 2 fps で 2 秒 = 4 枚。時刻 0 で球棒を隠し、時刻 1 でカートゥーンを隠す
        load_motion(
            &mut app,
            "schema: yui-motion/1\nfps: 2\nsteps:\n  - set: {id: ball_and_stick_default, visible: false}\n  - wait: 1\n  - set: {id: cartoon_default, visible: false}\n  - wait: 1",
        );
        let _ = app.update(Message::MenuAction(MenuAction::FileExportAnimation));
        let _ = app.update(Message::MovieDialog(A::Start));
        let job = app.movie.as_ref().expect("a job waits for the folder");
        assert_eq!(job.total, 4);
        assert!(job.base_reps.is_some());
        app.movie.as_mut().unwrap().dir = Some(PathBuf::from("."));
        let mut seen = Vec::new();
        for k in 0..4 {
            app.movie.as_mut().unwrap().next = k;
            let _ = app.movie_next_request().expect("a request");
            seen.push((
                visible(&app, "ball_and_stick_default"),
                visible(&app, "cartoon_default"),
            ));
        }
        let (f, t) = (Some(false), Some(true));
        assert_eq!(seen, vec![(f, t), (f, t), (f, f), (f, f)]);
        // 取り消すと、書き出しの前の表現に戻る
        let _ = app.update(Message::MovieCancel);
        assert_eq!(app.state.representations, original);
    }

    #[test]
    fn test_surface_batches_follow_the_visibility_and_opacity_of_the_representation() {
        let mut app = app_with("1hls.pdb");
        app.state
            .representations
            .push(yui_core::representation::Representation::new(
                "surf",
                yui_core::selector::Selector::All,
                yui_core::representation::RepresentationKind::Surface,
                yui_core::representation::ColorScheme::Chain,
            ));
        let results =
            crate::surface_render::process_surface_build_requests(&app.surface_build_requests());
        let generation = app.surface_generation_tracker.current_generation();
        let _ = app.update(Message::SurfaceGenerated {
            generation,
            results,
        });
        let index = app.state.representations.len() - 1;
        let set = |app: &mut Yui, visible: bool, opacity: f32| {
            let r = &mut app.state.representations[index];
            r.visible = visible;
            r.opacity = opacity;
            app.surface_batches_for_representations()
        };
        let solid = set(&mut app, true, 1.0);
        assert!(!solid.opaque_vertices.is_empty() && solid.transparent_vertices.is_empty());
        let faded = set(&mut app, true, 0.5);
        assert!(faded.opaque_vertices.is_empty() && !faded.transparent_vertices.is_empty());
        assert!(faded.transparent_vertices.iter().all(|v| v.color[3] == 0.5));
        let gone = set(&mut app, false, 0.5);
        assert!(gone.opaque_vertices.is_empty() && gone.transparent_vertices.is_empty());
        // 元のバッチ（画面用）は変わらない
        assert!(app.surface_entries.iter().all(|e| e.visible));
    }

    #[test]
    fn test_a_motion_that_sets_a_missing_or_unsuitable_representation_does_not_start() {
        use MovieDialogAction as A;
        let mut app = app_with("1hls.pdb");
        let cases = [
            (
                "{set: {id: nothing, visible: false}}",
                "no representation with id",
            ),
            (
                "{set: {id: cartoon_default, opacity: 0.5, seconds: 1}}",
                "does not use opacity",
            ),
        ];
        for (step, expect) in cases {
            load_motion(
                &mut app,
                &format!("schema: yui-motion/1\nfps: 10\nsteps: [{step}]"),
            );
            let _ = app.update(Message::MenuAction(MenuAction::FileExportAnimation));
            let _ = app.update(Message::MovieDialog(A::Start));
            assert!(app.movie.is_none(), "{step}");
            let msg = app.status_message.as_ref().expect("a message").text.clone();
            assert!(msg.contains(expect) && msg.contains("step 1"), "{msg}");
        }
    }

    #[test]
    fn test_a_motion_that_shows_a_frame_the_structure_lacks_does_not_start() {
        use MovieDialogAction as A;
        let mut app = app_with("1hls.pdb");
        assert_eq!(app.frame_count(), 1);
        load_motion(
            &mut app,
            "schema: yui-motion/1\nfps: 10\nsteps: [{show_frame: {from: 1, to: 3, seconds: 1}}]",
        );
        let _ = app.update(Message::MenuAction(MenuAction::FileExportAnimation));
        let _ = app.update(Message::MovieDialog(A::Start));
        assert!(app.movie.is_none());
        let msg = app.status_message.as_ref().expect("a message").text.clone();
        assert!(msg.contains("frame 3") && msg.contains("has 1"), "{msg}");
    }

    fn job_stub(app: &Yui) -> MovieJob {
        job(app, MovieSource::Spin, 4, PathBuf::from("."))
    }

    #[test]
    fn test_spin_frames_are_rendered_to_numbered_pngs_that_differ() {
        let mut app = app_with("1hls.pdb");
        app.request_camera_fit();
        // 視点を、構造が見える位置にする（読み込み直後の視点でよい）
        let dir = std::env::temp_dir().join(format!("yui_movie_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let renderer = match runtime.block_on(crate::movie_export::create_renderer()) {
            Ok(r) => r,
            Err(e) if e.contains("No graphics adapter") => {
                eprintln!("movie export: skipped ({e})");
                return;
            }
            Err(e) => panic!("{e}"),
        };
        let mut j = job(&app, MovieSource::Spin, 4, dir.clone());
        j.renderer = Some(renderer.clone());
        app.movie = Some(j);
        for _ in 0..4 {
            let req = app.movie_next_request().expect("a request");
            assert_eq!(req.size, (128, 96));
            runtime
                .block_on(crate::movie_export::render_frame_to_file(
                    renderer.clone(),
                    req.primitive,
                    req.size.0,
                    req.size.1,
                    req.smoothing,
                    req.path.expect("a file path"),
                    req.surface_work,
                ))
                .unwrap();
            app.movie.as_mut().unwrap().next += 1;
        }
        let read = |k: usize| std::fs::read(dir.join(frame_file_name(k))).expect("frame file");
        let frames: Vec<Vec<u8>> = (0..4).map(read).collect();
        for f in &frames {
            assert_eq!(&f[..8], b"\x89PNG\r\n\x1a\n");
        }
        // 90° ずつ回るので、どの 2 枚も同じではない
        for a in 0..4 {
            for b in a + 1..4 {
                assert_ne!(frames[a], frames[b], "frames {a} and {b} are the same");
            }
        }
        assert!(!dir.join(frame_file_name(4)).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ブラウザ版と同じ経路（フォルダに書かず、PNG をメモリに溜めて、zip にする）を、デスクトップの
    /// 実際の描画で通す。ダウンロードだけは、ブラウザでしか動かないので、ここでは試さない。
    #[test]
    fn test_frames_are_collected_in_memory_and_become_a_zip_like_the_browser_build() {
        let mut app = app_with("1hls.pdb");
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let renderer = match runtime.block_on(crate::movie_export::create_renderer()) {
            Ok(r) => r,
            Err(e) if e.contains("No graphics adapter") => {
                eprintln!("movie export: skipped ({e})");
                return;
            }
            Err(e) => panic!("{e}"),
        };
        // 4 枚のうち、3 枚を描く（最後の 1 枚の次に zip にする経路は、ブラウザでだけ動く）
        let mut j = job(&app, MovieSource::Spin, 4, PathBuf::new());
        j.dir = None;
        j.to_memory = true;
        j.renderer = Some(renderer.clone());
        app.movie = Some(j);
        for k in 0..3 {
            let req = app.movie_next_request().expect("a request");
            assert!(req.path.is_none(), "no file in memory mode");
            let png = runtime
                .block_on(render_one(renderer.clone(), req))
                .unwrap()
                .expect("memory mode returns the PNG");
            assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
            let _ = app.handle_movie_frame_done(Ok(Some(png)));
            let job = app.movie.as_ref().expect("still running");
            assert_eq!((job.next, job.frames.len()), (k + 1, k + 1));
        }
        let kept = app.movie.as_ref().unwrap().bytes_kept;
        assert!(kept > 0);

        let (zip, name) = app.movie_zip().unwrap();
        assert_eq!(
            name,
            format!("yui-animation-{}.zip", env!("CARGO_PKG_VERSION"))
        );
        let files = crate::zip_store::read_zip(&zip);
        let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            ["frame_0001.png", "frame_0002.png", "frame_0003.png"]
        );
        assert_eq!(files.iter().map(|(_, d)| d.len()).sum::<usize>(), kept);
        for (_, data) in &files {
            assert_eq!(&data[..8], b"\x89PNG\r\n\x1a\n");
        }
        // 90° ずつ回るので、どの 2 枚も同じではない
        assert_ne!(files[0].1, files[1].1);
        assert_ne!(files[1].1, files[2].1);
        // 溜めたものは、取り出して空になる
        let job = app.movie.as_ref().unwrap();
        assert_eq!((job.frames.len(), job.bytes_kept), (0, 0));
        if let Ok(dump) = std::env::var("MOVIE_ZIP_DUMP") {
            std::fs::write(dump, &zip).unwrap();
        }
    }

    #[test]
    fn test_memory_sink_stops_before_the_browser_runs_out_of_memory() {
        let mut app = app_with("1hls.pdb");
        let mut j = job(&app, MovieSource::Spin, 4, PathBuf::new());
        j.dir = None;
        j.to_memory = true;
        j.bytes_kept = crate::movie_export::WEB_MAX_FRAME_BYTES - 10;
        app.movie = Some(j);
        let _ = app.handle_movie_frame_done(Ok(Some(vec![0u8; 100])));
        assert!(app.movie.is_none(), "the export stopped");
        let msg = app.status_message.as_ref().expect("a message").text.clone();
        assert!(
            msg.contains("more than the browser can hold") && msg.contains("desktop app"),
            "{msg}"
        );
    }

    #[test]
    fn test_playback_frames_show_each_model_and_the_view_is_restored() {
        let mut app = app_with("1HLS.cif");
        assert!(app.frame_count() >= 3);
        let before = app.state.active_model.clone();
        assert_eq!(before.as_deref(), Some("model_1"));
        let mut j = job(&app, MovieSource::Playback, 3, PathBuf::from("."));
        j.restore_frame = app.current_frame();
        app.movie = Some(j);
        let mut seen = Vec::new();
        for k in 0..3 {
            app.movie.as_mut().unwrap().next = k;
            let req = app.movie_next_request().expect("a request");
            assert!(req.path.expect("a file path").ends_with(frame_file_name(k)));
            seen.push(app.state.active_model.clone());
        }
        assert_eq!(
            seen,
            vec![
                Some("model_1".to_string()),
                Some("model_2".to_string()),
                Some("model_3".to_string())
            ]
        );
        // 取り消すと、書き出しの前のフレームに戻る
        let _ = app.update(Message::MovieCancel);
        assert_eq!(app.state.active_model, before);
        assert!(app.movie.is_none());
    }

    #[test]
    fn test_playback_frames_get_a_surface_built_for_each_frame() {
        let mut app = app_with("1HLS.cif");
        app.state
            .representations
            .push(yui_core::representation::Representation::new(
                "surf",
                yui_core::selector::Selector::All,
                yui_core::representation::RepresentationKind::Surface,
                yui_core::representation::ColorScheme::Chain,
            ));
        let dir = std::env::temp_dir().join(format!("yui_movie_surf_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut j = job(&app, MovieSource::Playback, 2, dir.clone());
        j.restore_frame = app.current_frame();
        j.surface_ctx = Some(std::sync::Arc::new(
            crate::surface_render::SurfaceColorContext::new(
                &app.state.molecule.atoms,
                app.state.atom_group.as_ref(),
                &app.state.secondary_structure_map,
            ),
        ));
        app.movie = Some(j);

        // 2 つのフレームは、別のモデルの原子から、別の分子表面を作る
        let mut meshes = Vec::new();
        let mut requests = Vec::new();
        for k in 0..2 {
            app.movie.as_mut().unwrap().next = k;
            let req = app.movie_next_request().expect("a request");
            let work = req.surface_work.expect("a surface is built for this frame");
            assert_eq!(work.requests.len(), 1);
            let results = crate::surface_render::process_surface_build_requests(&work.requests);
            assert!(!results[0].mesh.positions.is_empty());
            meshes.push(results[0].mesh.positions.clone());
            requests.push((
                req.primitive,
                work.requests,
                work.ctx,
                work.cube_entries,
                req.path.expect("a file path"),
            ));
        }
        assert_ne!(meshes[0], meshes[1], "each frame has its own surface");

        // 描いてみる（GPU のアダプターがなければ、読み飛ばす）。分子表面があるフレームは、ないものと違う
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let renderer = match runtime.block_on(crate::movie_export::create_renderer()) {
            Ok(r) => r,
            Err(e) if e.contains("No graphics adapter") => {
                eprintln!("movie export: skipped ({e})");
                let _ = std::fs::remove_dir_all(&dir);
                return;
            }
            Err(e) => panic!("{e}"),
        };
        let (primitive, reqs, ctx, cube, path) = requests.remove(0);
        let plain = dir.join("plain.png");
        let with_surface = path;
        let app2_primitive = app.offscreen_primitive_with(
            128,
            96,
            false,
            &app.state.camera,
            &crate::surface_render::SurfaceBatches::default(),
        );
        for (prim, out, work) in [
            (app2_primitive, plain.clone(), None),
            (
                primitive,
                with_surface.clone(),
                Some(SurfaceWork {
                    requests: reqs,
                    ctx,
                    cube_entries: cube,
                }),
            ),
        ] {
            runtime
                .block_on(crate::movie_export::render_frame_to_file(
                    renderer.clone(),
                    prim,
                    128,
                    96,
                    1,
                    out,
                    work,
                ))
                .unwrap();
        }
        assert_ne!(
            std::fs::read(&plain).unwrap(),
            std::fs::read(&with_surface).unwrap(),
            "the surface changes the picture"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_movie_next_request_builds_stereo_eyes_and_keeps_mono_for_off() {
        let mut app = app_with("1hls.pdb");
        let base_cam = app.state.camera.clone();

        // Off のときは right_primitive が None で、視点は camera_for_frame と一致
        app.movie = Some(job(&app, MovieSource::Spin, 4, PathBuf::from(".")));
        let mono = app.movie_next_request().expect("mono request");
        assert!(mono.right_primitive.is_none());
        assert_eq!(mono.stereo_mode, crate::stereo::StereoMode::Off);
        assert_eq!(
            mono.primitive.camera,
            camera_for_frame(&base_cam, MovieSource::Spin, 0, 4)
        );

        // FullSbs / HalfSbs では左右の視点が eye_cameras と一致し、swap_eyes も反映される
        for (mode, swap) in [
            (crate::stereo::StereoMode::HalfSbs, false),
            (crate::stereo::StereoMode::FullSbs, true),
        ] {
            let mut j = job(&app, MovieSource::Spin, 4, PathBuf::from("."));
            j.next = 1;
            j.options.stereo = crate::stereo::StereoOptions {
                mode,
                angle_deg: 6.0,
                swap_eyes: swap,
            };
            app.movie = Some(j);
            let req = app.movie_next_request().expect("stereo request");
            let right = req.right_primitive.expect("right primitive");
            assert_eq!(req.stereo_mode, mode);
            let frame_cam = camera_for_frame(&base_cam, MovieSource::Spin, 1, 4);
            let (exp_l, exp_r) = crate::stereo::eye_cameras(&frame_cam, 6.0, swap);
            assert_eq!(req.primitive.camera, exp_l);
            assert_eq!(right.camera, exp_r);
        }
    }
}
