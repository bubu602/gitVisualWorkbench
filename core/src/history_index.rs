//! Session-local, explicit preview index. Only this module writes, exclusively in a
//! freshly created temp bare repository. The user's object database is an alternate
//! read-only source; never run init/commit-graph in the original repository.
use crate::{cache_lease, git::{self, Cancel, Context, Git}};
use crate::pb::{ErrorCode, Failure, HistoryIndex, PrepareHistoryIndex};
use fs2::available_space;
use std::{fs, io::Read, path::{Path, PathBuf}, time::{Duration, Instant}};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

const MIB: u64 = 1024 * 1024;
pub(crate) const MAX_COMMITS: u64 = 1_000_000;
pub(crate) const MAX_BYTES: u64 = 128 * MIB;
const MIN_FREE_DISK: u64 = 512 * MIB;
const MIN_START_RAM: u64 = 1536 * MIB;
const MIN_RUNNING_RAM: u64 = 512 * MIB;
const MAX_GIT_RSS: u64 = 768 * MIB;
pub(crate) const INDEX_TIMEOUT: Duration = Duration::from_secs(120);
const MAX_CONFIG: u64 = MIB;

type Result<T> = std::result::Result<T, Failure>;
fn unsupported() -> Failure { git::failure(ErrorCode::Unsupported, "此仓库暂不支持私有历史索引；仍可使用原始只读查询") }
fn stale() -> Failure { git::failure(ErrorCode::StaleContext, "历史索引的仓库或配置已变化；请刷新，不会自动混用分页结果") }
fn resource(message: &str) -> Failure { git::failure(ErrorCode::ResourceLimit, message) }
fn failed() -> Failure { git::failure(ErrorCode::GitFailed, "私有历史索引建立失败；原仓库未被写入") }

#[derive(Debug)]
struct SourceState {
    objects: PathBuf,
    objects_line: String,
    git_dir: PathBuf,
    config: Vec<u8>,
}
pub(crate) struct PrivateIndex {
    // The directory is unique and never reused across contexts or accepted from IPC.
    dir: cache_lease::Cache,
    source: SourceState,
    pub(crate) id: u64,
    pub(crate) scope: String,
    pub(crate) count: u64,
    pub(crate) bytes: u64,
    pub(crate) elapsed_ms: u64,
}
impl PrivateIndex {
    pub(crate) fn begin_use(&self) -> Result<cache_lease::Use<'_>> {
        self.dir.begin().map_err(|_| resource("无法安全更新私有索引使用状态"))
    }
    pub(crate) fn mark_idle(&self) { let _ = self.dir.mark_idle(); }
    pub(crate) fn objects(&self) -> PathBuf { self.dir.path().join("objects") }
    pub(crate) fn response(&self, ctx: &Context) -> HistoryIndex {
        HistoryIndex { index_id: self.id, tree_id: ctx.repo.tree_id.clone(), scope: self.scope.clone(),
            commit_count: self.count, cache_bytes: self.bytes, elapsed_ms: self.elapsed_ms }
    }
    pub(crate) fn check(&self) -> Result<()> {
        let state = &self.source;
        if state.objects.canonicalize().map_err(|_| stale())? != state.objects ||
           state.git_dir.canonicalize().map_err(|_| stale())? != state.git_dir {
            return Err(stale());
        }
        if check_markers(&state.git_dir, &state.objects).is_err() ||
           read_config(&state.git_dir).map_err(|_| stale())? != state.config {
            return Err(stale());
        }
        // Never silently fall back mid-page if the private graph was removed.
        let graph = self.objects().join("info/commit-graph");
        let meta = fs::symlink_metadata(graph).map_err(|_| stale())?;
        if !meta.file_type().is_file() || meta.len() != self.bytes {
            return Err(stale());
        }
        Ok(())
    }
}
// Git for Windows expects ordinary native paths rather than Rust's extended
// canonical path prefix. Preserve UNC paths and never pass a relative path.
pub(crate) fn git_path(path: &Path) -> Result<String> {
    let value = path.to_str().ok_or_else(unsupported)?;
    #[cfg(windows)]
    let value = if let Some(rest) = value.strip_prefix(r"\\?\UNC\") {
        format!("//{}", rest.replace('\\', "/"))
    } else {
        value.strip_prefix(r"\\?\").unwrap_or(value).replace('\\', "/")
    };
    #[cfg(not(windows))]
    let value = value.to_owned();
    Ok(value)
}
fn absent(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Err(v) if v.kind() == std::io::ErrorKind::NotFound => Ok(()),
        _ => Err(unsupported()),
    }
}
fn check_markers(git_dir: &Path, objects: &Path) -> Result<()> {
    // Reject semantics not covered by this first index implementation. Never traverse
    // borrowed/partial storage, grafted/shallow history or separate worktree settings.
    for path in ["shallow", "info/grafts", "config.worktree"] {
        absent(&git_dir.join(path))?;
    }
    for path in ["info/alternates", "info/http-alternates"] {
        absent(&objects.join(path))?;
    }
    let pack = objects.join("pack");
    let meta = fs::symlink_metadata(&pack).map_err(|_| unsupported())?;
    if !meta.file_type().is_dir() { return Err(unsupported()); }
    for (i, entry) in fs::read_dir(&pack).map_err(|_| unsupported())?.enumerate() {
        if i >= 20_000 { return Err(resource("对象包目录超出私有索引检查预算")); }
        let entry = entry.map_err(|_| unsupported())?;
        if entry.path().extension().is_some_and(|v| v == "promisor") { return Err(unsupported()); }
    }
    Ok(())
}
fn read_config(git_dir: &Path) -> Result<Vec<u8>> {
    let path = git_dir.join("config");
    let meta = fs::symlink_metadata(&path).map_err(|_| unsupported())?;
    if !meta.file_type().is_file() || meta.len() > MAX_CONFIG { return Err(unsupported()); }
    let file = fs::File::open(path).map_err(|_| unsupported())?;
    let mut data = Vec::new();
    file.take(MAX_CONFIG + 1).read_to_end(&mut data).map_err(|_| unsupported())?;
    if data.len() as u64 > MAX_CONFIG { return Err(unsupported()); }
    Ok(data)
}
async fn source(git: &Git, ctx: &Context, cancel: &Cancel) -> Result<SourceState> {
    if ctx.repo.shallow || ctx.repo.git_dir != ctx.repo.common_dir { return Err(unsupported()); }
    let git_dir = PathBuf::from(&ctx.repo.git_dir);
    let raw = git.query(ctx.cwd(), &["rev-parse", "--path-format=absolute", "--git-path", "objects"], cancel).await?;
    let value = std::str::from_utf8(&raw).map_err(|_| unsupported())?.strip_suffix('\n').ok_or_else(unsupported)?;
    // Git emits its native absolute path syntax (including C:/ on Windows).
    // An alternates file is line-oriented: reject CR/LF/NUL and ambiguous paths.
    if value.is_empty() || value.len() > 8192 || value.chars().any(|c| matches!(c, '\r'|'\n'|'\0')) ||
       !Path::new(value).is_absolute() { return Err(unsupported()); }
    let path = PathBuf::from(value);
    let expected = git_dir.join("objects");
    let md = fs::symlink_metadata(&expected).map_err(|_| unsupported())?;
    let objects = path.canonicalize().map_err(|_| unsupported())?;
    if !md.file_type().is_dir() || objects != expected.canonicalize().map_err(|_| unsupported())? {
        return Err(unsupported());
    }
    check_markers(&git_dir, &objects)?;
    let config = read_config(&git_dir)?;
    // Includes can change independently of this file; partial clone settings can
    // enable lazy object fetching. Conservatively reject both even with networking off.
    let (status, _) = git.run_status(Some(ctx.cwd()), &["config".into(), "--local".into(), "--no-includes".into(),
        "--get-regexp".into(), "^(include\\..*|includeif\\..*|extensions\\.partialclone|extensions\\.worktreeconfig|remote\\..*\\.promisor)$".into()], cancel.clone()).await?;
    if status != Some(1) { return Err(unsupported()); }
    if read_config(&git_dir)? != config { return Err(stale()); }
    Ok(SourceState { objects, objects_line: value.to_owned(), git_dir, config })
}
fn reserve_disk(path: &Path) -> Result<()> {
    if available_space(path).map_err(|_| resource("无法核验索引缓存可用空间"))? < MIN_FREE_DISK {
        return Err(resource("私有索引需要至少 512 MiB 可用磁盘空间"));
    }
    Ok(())
}
fn reserve_memory() -> Result<()> {
    let mut system = System::new();
    system.refresh_memory();
    if system.available_memory() < MIN_START_RAM {
        return Err(resource("系统可用内存不足 1.5 GiB，未启动私有索引"));
    }
    Ok(())
}
// Monitoring is best-effort sampling, not a kernel hard cap. The hard bounded
// commit-count, time and output limits apply independently. No fake RSS claims.
pub(crate) async fn watch_resources(observation:crate::process_isolation::ResourceObservation, cache_dir: Option<&Path>, index_mode: bool) -> Result<(Option<i32>, Vec<u8>)> {
    let mut system = System::new();
    #[cfg(unix)]let pid=Pid::from_u32(observation.pid);
    loop {
        tokio::time::sleep(Duration::from_millis(100)).await;
        system.refresh_memory();
        // Slow queries (including the non-indexed fallback) receive process-tree
        // sampling. The monitor only returns a failure; it never kills by PID.
        #[cfg(windows)]
        let rss={
            let members=observation.members().map_err(|_|resource("无法核验隔离 Git 作业内进程，已停止"))?;
            if members.ids.len()>128{return Err(resource("Git 子进程数量超过采样预算，已停止"));}
            let ids=members.ids.iter().map(|id|Pid::from_u32(*id)).collect::<Vec<_>>();
            // Do not retain a sysinfo process cache across Windows samples:
            // a numeric PID could have been reused between admitted lists.
            let mut sampled=System::new();
            if !ids.is_empty(){sampled.refresh_processes_specifics(ProcessesToUpdate::Some(&ids),true,ProcessRefreshKind::nothing().with_memory());}
            let mut rss=0u64;
            for id in &members.ids{
                if !members.is_live(*id).map_err(|_|resource("隔离 Git 进程身份无法核验，已停止"))?{continue;}
                let p=sampled.process(Pid::from_u32(*id)).ok_or_else(||resource("隔离 Git 进程内存无法核验，已停止"))?;
                let bytes=p.memory();if bytes==0{return Err(resource("隔离 Git 进程内存无法核验，已停止"));}
                rss=rss.saturating_add(bytes);
            }
            rss
        };
        #[cfg(unix)]
        let rss={
            system.refresh_processes_specifics(ProcessesToUpdate::All, true,
            ProcessRefreshKind::nothing().with_memory());
            let mut children = std::collections::HashMap::<Pid, Vec<Pid>>::new();
            for (id, p) in system.processes() {
                if let Some(parent) = p.parent() { children.entry(parent).or_default().push(*id); }
            }
            let mut stack = vec![pid];
            let mut seen = std::collections::HashSet::new();
            let mut rss = 0u64;
            while let Some(id) = stack.pop() {
                if !seen.insert(id) { continue; }
                if seen.len() > 128 { return Err(resource("Git 子进程数量超过采样预算，已停止")); }
                if let Some(p) = system.process(id) { rss = rss.saturating_add(p.memory()); }
                if let Some(ids) = children.get(&id) { stack.extend(ids); }
            }
            rss
        };
        if (index_mode && system.available_memory() < MIN_RUNNING_RAM) || rss > MAX_GIT_RSS {
            return Err(resource("Git 查询进程树内存采样超过预算，已停止"));
        }
        if let Some(dir) = cache_dir {
            let info = dir.join("objects/info");
            // Only the freshly created private cache is examined. Git may write
            // a temporary commit-graph lock file prior to atomically publishing it.
            let mut bytes=0u64;
            if let Ok(entries)=fs::read_dir(info) {
                for (i, entry) in entries.enumerate() {
                    if i>128 { return Err(resource("私有索引临时文件超过预算")); }
                    let entry=entry.map_err(|_| failed())?;
                    if let Ok(meta)=entry.metadata() { bytes=bytes.saturating_add(meta.len()); }
                }
            }
            if bytes>MAX_BYTES || available_space(dir).map_err(|_| failed())? < 128*MIB {
                return Err(resource("私有索引磁盘预算不足，已停止"));
            }
        }
    }
}
pub(crate) async fn prepare(git: &Git, ctx: &Context, q: &PrepareHistoryIndex,
                            id: u64, cancel: Cancel) -> Result<PrivateIndex> {
    let began=Instant::now();
    let remaining = || INDEX_TIMEOUT.checked_sub(began.elapsed())
        .filter(|d| !d.is_zero())
        .ok_or_else(|| git::failure(ErrorCode::Timeout,"私有索引构建超时；未自动重试"));
    git.check_context(ctx,&q.tree_id,&cancel).await?;
    let roots=git::history_roots(ctx,&q.scope)?;
    if roots.is_empty() { return Err(unsupported()); }
    let source=source(git,ctx,&cancel).await?;
    reserve_memory()?;
    // Reject TEMP under the user's root/metadata before creating even one file.
    let temp=std::env::temp_dir().canonicalize().map_err(|_| failed())?;
    if temp.starts_with(ctx.cwd()) || temp.starts_with(&source.git_dir) ||
       temp.starts_with(&source.objects) { return Err(unsupported()); }
    cache_lease::reclaim(&temp, &[ctx.cwd(), &source.git_dir, &source.objects]);
    reserve_disk(&temp)?;
    let dir=cache_lease::Cache::new(&temp).map_err(|_| failed())?;
    let root=dir.path();
    // Disable templates and never use a user supplied destination or ref.
    let init=vec!["init".into(),"--bare".into(),"--template=".into(),"--initial-branch=main".into(),
        format!("--object-format={}",ctx.repo.object_format),".".into()];
    git.run_index_command(root,&init,None,cancel.clone(),None,remaining()?).await?;
    let alternate=root.join("objects/info/alternates");
    use std::io::Write;
    let mut file=fs::OpenOptions::new().write(true).create_new(true).open(&alternate).map_err(|_| failed())?;
    writeln!(file,"{}",source.objects_line).map_err(|_| failed())?;
    drop(file);
    let input=roots.iter().map(|oid| format!("{oid}\n")).collect::<String>().into_bytes();
    // Preflight a bounded number of reachable commits before graph construction.
    let count_args=vec!["-c".into(),"core.commitGraph=false".into(),"rev-list".into(),"--count".into(),format!("--max-count={}",MAX_COMMITS+1),"--stdin".into()];
    let out=git.run_index_command(root,&count_args,Some(input.clone()),cancel.clone(),None,remaining()?).await?;
    let count=std::str::from_utf8(&out).ok().and_then(|s|s.trim().parse::<u64>().ok()).ok_or_else(failed)?;
    if count==0 || count>MAX_COMMITS { return Err(resource("私有历史索引限 100 万条可达提交；请选择更小范围")); }
    let args=vec!["-c".into(),"core.commitGraph=true".into(),"commit-graph".into(),"write".into(),
        "--stdin-commits".into(),"--no-progress".into(),"--no-changed-paths".into()];
    git.run_index_command(root,&args,Some(input),cancel.clone(),Some(root),remaining()?).await?;
    let graph=root.join("objects/info/commit-graph");
    let meta=fs::symlink_metadata(&graph).map_err(|_| failed())?;
    if !meta.file_type().is_file() || meta.len()==0 || meta.len()>MAX_BYTES {
        return Err(resource("生成的私有索引超过 128 MiB 预算"));
    }
    // Verify original config and storage markers again before publishing. No
    // index is returned on cancellation, failure or context change.
    let result=PrivateIndex{dir,source,id,scope:q.scope.clone(),count,bytes:meta.len(),
        elapsed_ms:began.elapsed().as_millis() as u64};
    result.check()?;
    git.check_context(ctx,&q.tree_id,&cancel).await?;
    remaining()?;
    if *cancel.borrow() { return Err(git::failure(ErrorCode::Canceled,"私有索引已取消")); }
    let _ = result.dir.seal();
    Ok(result)
}
