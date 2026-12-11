mod legacy_link;
pub use legacy_link::{scan_legacy, LegacyCandidate, LegacyPreview};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
};
use tempfile::NamedTempFile;

type R<T> = Result<T, String>;
const MAX_JSON: u64 = 32 * 1024 * 1024;
const MAX_FILE: u64 = 512 * 1024 * 1024;
const MAX_BYTES: u64 = 1024 * 1024 * 1024;
pub const MAX_FILES: usize = 64;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Semester {
    pub id: String,
    pub name: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Course {
    pub id: String,
    pub semester_id: String,
    pub name: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub course_id: String,
    pub title: String,
    pub due: Option<String>,
    pub done: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Material {
    pub id: String,
    pub course_id: String,
    pub name: String,
    pub saved_name: String,
    pub bytes: u64,
    pub sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legacy_location: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub semesters: Vec<Semester>,
    pub courses: Vec<Course>,
    pub tasks: Vec<Task>,
    pub materials: Vec<Material>,
    #[serde(default, skip_deserializing)]
    pub legacy_unavailable: bool,
    schema: u32,
    next: u64,
}
impl Default for Snapshot {
    fn default() -> Self {
        Self {
            semesters: vec![],
            courses: vec![],
            tasks: vec![],
            materials: vec![],
            legacy_unavailable: false,
            schema: 1,
            next: 1,
        }
    }
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacySemester {
    pub name: String,
    pub courses: Vec<String>,
}
#[derive(Clone, Debug, Serialize)]
pub struct ImportResult {
    pub copied: usize,
    pub duplicates: usize,
}

pub struct Store {
    root: PathBuf,
    data: Snapshot,
    linked: legacy_link::Linked,
}

fn e(err: impl std::fmt::Display) -> String {
    err.to_string()
}
fn name(value: &str) -> R<String> {
    let v = value.trim();
    if v.is_empty() || v.chars().count() > 72 || v.chars().any(char::is_control) {
        return Err("请输入 1–72 个字符的名称".into());
    }
    Ok(v.into())
}
fn label(s: &str) -> String {
    let v: String = s
        .chars()
        .take(56)
        .map(|c| {
            if r#"<>:"/\|?*"#.contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let v = v.trim_matches(['.', ' ']);
    if v.is_empty() {
        "未命名".into()
    } else {
        v.into()
    }
}
fn single(p: &str) -> bool {
    let mut it = Path::new(p).components();
    matches!(it.next(), Some(Component::Normal(_)))
        && it.next().is_none()
        && !p.contains(['/', '\\', ':'])
        && !p.chars().any(char::is_control)
}
fn strict_id(id: &str, prefix: char) -> bool {
    id.strip_prefix(prefix).is_some_and(|s| {
        s.len() >= 4
            && s.len() <= 12
            && s.bytes().all(|b| b.is_ascii_digit())
            && s.parse::<u64>().is_ok_and(|n| n > 0)
    })
}
fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> R<T> {
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(e)?
        .take(MAX_JSON + 1)
        .read_to_end(&mut bytes)
        .map_err(e)?;
    if bytes.len() as u64 > MAX_JSON {
        return Err("元数据超过 32 MiB".into());
    }
    serde_json::from_slice(bytes.strip_prefix(&[239, 187, 191]).unwrap_or(&bytes)).map_err(e)
}
fn save_json<T: Serialize>(path: &Path, v: &T) -> R<()> {
    let mut file = NamedTempFile::new_in(path.parent().ok_or("无效工作目录")?).map_err(e)?;
    let bytes = serde_json::to_vec_pretty(v).map_err(e)?;
    if bytes.len() as u64 > MAX_JSON {
        return Err("索引超过 32 MiB".into());
    }
    file.write_all(&bytes).map_err(e)?;
    file.as_file().sync_all().map_err(e)?;
    file.persist(path).map_err(e)?;
    Ok(())
}
fn safe_dir(root: &Path, relative: &Path) -> R<PathBuf> {
    let mut out = root.to_path_buf();
    for part in relative.components() {
        let Component::Normal(part) = part else {
            return Err("目录路径超出资料库".into());
        };
        out.push(part);
        match fs::create_dir(&out) {
            Ok(()) => {}
            Err(x) if x.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(x) => return Err(e(x)),
        }
        let actual = fs::canonicalize(&out).map_err(e)?;
        if actual != out || !actual.starts_with(root) || !actual.is_dir() {
            return Err("资料目录不能使用链接，也不能指向资料库外".into());
        }
    }
    Ok(out)
}
fn checked_file(path: &Path) -> R<PathBuf> {
    if !path.is_absolute() {
        return Err("请选择本地文件".into());
    }
    let m = fs::symlink_metadata(path).map_err(e)?;
    if m.file_type().is_symlink() || !m.is_file() {
        return Err("仅支持普通文件，不接受目录或文件链接".into());
    }
    let canon = fs::canonicalize(path).map_err(e)?;
    #[cfg(windows)]
    if !matches!(canon.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_)|std::path::Prefix::VerbatimDisk(_)))
    {
        return Err("不支持网络路径".into());
    }
    Ok(canon)
}
pub fn intake(paths: &[PathBuf]) -> R<Vec<PathBuf>> {
    if paths.is_empty() || paths.len() > MAX_FILES {
        return Err(format!("请一次选择 1–{MAX_FILES} 个文件"));
    }
    let mut all = Vec::new();
    let mut total = 0;
    for p in paths {
        let p = checked_file(p)?;
        if all.contains(&p) {
            continue;
        }
        let len = fs::metadata(&p).map_err(e)?.len();
        total += len;
        if len > MAX_FILE || total > MAX_BYTES {
            return Err("单文件最多 512 MiB，每批最多 1 GiB".into());
        }
        all.push(p);
    }
    Ok(all)
}
fn valid_date(s: &str) -> bool {
    if s.len() != 10
        || !s.is_ascii()
        || s.as_bytes()[4] != b'-'
        || s.as_bytes()[7] != b'-'
        || !s
            .as_bytes()
            .iter()
            .enumerate()
            .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit())
    {
        return false;
    }
    let (Ok(y), Ok(m), Ok(d)) = (
        s[..4].parse::<u32>(),
        s[5..7].parse::<usize>(),
        s[8..].parse::<u32>(),
    ) else {
        return false;
    };
    let feb = if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) {
        29
    } else {
        28
    };
    let days = [31, feb, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    y >= 1900 && (1..=12).contains(&m) && (1..=days[m - 1]).contains(&d)
}
fn next_id(d: &mut Snapshot, p: char) -> String {
    let i = d.next;
    d.next += 1;
    format!("{p}{i:04}")
}
fn course_rel(sem: &Semester, c: &Course) -> PathBuf {
    PathBuf::from("Library")
        .join(format!("{} · {}", label(&sem.name), sem.id))
        .join(format!("{} · {}", label(&c.name), c.id))
        .join("资料")
}
fn validate(v: &Snapshot) -> R<()> {
    if v.schema != 1 || v.next == 0 || v.next >= 1_000_000_000_000 {
        return Err("不支持的资料库版本或编号".into());
    }
    let mut seen = HashSet::new();
    for (id, p) in v
        .semesters
        .iter()
        .map(|s| (&s.id, 'S'))
        .chain(v.courses.iter().map(|c| (&c.id, 'C')))
        .chain(v.tasks.iter().map(|t| (&t.id, 'T')))
        .chain(v.materials.iter().map(|m| (&m.id, 'F')))
    {
        if !strict_id(id, p) || !seen.insert(id) || id[1..].parse::<u64>().unwrap() >= v.next {
            return Err("资料库编号有冲突".into());
        }
    }
    if v.courses
        .iter()
        .any(|c| !v.semesters.iter().any(|s| s.id == c.semester_id))
        || v.tasks.iter().any(|t| {
            !v.courses.iter().any(|c| c.id == t.course_id)
                || t.due.as_deref().is_some_and(|d| !valid_date(d))
        })
        || v.materials
            .iter()
            .any(|m| !single(&m.saved_name) || !v.courses.iter().any(|c| c.id == m.course_id))
    {
        return Err("资料库引用无效".into());
    }
    Ok(())
}
fn hash_copy(mut from: File, to: &mut impl Write, limit: u64) -> R<(u64, String)> {
    let mut sha = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut seen = 0;
    loop {
        let len = from.read(&mut buffer).map_err(e)?;
        if len == 0 {
            break;
        }
        seen += len as u64;
        if seen > limit {
            return Err("源文件在导入期间增长或超过大小限制".into());
        }
        sha.update(&buffer[..len]);
        to.write_all(&buffer[..len]).map_err(e)?;
    }
    Ok((seen, format!("{:x}", sha.finalize())))
}
fn target(dir: &Path, n: &str, index: usize) -> PathBuf {
    let path = Path::new(n);
    let stem = label(path.file_stem().and_then(|s| s.to_str()).unwrap_or("文件"));
    let suffix = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| label(s))
        .filter(|s| !s.is_empty())
        .map(|s| format!(".{s}"))
        .unwrap_or_default();
    let suffix = if index == 0 {
        suffix
    } else {
        format!(" ({}){suffix}", index + 1)
    };
    let stem = if matches!(
        stem.to_ascii_uppercase().as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    ) {
        format!("_{stem}")
    } else {
        stem
    };
    dir.join(format!("{stem}{suffix}"))
}

impl Store {
    pub fn open(path: &Path) -> R<Self> {
        fs::create_dir_all(path).map_err(e)?;
        let root = fs::canonicalize(path).map_err(e)?;
        let index = root.join("coursemanager.json");
        let data = match fs::symlink_metadata(&index) {
            Ok(m) if m.is_file() && !m.file_type().is_symlink() => read_json(&index)?,
            Ok(_) => return Err("资料库索引不是普通文件".into()),
            Err(x) if x.kind() == std::io::ErrorKind::NotFound => Snapshot::default(),
            Err(x) => return Err(e(x)),
        };
        validate(&data)?;
        let mut store = Self {
            root,
            data,
            linked: Default::default(),
        };
        store.load_link();
        Ok(store)
    }
    pub fn snapshot(&self) -> Snapshot {
        let mut snapshot = self.data.clone();
        self.add_linked_rows(&mut snapshot);
        snapshot
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    fn write(&mut self, v: Snapshot) -> R<()> {
        validate(&v)?;
        save_json(&self.root.join("coursemanager.json"), &v)?;
        self.data = v;
        Ok(())
    }
    pub fn add_semester(&mut self, n: &str) -> R<String> {
        let n = name(n)?;
        let mut d = self.data.clone();
        if d.semesters
            .iter()
            .any(|s| s.name.to_lowercase() == n.to_lowercase())
        {
            return Err("学期名称已存在".into());
        }
        let id = next_id(&mut d, 'S');
        d.semesters.push(Semester {
            id: id.clone(),
            name: n,
        });
        self.write(d)?;
        Ok(id)
    }
    pub fn add_course(&mut self, s: &str, n: &str) -> R<String> {
        let n = name(n)?;
        let mut d = self.data.clone();
        if !d.semesters.iter().any(|t| t.id == s) {
            return Err("该学期不存在".into());
        }
        if d.courses
            .iter()
            .any(|c| c.semester_id == s && c.name.to_lowercase() == n.to_lowercase())
        {
            return Err("此学期已有同名课程".into());
        }
        let id = next_id(&mut d, 'C');
        d.courses.push(Course {
            id: id.clone(),
            semester_id: s.into(),
            name: n,
        });
        self.write(d)?;
        Ok(id)
    }
    pub fn add_task(&mut self, course: &str, title: &str, due: Option<String>) -> R<()> {
        let title = name(title)?;
        let mut d = self.data.clone();
        if !d.courses.iter().any(|c| c.id == course) {
            return Err("课程不存在".into());
        }
        let due = due.filter(|x| !x.trim().is_empty());
        if due.as_deref().is_some_and(|d| !valid_date(d)) {
            return Err("截止日期无效".into());
        }
        let id = next_id(&mut d, 'T');
        d.tasks.push(Task {
            id,
            course_id: course.into(),
            title,
            due,
            done: false,
        });
        self.write(d)
    }
    pub fn set_done(&mut self, id: &str, done: bool) -> R<()> {
        let mut d = self.data.clone();
        d.tasks
            .iter_mut()
            .find(|t| t.id == id)
            .ok_or("任务不存在")?
            .done = done;
        self.write(d)
    }
    pub fn old_apply(&mut self, rows: &[LegacySemester]) -> R<usize> {
        let mut d = self.data.clone();
        let mut count = 0;
        for row in rows {
            let nm = name(&row.name)?;
            let sid = if let Some(s) = d
                .semesters
                .iter()
                .find(|s| s.name.to_lowercase() == nm.to_lowercase())
            {
                s.id.clone()
            } else {
                let id = next_id(&mut d, 'S');
                d.semesters.push(Semester {
                    id: id.clone(),
                    name: nm,
                });
                id
            };
            for c in &row.courses {
                let nm = name(c)?;
                if d.courses
                    .iter()
                    .any(|x| x.semester_id == sid && x.name.to_lowercase() == nm.to_lowercase())
                {
                    continue;
                }
                let id = next_id(&mut d, 'C');
                d.courses.push(Course {
                    id,
                    semester_id: sid.clone(),
                    name: nm,
                });
                count += 1;
            }
        }
        self.write(d)?;
        Ok(count)
    }
    fn course_dir(&self, id: &str) -> R<PathBuf> {
        let c = self
            .data
            .courses
            .iter()
            .find(|c| c.id == id)
            .ok_or("课程不存在")?;
        let s = self
            .data
            .semesters
            .iter()
            .find(|s| s.id == c.semester_id)
            .ok_or("学期不存在")?;
        safe_dir(&self.root, &course_rel(s, c))
    }
    pub fn reveal_path(&self, id: &str) -> R<PathBuf> {
        if let Some(path) = self.linked_file(id) {
            return path;
        }
        let m = self
            .data
            .materials
            .iter()
            .find(|m| m.id == id)
            .ok_or("资料不存在")?;
        let p = self.course_dir(&m.course_id)?.join(&m.saved_name);
        let confirmed = checked_file(&p)?;
        if confirmed != p || !confirmed.starts_with(&self.root) {
            return Err("资料路径异常".into());
        }
        Ok(confirmed)
    }
    pub fn import(&mut self, jobs: &[(PathBuf, String)]) -> R<ImportResult> {
        let paths = jobs.iter().map(|(p, _)| p.clone()).collect::<Vec<_>>();
        intake(&paths)?;
        let mut staged = Vec::new();
        let mut unique = HashSet::new();
        let mut total = 0u64;
        for (source, course) in jobs {
            let p = checked_file(source)?;
            let dir = self.course_dir(course)?;
            if !unique.insert((p.clone(), course.clone())) {
                continue;
            }
            let display = p
                .file_name()
                .ok_or("文件没有名称")?
                .to_string_lossy()
                .into_owned();
            let mut t = NamedTempFile::new_in(&dir).map_err(e)?;
            let (bytes, sum) = hash_copy(
                File::open(&p).map_err(e)?,
                &mut t,
                MAX_FILE.min(MAX_BYTES.saturating_sub(total)),
            )?;
            total += bytes;
            t.as_file().sync_all().map_err(e)?;
            staged.push((course.clone(), dir, display, bytes, sum, t));
        }
        let mut d = self.data.clone();
        let mut written = Vec::new();
        let mut dupe = 0;
        let result = (|| -> R<()> {
            for (course, dir, display, bytes, sum, mut tmp) in staged {
                let existing = d
                    .materials
                    .iter()
                    .filter(|m| m.course_id == course && m.bytes == bytes && m.sha256 == sum)
                    .any(|m| {
                        let p = dir.join(&m.saved_name);
                        if !same_file_under(&p, &dir) {
                            return false;
                        }
                        File::open(p)
                            .ok()
                            .and_then(|f| hash_copy(f, &mut std::io::sink(), bytes).ok())
                            .is_some_and(|(n, h)| n == bytes && h == sum)
                    });
                if existing {
                    dupe += 1;
                    continue;
                }
                let mut saved = None;
                for i in 0..9999 {
                    let p = target(&dir, &display, i);
                    match tmp.persist_noclobber(&p) {
                        Ok(_) => {
                            written.push(p.clone());
                            saved = p.file_name().map(|s| s.to_string_lossy().into_owned());
                            break;
                        }
                        Err(x) if x.error.kind() == std::io::ErrorKind::AlreadyExists => {
                            tmp = x.file;
                        }
                        Err(x) => return Err(e(x.error)),
                    }
                }
                let saved_name = saved.ok_or("重名文件太多")?;
                let id = next_id(&mut d, 'F');
                d.materials.push(Material {
                    id,
                    course_id: course,
                    name: display,
                    saved_name,
                    bytes,
                    sha256: sum,
                    legacy_location: None,
                });
            }
            self.write(d)
        })();
        if let Err(err) = result {
            let mut failed = 0;
            for p in &written {
                if fs::remove_file(p).is_err() {
                    failed += 1;
                }
            }
            return Err(if failed == 0 {
                err
            } else {
                format!("{err}；{failed} 个拷贝没能回滚，原文件未修改")
            });
        }
        Ok(ImportResult {
            copied: written.len(),
            duplicates: dupe,
        })
    }
}
fn same_file_under(p: &Path, dir: &Path) -> bool {
    p.parent() == Some(dir) && checked_file(p).is_ok_and(|x| x == p)
}

#[derive(Deserialize)]
struct LegacyRoot {
    #[serde(alias = "Semesters")]
    semesters: Vec<LegacyRef>,
}
#[derive(Deserialize)]
struct LegacyRef {
    #[serde(alias = "Name", default)]
    name: String,
    #[serde(alias = "Folder")]
    folder: String,
    #[serde(alias = "Archived", default)]
    archived: bool,
}
#[derive(Deserialize)]
struct LegacyIndex {
    #[serde(alias = "Courses")]
    courses: Vec<LegacyCourse>,
}
#[derive(Deserialize)]
struct LegacyCourse {
    #[serde(alias = "Name")]
    name: String,
    #[serde(alias = "Archived", default)]
    archived: bool,
}
pub fn old_preview(root: &Path) -> R<Vec<LegacySemester>> {
    let root = fs::canonicalize(root).map_err(e)?;
    let meta = |p: &Path| -> R<PathBuf> {
        let p = checked_file(p)?;
        if !p.starts_with(&root) {
            return Err("旧工作区路径超出所选目录".into());
        }
        Ok(p)
    };
    let config: LegacyRoot = read_json(&meta(&root.join("workspace.json"))?)?;
    if config.semesters.len() > 400 {
        return Err("旧工作区学期过多".into());
    }
    let mut result = vec![];
    for sem in config.semesters.into_iter().filter(|s| !s.archived) {
        let rel = Path::new(&sem.folder);
        if rel.as_os_str().is_empty()
            || !rel.components().all(|p| matches!(p, Component::Normal(_)))
        {
            return Err("旧工作区包含不安全的学期路径".into());
        }
        let idx: LegacyIndex = read_json(&meta(&root.join(rel).join("semester.json"))?)?;
        if idx.courses.len() > 400 {
            return Err("旧工作区中的课程过多".into());
        }
        result.push(LegacySemester {
            name: name(if sem.name.trim().is_empty() {
                &sem.folder
            } else {
                &sem.name
            })?,
            courses: idx
                .courses
                .into_iter()
                .filter(|c| !c.archived)
                .map(|c| name(&c.name))
                .collect::<R<Vec<_>>>()?,
        });
    }
    Ok(result)
}
