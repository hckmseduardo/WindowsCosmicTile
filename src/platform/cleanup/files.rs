//! Scan read-only first, then dispose only the same reviewed, single-link files.
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    ffi::{OsStr, OsString},
    fs::{self, File, OpenOptions},
    io,
    mem::size_of,
    os::windows::{ffi::OsStringExt, fs::OpenOptionsExt, io::AsRawHandle},
    path::{Component, Path, PathBuf, Prefix},
    ptr::null_mut,
    time::{Duration, SystemTime},
};
use windows_sys::{
    core::GUID,
    Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        Storage::FileSystem::*,
        System::{Com::CoTaskMemFree, Diagnostics::ToolHelp::*, WindowsProgramming::DRIVE_FIXED},
        UI::Shell::*,
    },
};

pub const LABELS: [&str; 6] = [
    "Temporary files (7+ days)",
    "Developer logs (7+ days)",
    "npm cache",
    "NuGet HTTP cache",
    "Visual Studio component cache",
    "Custom folders",
];
const TEMP: usize = 0;
const LOGS: usize = 1;
const NPM: usize = 2;
const NUGET: usize = 3;
const VISUAL_STUDIO: usize = 4;
pub const CUSTOM: usize = LABELS.len() - 1;
pub const WEEK: u64 = 7 * 24 * 3600;

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Report {
    pub freed: u64,
    pub removed: u64,
    pub skipped: u64,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Preferences {
    pub selected: [bool; LABELS.len()],
    pub folders: Vec<PathBuf>,
    pub excluded: Vec<PathBuf>,
    pub weekly: bool,
    pub last_run: u64,
    pub last_result: Option<Report>,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            selected: [true; LABELS.len()],
            folders: vec![],
            excluded: vec![],
            weekly: false,
            last_run: 0,
            last_result: None,
        }
    }
}
impl Preferences {
    pub fn due(&self, now: u64) -> bool {
        self.weekly
            && now.saturating_sub(self.last_run) >= WEEK
            && self.selected[..CUSTOM].contains(&true)
    }
    fn path() -> io::Result<PathBuf> {
        Ok(known(&FOLDERID_RoamingAppData)
            .ok_or(io::ErrorKind::NotFound)?
            .join("WindowsCosmicTile")
            .join("cleanup.json"))
    }
    pub fn load() -> io::Result<Self> {
        match fs::read(Self::path()?) {
            Ok(data) => Ok(serde_json::from_slice(&data)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }
    pub fn save(&self) -> io::Result<()> {
        let path = Self::path()?;
        let parent = path.parent().unwrap();
        fs::create_dir_all(parent)?;
        let tmp = tempfile::NamedTempFile::new_in(parent)?;
        serde_json::to_writer_pretty(tmp.as_file(), self)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path)?;
        Ok(())
    }
}
fn known(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let mut ptr = null_mut();
        let result = SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY as u32, null_mut(), &mut ptr);
        if result < 0 || ptr.is_null() {
            return None;
        }
        let mut len = 0;
        while *ptr.add(len) != 0 {
            len += 1;
        }
        let path = OsString::from_wide(std::slice::from_raw_parts(ptr, len));
        CoTaskMemFree(ptr.cast());
        Some(path.into())
    }
}
// Use component boundaries for subtree comparisons. Windows resolves picker and
// built-in paths to their long names before comparing protection rules.
fn key(p: &Path) -> PathBuf {
    PathBuf::from(p.as_os_str().to_string_lossy().to_uppercase())
}
fn plain_drive(path: &Path) -> bool {
    let mut parts = path.components();
    let Some(Component::Prefix(p)) = parts.next() else {
        return false;
    };
    let Prefix::Disk(drive) = p.kind() else {
        return false;
    };
    if parts.next() != Some(Component::RootDir)
        || !parts.all(|x| matches!(x, Component::Normal(n) if !n.to_string_lossy().contains(':')))
    {
        return false;
    }
    let root = [drive as u16, 58, 92, 0];
    unsafe { GetDriveTypeW(root.as_ptr()) == DRIVE_FIXED }
}
pub fn folder_path(path: &Path) -> io::Result<PathBuf> {
    if !plain_drive(path) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let _pins = pin_chain(path)?;
    let resolved = fs::canonicalize(path)?;
    let mut components = resolved.components();
    let Some(Component::Prefix(prefix)) = components.next() else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    let (Prefix::VerbatimDisk(drive) | Prefix::Disk(drive)) = prefix.kind() else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    let mut normal = PathBuf::from(format!("{}:\\", drive as char));
    for component in components {
        if let Component::Normal(name) = component {
            normal.push(name);
        }
    }
    Ok(normal)
}
struct Boundaries {
    personal: Vec<PathBuf>,
    private: Vec<PathBuf>,
    profiles: PathBuf,
    profile: PathBuf,
}
impl Boundaries {
    fn load() -> Option<Self> {
        // Missing required system paths must never broaden the custom scope.
        let profile = key(&known(&FOLDERID_Profile)?);
        let profiles = key(&known(&FOLDERID_UserProfiles)?);
        let mut private = Vec::new();
        for id in [
            FOLDERID_Windows,
            FOLDERID_ProgramFiles,
            FOLDERID_ProgramData,
            FOLDERID_LocalAppData,
            FOLDERID_RoamingAppData,
        ] {
            private.push(key(&known(&id)?));
        }
        private.extend(
            [
                FOLDERID_ProgramFilesX86,
                FOLDERID_LocalAppDataLow,
                FOLDERID_Public,
            ]
            .iter()
            .filter_map(known)
            .map(|p| key(&p)),
        );
        if let Some(parent) = known(&FOLDERID_LocalAppData)?.parent() {
            if parent
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("AppData"))
            {
                private.push(key(parent));
            }
        }
        let personal = [
            FOLDERID_Desktop,
            FOLDERID_Documents,
            FOLDERID_Downloads,
            FOLDERID_Pictures,
            FOLDERID_Music,
            FOLDERID_Videos,
        ]
        .iter()
        .filter_map(known)
        .map(|p| key(&p))
        .collect();
        Some(Self {
            personal,
            private,
            profiles,
            profile,
        })
    }
    fn allowed(&self, path: &Path) -> bool {
        let path = key(path);
        path.parent().is_some() && !self.profile.starts_with(&path)
            && (!path.starts_with(&self.profiles) || path.starts_with(&self.profile))
            && !self.personal.iter().any(|p| p.starts_with(&path))
            && !self.private.iter().any(|p| path.starts_with(p) || p.starts_with(&path))
            && !path.components().any(|c| matches!(c, Component::Normal(n) if n.to_string_lossy().starts_with(['.', '$'])))
    }
}
pub fn custom_allowed(path: &Path) -> bool {
    Boundaries::load().is_some_and(|b| b.allowed(path)) && !project(path)
}
fn project(path: &Path) -> bool {
    [".git", ".hg", ".svn"]
        .iter()
        .any(|marker| match fs::symlink_metadata(path.join(marker)) {
            Ok(_) => true,
            Err(e) => e.kind() != io::ErrorKind::NotFound,
        })
}
const AVOID: u32 = FILE_ATTRIBUTE_REPARSE_POINT
    | FILE_ATTRIBUTE_OFFLINE
    | FILE_ATTRIBUTE_RECALL_ON_OPEN
    | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
    | FILE_ATTRIBUTE_SYSTEM;
fn info(file: &File) -> io::Result<BY_HANDLE_FILE_INFORMATION> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(info)
}
fn pin(path: &Path) -> io::Result<File> {
    // Deny rename, deletion and writing reparse data while a descendant is used.
    let file = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let attrs = info(&file)?.dwFileAttributes;
    if attrs & (FILE_ATTRIBUTE_DIRECTORY | AVOID) != FILE_ATTRIBUTE_DIRECTORY {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(file)
}
fn pin_chain(path: &Path) -> io::Result<Vec<File>> {
    if !plain_drive(path) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    path.ancestors()
        .filter(|p| p.parent().is_some())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(pin)
        .collect()
}
#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
    id: (u32, u32, u32),
    written: u64,
    created: u64,
    len: u64,
    disk: u64,
}
fn inspect(file: &File) -> io::Result<Stamp> {
    let basic = info(file)?;
    let mut standard = FILE_STANDARD_INFO::default();
    let ok = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileStandardInfo,
            (&mut standard as *mut FILE_STANDARD_INFO).cast(),
            size_of::<FILE_STANDARD_INFO>() as u32,
        )
    };
    if ok == 0
        || standard.Directory
        || standard.DeletePending
        || standard.NumberOfLinks != 1
        || standard.AllocationSize < 0
        || (basic.nFileIndexHigh == 0 && basic.nFileIndexLow == 0)
        || basic.dwFileAttributes & (AVOID | FILE_ATTRIBUTE_READONLY) != 0
    {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let disk =
        if basic.dwFileAttributes & (FILE_ATTRIBUTE_COMPRESSED | FILE_ATTRIBUTE_SPARSE_FILE) != 0 {
            let mut compressed = FILE_COMPRESSION_INFO::default();
            let ok = unsafe {
                GetFileInformationByHandleEx(
                    file.as_raw_handle(),
                    FileCompressionInfo,
                    (&mut compressed as *mut FILE_COMPRESSION_INFO).cast(),
                    size_of::<FILE_COMPRESSION_INFO>() as u32,
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            u64::try_from(compressed.CompressedFileSize).map_err(|_| io::ErrorKind::InvalidData)?
        } else {
            standard.AllocationSize as u64
        };
    let pair = |hi: u32, lo: u32| ((hi as u64) << 32) | lo as u64;
    Ok(Stamp {
        id: (
            basic.dwVolumeSerialNumber,
            basic.nFileIndexHigh,
            basic.nFileIndexLow,
        ),
        len: standard.EndOfFile as u64,
        disk,
        written: pair(
            basic.ftLastWriteTime.dwHighDateTime,
            basic.ftLastWriteTime.dwLowDateTime,
        ),
        created: pair(
            basic.ftCreationTime.dwHighDateTime,
            basic.ftCreationTime.dwLowDateTime,
        ),
    })
}
fn visual_studio_idle() -> bool {
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snapshot, &mut entry);
        let mut idle = ok != 0;
        while ok != 0 {
            let name = &entry.szExeFile[..entry
                .szExeFile
                .iter()
                .position(|&x| x == 0)
                .unwrap_or(entry.szExeFile.len())];
            if String::from_utf16_lossy(name).eq_ignore_ascii_case("devenv.exe") {
                idle = false;
                break;
            }
            ok = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
        idle
    }
}
fn roots(prefs: &Preferences, scheduled: bool) -> Vec<(usize, PathBuf)> {
    let mut roots = Vec::new();
    if let Some(local) = known(&FOLDERID_LocalAppData) {
        for (category, tail) in [
            (TEMP, "Temp"),
            (LOGS, "npm-cache/_logs"),
            (NPM, "npm-cache/_cacache"),
            (NUGET, "NuGet/v3-cache"),
        ] {
            roots.push((category, local.join(tail)));
        }
        let vs = local.join("Microsoft/VisualStudio");
        if let Ok(_pins) = pin_chain(&vs) {
            if let Ok(instances) = fs::read_dir(vs) {
                for instance in instances.flatten() {
                    roots.push((VISUAL_STUDIO, instance.path().join("ComponentModelCache")));
                }
            }
        }
    }
    if let Some(roaming) = known(&FOLDERID_RoamingAppData) {
        roots.push((LOGS, roaming.join("Code/logs")));
    }
    if !scheduled {
        roots.extend(
            prefs
                .folders
                .iter()
                .filter_map(|p| folder_path(p).ok())
                .filter(|p| custom_allowed(p))
                .map(|p| (CUSTOM, p)),
        );
    }
    roots
}

struct Folder {
    root: PathBuf,
    files: Vec<Entry>,
}
struct Entry {
    name: OsString,
    stamp: Stamp,
    category: usize,
}
#[derive(Default)]
pub struct Scan {
    entries: BTreeMap<PathBuf, Folder>,
    pub bytes: [u64; LABELS.len()],
    pub counts: [u64; LABELS.len()],
    pub skipped: u64,
}
impl Scan {
    pub fn selected(&self, selected: &[bool; LABELS.len()]) -> (u64, u64) {
        (0..LABELS.len())
            .filter(|&i| selected[i])
            .fold((0, 0), |(b, n), i| (b + self.bytes[i], n + self.counts[i]))
    }
}
struct Walker {
    plan: Scan,
    root: PathBuf,
    seen: HashSet<(u32, u32, u32)>,
    excluded: Vec<PathBuf>,
    cutoff: SystemTime,
}
impl Walker {
    fn visit(&mut self, dir: &Path, category: usize, depth: usize) -> io::Result<()> {
        if depth > 128 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let _pin = pin(dir)?;
        if self.excluded.iter().any(|p| key(dir).starts_with(p)) || project(dir) {
            return Ok(());
        }
        for entry in fs::read_dir(dir)? {
            if entry.and_then(|e| self.entry(e, category, depth)).is_err() {
                self.plan.skipped += 1;
            }
        }
        Ok(())
    }
    fn entry(&mut self, entry: fs::DirEntry, category: usize, depth: usize) -> io::Result<()> {
        use std::os::windows::fs::MetadataExt;
        let meta = entry.metadata()?;
        if meta.file_attributes() & AVOID != 0 {
            return Ok(());
        }
        let path = entry.path();
        if meta.is_dir() {
            if category == CUSTOM && entry.file_name().to_string_lossy().starts_with(['.', '$']) {
                return Ok(());
            }
            return self.visit(&path, category, depth + 1);
        }
        if !meta.is_file() {
            return Ok(());
        }
        if matches!(category, TEMP | LOGS) {
            let ext = path.extension().and_then(OsStr::to_str).unwrap_or("");
            let matches = if category == TEMP {
                ext.eq_ignore_ascii_case("tmp") || ext.eq_ignore_ascii_case("temp")
            } else {
                ext.eq_ignore_ascii_case("log")
            };
            if !matches || meta.modified()? > self.cutoff {
                return Ok(());
            }
        }
        let file = OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(&path)?;
        if matches!(category, TEMP | LOGS) && file.metadata()?.modified()? > self.cutoff {
            return Ok(());
        }
        let stamp = inspect(&file)?;
        if self.seen.insert(stamp.id) {
            self.plan
                .entries
                .entry(path.parent().unwrap().into())
                .or_insert_with(|| Folder {
                    root: self.root.clone(),
                    files: Vec::new(),
                })
                .files
                .push(Entry {
                    name: entry.file_name(),
                    stamp,
                    category,
                });
            self.plan.bytes[category] += stamp.disk;
            self.plan.counts[category] += 1;
        }
        Ok(())
    }
}
pub fn scan(prefs: &Preferences, scheduled: bool) -> Scan {
    scan_roots(
        prefs,
        scheduled,
        roots(prefs, scheduled),
        visual_studio_idle(),
    )
}
fn scan_roots(
    prefs: &Preferences,
    scheduled: bool,
    roots: Vec<(usize, PathBuf)>,
    vs_idle: bool,
) -> Scan {
    let mut walker = Walker {
        plan: Scan::default(),
        root: PathBuf::new(),
        seen: HashSet::new(),
        excluded: prefs.excluded.iter().map(|p| key(p)).collect(),
        cutoff: SystemTime::now() - Duration::from_secs(WEEK),
    };
    for (category, root) in roots {
        if scheduled && (!prefs.selected[category] || category == CUSTOM) {
            continue;
        }
        if category == VISUAL_STUDIO && !vs_idle {
            walker.plan.skipped += 1;
            continue;
        }
        walker.root.clone_from(&root);
        if let Err(e) = pin_chain(&root).and_then(|_pins| walker.visit(&root, category, 0)) {
            if e.kind() != io::ErrorKind::NotFound {
                walker.plan.skipped += 1;
            }
        }
    }
    walker.plan
}
fn remove(dir: &Path, entry: &Entry) -> io::Result<u64> {
    let file = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES | DELETE)
        .share_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(dir.join(&entry.name))?;
    let stamp = inspect(&file)?;
    if stamp != entry.stamp {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let disposition = FILE_DISPOSITION_INFO { DeleteFile: true };
    let ok = unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileDispositionInfo,
            (&disposition as *const FILE_DISPOSITION_INFO).cast(),
            size_of::<FILE_DISPOSITION_INFO>() as u32,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    drop(file);
    Ok(stamp.disk)
}
pub fn clean(plan: Scan, prefs: &Preferences) -> Report {
    let vs_idle = visual_studio_idle();
    let mut report = Report {
        skipped: plan.skipped,
        ..Default::default()
    };
    for (dir, folder) in plan.entries {
        let selected = folder.files.iter().filter(|e| prefs.selected[e.category]);
        let pins = pin_chain(&dir);
        if pins.is_err()
            || prefs.excluded.iter().any(|p| key(&dir).starts_with(key(p)))
            || dir
                .ancestors()
                .take_while(|p| p.starts_with(&folder.root))
                .any(project)
        {
            report.skipped += selected.count() as u64;
            continue;
        }
        for entry in selected {
            if entry.category == VISUAL_STUDIO && !vs_idle {
                report.skipped += 1;
                continue;
            }
            match remove(&dir, entry) {
                Ok(bytes) => {
                    report.freed += bytes;
                    report.removed += 1;
                }
                Err(_) => report.skipped += 1,
            }
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> tempfile::TempDir {
        tempfile::Builder::new()
            .prefix("cosmictile-cleanup-")
            .tempdir()
            .unwrap()
    }
    fn write(path: &Path) {
        fs::write(path, [5; 8192]).unwrap();
    }
    #[test]
    fn clean_only_unchanged_reviewed_files_and_account_for_skips() {
        let tmp = fixture();
        let root = tmp.path();
        for name in ["ready", "changed", "missing", "locked", "linked"] {
            write(&root.join(name));
        }
        fs::hard_link(root.join("linked"), root.join("other-name")).unwrap();
        let keep = root.join("keep");
        fs::create_dir(&keep).unwrap();
        write(&keep.join("excluded"));
        let prefs = Preferences {
            excluded: vec![keep],
            ..Default::default()
        };
        let plan = scan_roots(
            &prefs,
            false,
            vec![(CUSTOM, root.into()), (CUSTOM, root.into())],
            true,
        );
        assert_eq!(plan.counts[CUSTOM], 4);
        let ready = File::open(root.join("ready")).unwrap();
        let allocated = inspect(&ready).unwrap().disk;
        drop(ready);
        fs::write(root.join("changed"), "updated").unwrap();
        fs::remove_file(root.join("missing")).unwrap();
        write(&root.join("new"));
        let _locked = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(root.join("locked"))
            .unwrap();
        let result = clean(plan, &prefs);
        assert_eq!((result.removed, result.freed), (1, allocated));
        assert!(result.skipped >= 3);
        assert!(!root.join("ready").exists());
        for name in [
            "linked",
            "other-name",
            "locked",
            "changed",
            "keep/excluded",
            "new",
        ] {
            assert!(root.join(name).is_file());
        }
    }
    #[test]
    fn age_extension_selection_and_weekly_scope() {
        let tmp = fixture();
        let prefs = Preferences {
            weekly: true,
            last_run: 123,
            ..Default::default()
        };
        let roots: Vec<_> = (0..LABELS.len())
            .map(|i| {
                let p = tmp.path().join(i.to_string());
                fs::create_dir(&p).unwrap();
                (i, p)
            })
            .collect();
        let old = SystemTime::now() - Duration::from_secs(WEEK + 60);
        for (_, p) in &roots {
            for name in ["old.tmp", "old.log", "old.txt", "new.log"] {
                let path = p.join(name);
                write(&path);
                if name.starts_with("old") {
                    File::options()
                        .write(true)
                        .open(path)
                        .unwrap()
                        .set_modified(old)
                        .unwrap();
                }
            }
        }
        assert!(!Preferences::default().due(u64::MAX));
        assert!(!prefs.due(122 + WEEK));
        assert!(prefs.due(123 + WEEK));
        let plan = scan_roots(&prefs, false, roots.clone(), true);
        assert_eq!(plan.counts, [1, 1, 4, 4, 4, 4]);
        let mut prefs = prefs;
        prefs.selected[2] = false;
        let plan = scan_roots(&prefs, true, roots.clone(), false);
        assert_eq!(plan.counts, [1, 1, 0, 4, 0, 0]);
        let result = clean(plan, &prefs);
        assert_eq!(result.removed, 6);
        assert!(roots[CUSTOM].1.join("old.tmp").exists());
        assert!(roots[1].1.join("new.log").exists());
    }
    #[test]
    fn junction_inserted_after_analysis_cannot_redirect_cleanup() {
        let tmp = fixture();
        let root = tmp.path().join("scope");
        let child = root.join("batch");
        fs::create_dir_all(&child).unwrap();
        write(&child.join("file"));
        let prefs = Preferences::default();
        let plan = scan_roots(&prefs, false, vec![(CUSTOM, root.clone())], true);
        assert_eq!(plan.counts[CUSTOM], 1);
        let moved = tmp.path().join("moved");
        fs::rename(&child, &moved).unwrap();
        // Directory junctions work on NTFS without symlink creation privileges.
        let made = std::process::Command::new("cmd")
            .current_dir(tmp.path())
            .args(["/d", "/c", "mklink", "/j", r"scope\batch", "moved"])
            .output()
            .unwrap();
        assert!(
            made.status.success(),
            "could not create NTFS fixture junction: {}",
            String::from_utf8_lossy(&made.stderr)
        );
        assert!(child.join("file").is_file());
        assert_eq!(clean(plan, &prefs).removed, 0);
        assert_eq!(
            scan_roots(&prefs, false, vec![(CUSTOM, root)], true).counts[CUSTOM],
            0
        );
        assert!(moved.join("file").exists());
    }
    #[test]
    fn protected_roots_and_changed_directory_are_preserved() {
        let tmp = fixture();
        let root = tmp.path();
        let output = root.join("output");
        fs::create_dir(&output).unwrap();
        write(&output.join("data"));
        let project = root.join("repository");
        fs::create_dir_all(project.join(".git")).unwrap();
        write(&project.join("source"));
        let prefs = Preferences::default();
        let plan = scan_roots(&prefs, false, vec![(CUSTOM, root.into())], true);
        assert_eq!(plan.counts[CUSTOM], 1);
        fs::rename(&output, root.join("moved")).unwrap();
        fs::create_dir(&output).unwrap();
        write(&output.join("data"));
        let result = clean(plan, &prefs);
        assert_eq!(result.removed, 0);
        assert!(output.join("data").exists());
        assert!(root.join("moved/data").exists());
        assert!(!custom_allowed(&known(&FOLDERID_Profile).unwrap()));
        assert!(!custom_allowed(&known(&FOLDERID_Windows).unwrap()));
        assert!(!custom_allowed(Path::new(r"C:\")));
        assert!(!plain_drive(Path::new(r"\\server\share\folder")));
    }
}
