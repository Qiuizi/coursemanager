//! Read-only attachment to a CourseWorkspace library.
use super::*;
use std::collections::HashMap;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyPreview {
    pub semesters: Vec<LegacySemester>,
    pub files: usize,
    pub skipped: usize,
}
#[derive(Serialize, Deserialize)]
struct LinkConfig {
    path: PathBuf,
}
struct Entry {
    file: PathBuf,
    relative: String,
    bytes: u64,
}
type CourseGroups = Vec<(String, Vec<Entry>)>;
pub struct LegacyCandidate {
    root: PathBuf,
    groups: Vec<(String, CourseGroups)>,
    skipped: usize,
}
#[derive(Default)]
pub(crate) struct Linked {
    paths: HashMap<String, PathBuf>,
    rows: Vec<Material>,
    unavailable: bool,
}
fn clean_dir(path: &Path, root: &Path) -> R<PathBuf> {
    let resolved = fs::canonicalize(path).map_err(e)?;
    if resolved != path || !resolved.starts_with(root) || !resolved.is_dir() {
        return Err("旧资料目录已移动，或指向外部链接".into());
    }
    Ok(resolved)
}
fn walk(
    dir: &Path,
    root: &Path,
    base: &Path,
    depth: usize,
    budget: &mut usize,
    skipped: &mut usize,
    out: &mut Vec<Entry>,
) -> R<()> {
    if depth > 18 || clean_dir(dir, root).is_err() {
        *skipped += 1;
        return Ok(());
    }
    for f in fs::read_dir(dir).map_err(e)? {
        if *budget >= 20_000 {
            return Err("旧资料库超过扫描上限，未修改或替换现有连接".into());
        }
        *budget += 1;
        let f = f.map_err(e)?;
        let n = f.file_name();
        let n = n.to_string_lossy();
        if n.starts_with('.')
            || matches!(
                n.as_ref(),
                "node_modules" | "course.json" | "desktop.ini" | "Thumbs.db"
            )
        {
            *skipped += 1;
            continue;
        }
        let ty = f.file_type().map_err(e)?;
        let path = f.path();
        if ty.is_dir() {
            walk(&path, root, base, depth + 1, budget, skipped, out)?;
        } else if ty.is_file()
            && checked_file(&path).is_ok_and(|p| p == path && p.starts_with(root))
        {
            out.push(Entry {
                relative: path
                    .strip_prefix(base)
                    .map_err(e)?
                    .iter()
                    .map(|v| v.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join(" / "),
                bytes: f.metadata().map_err(e)?.len(),
                file: path,
            });
        } else {
            *skipped += 1;
        }
    }
    Ok(())
}
pub fn scan_legacy(root: &Path) -> R<LegacyCandidate> {
    let root = fs::canonicalize(root).map_err(e)?;
    let config_path = root.join("workspace.json");
    if checked_file(&config_path)? != config_path {
        return Err("旧工作区索引不能使用链接".into());
    }
    let config: LegacyRoot = read_json(&config_path)?;
    if config.semesters.len() > 400 {
        return Err("旧工作区学期过多".into());
    }
    let mut plan = LegacyCandidate {
        root: root.clone(),
        groups: vec![],
        skipped: 0,
    };
    let mut budget = 0;
    for sem in config.semesters.into_iter().filter(|v| !v.archived) {
        let rel = Path::new(&sem.folder);
        if rel.as_os_str().is_empty()
            || !rel.components().all(|p| matches!(p, Component::Normal(_)))
        {
            return Err("旧工作区包含不安全的学期路径".into());
        }
        let p = clean_dir(&root.join(rel), &root)?;
        let idx_path = p.join("semester.json");
        if checked_file(&idx_path)? != idx_path {
            return Err("旧学期索引不能使用链接".into());
        }
        let idx: LegacyIndex = read_json(&idx_path)?;
        if idx.courses.len() > 400 {
            return Err("旧工作区中的课程过多".into());
        }
        let sem_name = name(if sem.name.trim().is_empty() {
            &sem.folder
        } else {
            &sem.name
        })?;
        let mut courses = vec![];
        for c in idx.courses.into_iter().filter(|c| !c.archived) {
            let display = name(&c.name)?;
            if !single(&display) || display.ends_with(['.', ' ']) || display.starts_with('_') {
                return Err("旧工作区包含不安全的课程路径".into());
            }
            let mut files = vec![];
            for base in [p.join(&display), p.join("_INBOX").join(&display)] {
                if base.exists() {
                    walk(
                        &base,
                        &root,
                        if base.parent() == Some(&p) { &base } else { &p },
                        0,
                        &mut budget,
                        &mut plan.skipped,
                        &mut files,
                    )?;
                }
            }
            files.sort_by(|a, b| a.relative.cmp(&b.relative));
            courses.push((display, files));
        }
        plan.groups.push((sem_name, courses));
    }
    let mut seen = HashSet::new();
    if !plan.groups.iter().all(|(s, c)| {
        seen.insert(s.to_lowercase()) && {
            let mut seen = HashSet::new();
            c.iter().all(|(name, _)| seen.insert(name.to_lowercase()))
        }
    }) {
        return Err("旧工作区存在重名学期或课程，未修改现有连接".into());
    }
    Ok(plan)
}
impl LegacyCandidate {
    pub fn preview(&self) -> LegacyPreview {
        LegacyPreview {
            semesters: self
                .groups
                .iter()
                .map(|(s, c)| LegacySemester {
                    name: s.clone(),
                    courses: c.iter().map(|(n, _)| n.clone()).collect(),
                })
                .collect(),
            files: self
                .groups
                .iter()
                .flat_map(|(_, c)| c)
                .map(|(_, f)| f.len())
                .sum(),
            skipped: self.skipped,
        }
    }
    fn bind(self, snapshot: &Snapshot) -> Linked {
        let mut linked = Linked::default();
        for (sem, courses) in self.groups {
            let Some(s) = snapshot
                .semesters
                .iter()
                .find(|s| s.name.to_lowercase() == sem.to_lowercase())
            else {
                continue;
            };
            for (course, files) in courses {
                let Some(c) = snapshot.courses.iter().find(|c| {
                    c.semester_id == s.id && c.name.to_lowercase() == course.to_lowercase()
                }) else {
                    continue;
                };
                for entry in files {
                    let hash = Sha256::digest(entry.file.to_string_lossy().as_bytes());
                    let id = format!("L{hash:x}");
                    linked.paths.insert(id.clone(), entry.file.clone());
                    linked.rows.push(Material {
                        id,
                        course_id: c.id.clone(),
                        name: entry
                            .file
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned(),
                        saved_name: String::new(),
                        bytes: entry.bytes,
                        sha256: String::new(),
                        legacy_location: Some(entry.relative),
                    });
                }
            }
        }
        linked
    }
}
impl Store {
    fn read_legacy_config(&self) -> R<LinkConfig> {
        let p = self.root.join("legacy-link.json");
        if checked_file(&p)? != p {
            return Err("旧库连接设置不能使用链接".into());
        }
        read_json(&p)
    }
    pub(crate) fn load_link(&mut self) {
        if !self.root.join("legacy-link.json").exists() {
            return;
        }
        self.linked = self
            .read_legacy_config()
            .and_then(|cfg| scan_legacy(&cfg.path))
            .map(|plan| plan.bind(&self.data))
            .unwrap_or_else(|_| Linked {
                unavailable: true,
                ..Default::default()
            });
    }
    pub fn connect_legacy(&mut self, old: LegacyCandidate) -> R<LegacyPreview> {
        if old.root.starts_with(&self.root) || self.root.starts_with(&old.root) {
            return Err("新旧资料库必须位于独立目录".into());
        }
        let preview = old.preview();
        self.old_apply(&preview.semesters)?;
        save_json(
            &self.root.join("legacy-link.json"),
            &LinkConfig {
                path: old.root.clone(),
            },
        )?;
        self.linked = old.bind(&self.data);
        Ok(preview)
    }
    pub fn refresh_legacy(&mut self) -> R<()> {
        if !self.root.join("legacy-link.json").exists() {
            return Ok(());
        }
        let cfg = self.read_legacy_config()?;
        self.connect_legacy(scan_legacy(&cfg.path)?)?;
        Ok(())
    }
    pub(crate) fn add_linked_rows(&self, target: &mut Snapshot) {
        target.materials.extend(self.linked.rows.iter().cloned());
        target.legacy_unavailable = self.linked.unavailable;
    }
    pub(crate) fn linked_file(&self, id: &str) -> Option<R<PathBuf>> {
        self.linked.paths.get(id).map(|p| {
            let current = checked_file(p)?;
            if &current != p {
                return Err("旧资料位置已改变，请重新连接".into());
            }
            Ok(current)
        })
    }
}
