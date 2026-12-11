#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod ai;
use coursemanager_core::{
    intake, scan_legacy, ImportResult, LegacyCandidate, LegacyPreview, Snapshot, Store,
};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
};
use tauri::{AppHandle, Emitter, Manager};
type R<T> = Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
type State = Arc<Shared>;
struct Shared {
    repo: Mutex<Store>,
    files: Mutex<Option<Pending>>,
    legacy: Mutex<Option<(u64, LegacyCandidate)>>,
    seq: AtomicU64,
    _lock: File,
}
#[derive(Clone)]
struct Pending {
    token: u64,
    entries: Vec<PathBuf>,
}
#[derive(Clone, Serialize)]
struct FileItem {
    index: usize,
    name: String,
    bytes: u64,
}
#[derive(Clone, Serialize)]
struct FileDraft {
    token: u64,
    files: Vec<FileItem>,
}
#[derive(Clone, Serialize)]
struct LegacyDraft {
    token: u64,
    preview: LegacyPreview,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Assignment {
    index: usize,
    course_id: String,
}
#[derive(Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum Change {
    Semester {
        name: String,
    },
    Course {
        semester_id: String,
        name: String,
    },
    Task {
        course_id: String,
        title: String,
        due: Option<String>,
    },
    Done {
        id: String,
        done: bool,
    },
}
fn state(app: &AppHandle) -> State {
    app.state::<State>().inner().clone()
}
async fn background<T: Send + 'static>(f: impl FnOnce() -> R<T> + Send + 'static) -> R<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(err)?
}
fn file_draft(s: &State, files: &[PathBuf]) -> R<FileDraft> {
    let entries = intake(files)?;
    let token = s.seq.fetch_add(1, Ordering::Relaxed);
    let mut infos = vec![];
    for (index, f) in entries.iter().enumerate() {
        infos.push(FileItem {
            index,
            name: f
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            bytes: fs::metadata(f).map_err(err)?.len(),
        });
    }
    *s.files.lock().map_err(err)? = Some(Pending { token, entries });
    Ok(FileDraft {
        token,
        files: infos,
    })
}
#[tauri::command]
fn snapshot(app: AppHandle) -> R<Snapshot> {
    Ok(state(&app).repo.lock().map_err(err)?.snapshot())
}
#[tauri::command]
async fn change(app: AppHandle, op: Change) -> R<Snapshot> {
    let s = state(&app);
    background(move || {
        let mut repo = s.repo.lock().map_err(err)?;
        match op {
            Change::Semester { name } => {
                repo.add_semester(&name)?;
            }
            Change::Course { semester_id, name } => {
                repo.add_course(&semester_id, &name)?;
            }
            Change::Task {
                course_id,
                title,
                due,
            } => repo.add_task(&course_id, &title, due)?,
            Change::Done { id, done } => repo.set_done(&id, done)?,
        }
        Ok(repo.snapshot())
    })
    .await
}
#[tauri::command]
async fn choose_files(app: AppHandle) -> R<Option<FileDraft>> {
    let s = state(&app);
    background(move || {
        rfd::FileDialog::new()
            .set_title("选择课程资料")
            .pick_files()
            .map(|files| file_draft(&s, &files))
            .transpose()
    })
    .await
}
#[tauri::command]
async fn import_files(app: AppHandle, token: u64, assignments: Vec<Assignment>) -> R<ImportResult> {
    let s = state(&app);
    background(move || {
        let mut repo = s.repo.lock().map_err(err)?;
        let entries = {
            let p = s.files.lock().map_err(err)?;
            p.as_ref()
                .filter(|p| p.token == token)
                .ok_or("这批选择已过期，请重新选择文件")?
                .entries
                .clone()
        };
        if entries.len() != assignments.len() {
            return Err("请为每个文件选择课程".into());
        }
        let mut plan = vec![None; entries.len()];
        for a in assignments {
            let item = plan.get_mut(a.index).ok_or("文件编号无效")?;
            if item.replace(a.course_id).is_some() {
                return Err("不能对同一行重复分配".into());
            }
        }
        let jobs = entries
            .into_iter()
            .zip(plan)
            .map(|(p, c)| Ok((p, c.ok_or("每个文件都需选择课程")?)))
            .collect::<R<Vec<_>>>()?;
        let result = repo.import(&jobs)?;
        let mut pending = s.files.lock().map_err(err)?;
        if pending.as_ref().is_some_and(|p| p.token == token) {
            *pending = None;
        }
        Ok(result)
    })
    .await
}
#[tauri::command]
async fn choose_legacy(app: AppHandle) -> R<Option<LegacyDraft>> {
    let s = state(&app);
    background(move || {
        let Some(folder) = rfd::FileDialog::new()
            .set_title("选择包含 workspace.json 的旧工作区")
            .pick_folder()
        else {
            return Ok(None);
        };
        let candidate = scan_legacy(&folder)?;
        let preview = candidate.preview();
        let token = s.seq.fetch_add(1, Ordering::Relaxed);
        *s.legacy.lock().map_err(err)? = Some((token, candidate));
        Ok(Some(LegacyDraft { token, preview }))
    })
    .await
}
#[tauri::command]
async fn import_legacy(app: AppHandle, token: u64) -> R<LegacyPreview> {
    let s = state(&app);
    background(move || {
        let mut repo = s.repo.lock().map_err(err)?;
        let mut p = s.legacy.lock().map_err(err)?;
        if !p.as_ref().is_some_and(|(id, _)| *id == token) {
            return Err("旧工作区预览已过期".into());
        }
        let (_, plan) = p.take().ok_or("旧工作区预览已过期")?;
        repo.connect_legacy(plan)
    })
    .await
}
#[tauri::command]
async fn refresh_legacy(app: AppHandle) -> R<Snapshot> {
    let s = state(&app);
    background(move || {
        let mut repo = s.repo.lock().map_err(err)?;
        repo.refresh_legacy()?;
        Ok(repo.snapshot())
    })
    .await
}
fn open_locked(root: &Path) -> R<(Store, File)> {
    fs::create_dir_all(root).map_err(err)?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(root.join("coursemanager.lock"))
        .map_err(err)?;
    lock.try_lock()
        .map_err(|_| "请关闭另一个 CourseManager 窗口，再试一次".to_owned())?;
    Ok((Store::open(root)?, lock))
}
fn explorer(path: &Path, select: bool) -> R<()> {
    #[cfg(windows)]
    {
        let exe = PathBuf::from(std::env::var_os("SystemRoot").ok_or("找不到资源管理器")?)
            .join("explorer.exe");
        let mut cmd = std::process::Command::new(exe);
        let display = path.to_string_lossy();
        let display = display.strip_prefix(r"\\?\").unwrap_or(&display);
        if select {
            let mut arg = std::ffi::OsString::from("/select,");
            arg.push(display);
            cmd.arg(arg);
        } else {
            cmd.arg(display);
        }
        cmd.spawn().map_err(err)?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (path, select);
        Err("仅 Windows 首版支持资源管理器定位".into())
    }
}
#[tauri::command]
fn locate_asset(app: AppHandle, id: String) -> R<()> {
    explorer(
        &state(&app).repo.lock().map_err(err)?.reveal_path(&id)?,
        true,
    )
}
#[tauri::command]
fn locate_home(app: AppHandle) -> R<()> {
    explorer(state(&app).repo.lock().map_err(err)?.root(), false)
}
fn main() {
    tauri::Builder::default()
        .manage(ai::AiState::default())
        .setup(|app| {
            let root = std::env::var_os("COURSEMANAGER_HOME")
                .map(PathBuf::from)
                .map(Ok)
                .unwrap_or_else(|| app.path().app_local_data_dir())?;
            let (repo, lock) = open_locked(&root).map_err(std::io::Error::other)?;
            app.manage(Arc::new(Shared {
                repo: Mutex::new(repo),
                files: Mutex::new(None),
                legacy: Mutex::new(None),
                seq: AtomicU64::new(1),
                _lock: lock,
            }));
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) = event {
                let w = window.clone();
                let s = state(window.app_handle());
                let paths = paths.clone();
                tauri::async_runtime::spawn_blocking(move || match file_draft(&s, &paths) {
                    Ok(d) => {
                        let _ = w.emit("coursemanager-files", d);
                    }
                    Err(e) => {
                        let _ = w.emit("coursemanager-error", e);
                    }
                });
            }
        })
        .invoke_handler(tauri::generate_handler![
            snapshot,
            change,
            choose_files,
            import_files,
            choose_legacy,
            import_legacy,
            refresh_legacy,
            locate_asset,
            locate_home,
            ai::ai_status,
            ai::ai_set_key,
            ai::ai_chat
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|e| {
            rfd::MessageDialog::new()
                .set_title("无法打开 CourseManager")
                .set_description(e.to_string())
                .show();
        });
}
