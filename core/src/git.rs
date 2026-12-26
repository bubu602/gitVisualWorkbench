//! Read-only Git allowlist. Never forward arbitrary CLI arguments or raw stderr.
use crate::history_index::{self, PrivateIndex};
use crate::{cache_lease, staged_index};
use crate::process_isolation;
use crate::pb::{Branch, CommitDetail, ErrorCode, Failure, FileStat, HistoryBatch, Repository, Revision, StagedChangeKind, StagedFile, StagedList};
use sha2::{Digest, Sha256};
use std::{collections::HashSet, path::{Path, PathBuf}, process::Stdio, sync::Arc, time::Duration};
use tokio::{io::{AsyncRead, AsyncReadExt, AsyncWriteExt}, process::Command, sync::watch};

const OUTPUT_LIMIT: usize = 512 * 1024;
const STDERR_LIMIT: usize = 32 * 1024;
const PAGE_MAX: u32 = 200;
pub const HISTORY_MAX: u32 = 5_000;
const BRANCH_MAX: usize = 100;
const FORMAT: &str = "--format=tformat:%H%x00%P%x00%an%x00%aI%x00%s%x00%cn%x00%cI";
type Result<T> = std::result::Result<T, Failure>;
pub type Cancel = watch::Receiver<bool>;

pub fn failure(code: ErrorCode, message: &str) -> Failure {
    Failure { code: code as i32, message: message.into() }
}
fn canceled() -> Failure { failure(ErrorCode::Canceled, "查询已取消") }
fn failed() -> Failure { failure(ErrorCode::GitFailed, "Git 查询失败；请检查仓库与本地 Git 配置") }
fn limited() -> Failure { failure(ErrorCode::ResourceLimit, "结果超过安全预算；请缩小查询范围") }
fn invalid() -> Failure { failure(ErrorCode::InvalidRequest, "请求参数无效") }
fn unsupported() -> Failure { failure(ErrorCode::Unsupported, "当前仓库格式或路径暂不支持") }

#[derive(Clone)]
pub struct Git { exe: PathBuf, pub version: String }
#[derive(Clone)]
pub struct Context { pub repo: Repository, cwd: PathBuf, oid_len: usize, head_ref_raw: String, index: Option<Arc<PrivateIndex>> }
impl Context {
    pub(crate) fn cwd(&self) -> &Path { &self.cwd }
    pub fn discard_index(&mut self) { self.index = None; }
    /// Main loop calls only after a quiet interval. The worker holds a clone
    /// of this specific index; it cannot affect a newly opened context.
    pub fn schedule_index_idle(&self) {
        if let Some(index) = self.index.clone() {
            // Disk sync may block. Keep the IPC event loop responsive. The
            // lease mutex serializes this with begin; active uses reject IDLE.
            let _ = tokio::task::spawn_blocking(move || index.mark_idle());
        }
    }
}

pub(crate) fn history_roots(ctx: &Context, scope: &str) -> Result<Vec<String>> {
        let mut roots = Vec::new();
        match scope {
            "" => { if !ctx.repo.head_oid.is_empty() { roots.push(ctx.repo.head_oid.clone()); } },
            "*" => {
                if ctx.repo.branches_truncated { return Err(failure(ErrorCode::ResourceLimit, "分支过多：请仅查看 HEAD 或选定分支")); }
                roots.extend(ctx.repo.branches.iter().map(|b| b.oid.clone()));
                if !ctx.repo.head_oid.is_empty() { roots.push(ctx.repo.head_oid.clone()); }
            },
            oid if ctx.repo.branches.iter().any(|b| b.oid == oid) => roots.push(oid.into()),
            _ => return Err(invalid())
        }
        let mut seen = HashSet::new();
        roots.retain(|oid| seen.insert(oid.clone()));
    Ok(roots)
}

async fn collect<R: AsyncRead + Unpin>(mut r: R, cap: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut chunk = [0_u8; 8192];
    loop {
        let n = r.read(&mut chunk).await.map_err(|_| failed())?;
        if n == 0 { return Ok(bytes); }
        if bytes.len() + n > cap { return Err(limited()); }
        bytes.extend_from_slice(&chunk[..n]);
    }
}

impl Git {
    pub async fn probe(executable: &str, cancel: Cancel) -> Result<Self> {
        let path = Path::new(executable);
        if !path.is_absolute() || !path.is_file() {
            return Err(failure(ErrorCode::GitUnavailable, "请选择可信 Git 可执行文件的绝对路径"));
        }
        #[cfg(windows)]
        if !path.extension().is_some_and(|s| s.eq_ignore_ascii_case("exe")) {
            return Err(failure(ErrorCode::GitUnavailable, "Windows 仅支持 Git EXE 文件"));
        }
        let exe = path.canonicalize().map_err(|_| failure(ErrorCode::GitUnavailable, "无法定位 Git"))?;
        let mut git = Self { exe, version: String::new() };
        let bytes = git.run(None, &["--version".into()], cancel).await?;
        let version = std::str::from_utf8(&bytes).map_err(|_| failed())?.trim();
        let number = version.strip_prefix("git version ").ok_or_else(failed)?;
        let mut parts = number.split('.');
        let major = parts.next().and_then(|p| p.parse::<u32>().ok()).ok_or_else(failed)?;
        let minor = parts.next().and_then(|p| p.parse::<u32>().ok()).ok_or_else(failed)?;
        // Conservative P0 version floor; never lower Git security policy.
        if major < 2 || (major == 2 && minor < 45) {
            return Err(failure(ErrorCode::Unsupported, "P0 需要 Git 2.45 或更新版本"));
        }
        git.version = display(version, 100);
        Ok(git)
    }

    fn command(&self, cwd: Option<&Path>, args: &[String]) -> Command {
        let mut command = Command::new(&self.exe);
        if let Some(cwd) = cwd { command.current_dir(cwd); }
        // Remove ambient Git routing/credential/trace configuration. No shell or pager.
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().to_ascii_uppercase().starts_with("GIT_") {
                command.env_remove(key);
            }
        }
        command.env("LC_ALL", "C")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" })
            .env("GIT_ATTR_NOSYSTEM", "1")
            .env("GIT_ALLOW_PROTOCOL", "")
            .env("GIT_PROTOCOL_FROM_USER", "0")
            .env("GIT_NO_LAZY_FETCH", "1")
            .arg("--no-pager").arg("--no-replace-objects")
            .arg("-c").arg(if cfg!(windows) { "core.attributesFile=NUL" } else { "core.attributesFile=/dev/null" })
            .args(["-c", "core.fsmonitor=false", "-c", "protocol.allow=never",
                   "-c", "maintenance.auto=false", "-c", "gc.auto=0",
                   "-c", "log.showSignature=false", "-c", "core.quotePath=true"])
            .args(args)
            .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped())
            .kill_on_drop(true);
        command
    }

    pub(crate) async fn run_status(&self, cwd: Option<&Path>, args: &[String], cancel: Cancel)
        -> Result<(Option<i32>, Vec<u8>)> {
        self.run_input(cwd, args, None, cancel).await
    }
    async fn run_input(&self, cwd: Option<&Path>, args: &[String], input: Option<Vec<u8>>, cancel: Cancel)
        -> Result<(Option<i32>, Vec<u8>)> {
        self.run_child(self.command(cwd, args), input, cancel, Duration::from_secs(15), false, None).await
    }
    pub(crate) async fn run_index_command(&self, cwd: &Path, args: &[String], input: Option<Vec<u8>>,
        cancel: Cancel, cache_dir: Option<&Path>, timeout: Duration) -> Result<Vec<u8>> {
        let (code, out) = self.run_child(self.command(Some(cwd), args), input, cancel,
            timeout, true, cache_dir).await?;
        if code == Some(0) { Ok(out) } else { Err(failed()) }
    }
    async fn run_child(&self, mut command: Command, input: Option<Vec<u8>>, mut cancel: Cancel,
        timeout: Duration, monitor: bool, cache_dir: Option<&Path>) -> Result<(Option<i32>, Vec<u8>)> {
        if *cancel.borrow() { return Err(canceled()); }
        if input.is_some() { command.stdin(Stdio::piped()); }
        let (mut child, mut isolation) = process_isolation::spawn(command).await.map_err(|_| {
            failure(ErrorCode::GitUnavailable, "无法启动受资源约束的 Git 进程；未降级为非隔离执行")
        })?;
        let pid = child.id().ok_or_else(failed)?;
        let stdout = child.stdout.take().ok_or_else(failed)?;
        let stderr = child.stderr.take().ok_or_else(failed)?;
        let stdin = child.stdin.take();
        let outcome = tokio::select! {
            biased;
            _ = cancel.changed() => Err(canceled()),
            result = tokio::time::timeout(timeout, async {
                let (out, err, status, _) = tokio::try_join!(
                    collect(stdout, OUTPUT_LIMIT),
                    collect(stderr, STDERR_LIMIT),
                    async { isolation.wait(&mut child).await.map_err(|_| failed()) },
                    async {
                        if let (Some(bytes), Some(mut pipe)) = (input, stdin) {
                            pipe.write_all(&bytes).await.map_err(|_| failed())?;
                            pipe.shutdown().await.map_err(|_| failed())?;
                        }
                        Ok::<(), Failure>(())
                    }
                )?;
                // A private graph must not silently degrade after a Git warning.
                if monitor && !err.is_empty() && status.success() { return Err(failed()); }
                Ok((status.code(), out))
            }) => result.unwrap_or_else(|_| Err(failure(ErrorCode::Timeout, "查询超时；未自动重试"))),
            result = history_index::watch_resources(pid, cache_dir, monitor) => result
        };
        if outcome.is_err() {
            // Signal the job/group before reaping the leader. On Unix the
            // unreaped PID prevents accidentally targeting a reused group.
            let _ = isolation.stop();
            let _ = child.start_kill();
            let _ = child.wait().await;
        }
        outcome
    }

    async fn run(&self, cwd: Option<&Path>, args: &[String], cancel: Cancel) -> Result<Vec<u8>> {
        let (ok, out) = self.run_status(cwd, args, cancel).await?;
        if ok == Some(0) { Ok(out) } else { Err(failed()) }
    }
    pub(crate) async fn query(&self, cwd: &Path, args: &[&str], cancel: &Cancel) -> Result<Vec<u8>> {
        self.run(Some(cwd), &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(), cancel.clone()).await
    }
    async fn optional(&self, cwd: &Path, args: &[&str], cancel: &Cancel) -> Result<Option<Vec<u8>>> {
        let (ok, out) = self.run_status(Some(cwd), &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(), cancel.clone()).await?;
        Ok((ok == Some(0)).then_some(out))
    }

    pub async fn open(&self, directory: &str, trusted: bool, cancel: Cancel) -> Result<Context> {
        if !trusted { return Err(failure(ErrorCode::TrustRequired, "打开前须确认仓库来源可信")); }
        if directory.len() > 8192 || !Path::new(directory).is_absolute() { return Err(invalid()); }
        let cwd = Path::new(directory).canonicalize().map_err(|_| failure(ErrorCode::NotRepository, "目录不存在或无法访问"))?;
        if !cwd.is_dir() { return Err(invalid()); }
        let dir = self.optional(&cwd, &["rev-parse", "--absolute-git-dir"], &cancel).await?
            .ok_or_else(|| failure(ErrorCode::NotRepository, "不是可访问的 Git 仓库；不会自动设置 safe.directory"))?;
        let git_dir = canonical_path(&dir)?;
        let common_dir = canonical_path(&self.query(&cwd, &["rev-parse", "--path-format=absolute", "--git-common-dir"], &cancel).await?)?;
        let bare = boolean(&self.query(&cwd, &["rev-parse", "--is-bare-repository"], &cancel).await?)?;
        let root = if bare { git_dir.clone() } else {
            canonical_path(&self.query(&cwd, &["rev-parse", "--show-toplevel"], &cancel).await?)?
        };
        let object_format = line(&self.query(&cwd, &["rev-parse", "--show-object-format"], &cancel).await?)?;
        let oid_len = match object_format.as_str() { "sha1" => 40, "sha256" => 64, _ => return Err(unsupported()) };
        let shallow = boolean(&self.query(&cwd, &["rev-parse", "--is-shallow-repository"], &cancel).await?)?;
        let head_ref = match self.optional(&cwd, &["symbolic-ref", "--quiet", "HEAD"], &cancel).await? {
            Some(bytes) => line(&bytes)?, None => String::new()
        };
        let head_oid = match self.optional(&cwd, &["rev-parse", "--verify", "HEAD^{commit}"], &cancel).await? {
            Some(bytes) => {
                let oid = line(&bytes)?;
                if !is_oid(&oid, oid_len) { return Err(failed()); }
                oid
            },
            None if !head_ref.is_empty() => {
                // A symbolic HEAD with an existing branch tip is not an unborn repository.
                let (code, _) = self.run_status(Some(&cwd),
                    &["show-ref".into(), "--exists".into(), head_ref.clone()], cancel.clone()).await?;
                if code != Some(2) { return Err(failed()); }
                String::new()
            },
            None => return Err(failed())
        };
        let raw = self.query(&cwd, &["for-each-ref", "--count=101", "--format=%(objectname)%00%(refname)", "refs/heads"], &cancel).await?;
        let mut branches = Vec::new();
        for record in raw.split(|b| *b == b'\n').filter(|r| !r.is_empty()) {
            let mut split = record.splitn(2, |b| *b == 0);
            let oid = std::str::from_utf8(split.next().ok_or_else(failed)?).map_err(|_| failed())?;
            let name = split.next().ok_or_else(failed)?;
            if !is_oid(oid, oid_len) || !name.starts_with(b"refs/heads/") { return Err(failed()); }
            branches.push(Branch { name: display(&String::from_utf8_lossy(name), 256), oid: oid.into() });
        }
        let branches_truncated = branches.len() > BRANCH_MAX;
        branches.truncate(BRANCH_MAX);
        let sequence = [
            ("rebase-merge", "rebase"), ("rebase-apply", "rebase/apply"),
            ("MERGE_HEAD", "merge"), ("CHERRY_PICK_HEAD", "cherry-pick"), ("REVERT_HEAD", "revert")
        ].iter().find(|(p, _)| git_dir.join(p).exists()).map(|(_, label)| label.to_string()).unwrap_or_default();
        let repo = Repository {
            repo_id: path_string(&common_dir)?, tree_id: path_string(&git_dir)?,
            root: path_string(&root)?, git_dir: path_string(&git_dir)?, common_dir: path_string(&common_dir)?,
            object_format, bare, head_ref: display(&head_ref, 256), head_oid, branches, branches_truncated, shallow, sequence
        };
        Ok(Context { repo, cwd: root, oid_len, head_ref_raw: head_ref, index: None })
    }

    pub(crate) async fn check_context(&self, ctx: &Context, tree_id: &str, cancel: &Cancel) -> Result<()> {
        if ctx.repo.tree_id != tree_id { return Err(failure(ErrorCode::StaleContext, "工作树已切换，请刷新")); }
        let actual = canonical_path(&self.query(&ctx.cwd, &["rev-parse", "--absolute-git-dir"], cancel).await?)?;
        if path_string(&actual)? != tree_id {
            return Err(failure(ErrorCode::StaleContext, "工作树位置已变化，请重新打开"));
        }
        Ok(())
    }

    pub async fn history(&self, ctx: &Context, q: &crate::pb::History, cancel: Cancel) -> Result<HistoryBatch> {
        self.check_context(ctx, &q.tree_id, &cancel).await?;
        if q.limit == 0 || q.limit > PAGE_MAX || q.offset >= HISTORY_MAX { return Err(invalid()); }
        let index = if q.index_id == 0 { None } else {
            let index = ctx.index.as_ref().filter(|i| i.id == q.index_id && i.scope == q.scope)
                .ok_or_else(|| failure(ErrorCode::StaleContext, "历史索引已失效，请刷新"))?;
            index.check()?;
            Some(index)
        };
        let roots = history_roots(ctx, &q.scope)?;
        if roots.is_empty() {
            return Ok(HistoryBatch { revisions: vec![], next_offset: q.offset, has_more: false, tree_id: q.tree_id.clone(), index_id: q.index_id });
        }
        let limit = q.limit.min(HISTORY_MAX - q.offset);
        let mut args = vec!["log".into(), "-z".into(), "--topo-order".into(),
            "--no-show-signature".into(), "--no-notes".into(), "--no-decorate".into(),
            FORMAT.into(), format!("--skip={}", q.offset), format!("--max-count={}", limit + 1)];
        args.extend(roots);
        args.push("--".into());
        let out = if let Some(index) = index {
            args.splice(0..0, ["-c".into(), "core.commitGraph=true".into()]);
            let mut command = self.command(Some(&ctx.cwd), &args);
            command.env("GIT_OBJECT_DIRECTORY", history_index::git_path(&index.objects())?);
            let lease = index.begin_use()?;
            let (code, out) = self.run_child(command, None, cancel.clone(), Duration::from_secs(15), true, None).await?;
            if code != Some(0) { return Err(failed()); }
            index.check()?;
            self.check_context(ctx, &q.tree_id, &cancel).await?;
            lease.finish().map_err(|_| failed())?;
            out
        } else {
            self.run(Some(&ctx.cwd), &args, cancel).await?
        };
        let mut revisions = parse_revisions(&out, ctx.oid_len)?;
        let has_more = revisions.len() > limit as usize;
        revisions.truncate(limit as usize);
        let next_offset = q.offset + revisions.len() as u32;
        Ok(HistoryBatch { revisions, next_offset, has_more, tree_id: q.tree_id.clone(), index_id: q.index_id })
    }

    pub async fn prepare_history_index(&self, ctx: &mut Context, q: &crate::pb::PrepareHistoryIndex,
        id: u64, cancel: Cancel) -> Result<crate::pb::HistoryIndex> {
        let index = history_index::prepare(self, ctx, q, id, cancel).await?;
        let response = index.response(ctx);
        ctx.index = Some(Arc::new(index));
        Ok(response)
    }

    async fn verify_staged_head(&self, ctx:&Context, cancel:&Cancel)->Result<()> {
        let stale=|| failure(ErrorCode::StaleContext,"HEAD 或工作树已变化，请刷新仓库");
        let (code,raw_ref)=self.run_status(Some(&ctx.cwd), &["symbolic-ref".into(),"--quiet".into(),"HEAD".into()],cancel.clone()).await?;
        let head_ref=match code {
            Some(0)=>line(&raw_ref)?,
            Some(1)=>String::new(),
            _=>return Err(stale()),
        };
        if head_ref!=ctx.head_ref_raw { return Err(stale()); }
        let (code,out)=self.run_status(Some(&ctx.cwd), &["rev-parse".into(),"--verify".into(),"--quiet".into(),"HEAD^{commit}".into()],cancel.clone()).await?;
        if code==Some(0) {
            let head=line(&out)?;
            if !is_oid(&head,ctx.oid_len)||head!=ctx.repo.head_oid { return Err(stale()); }
        } else if code==Some(1) && ctx.repo.head_oid.is_empty() && !head_ref.is_empty() {
            let (exists,_)=self.run_status(Some(&ctx.cwd), &["show-ref".into(),"--exists".into(),head_ref],cancel.clone()).await?;
            if exists!=Some(2) { return Err(stale()); }
        } else { return Err(stale()); }
        Ok(())
    }

    /// Source objects only as a read alternate; no source index, refs,
    /// configuration or worktree is interpreted by a diff subprocess.
    /// The leases use the same private ACL and conservative BUSY cleanup
    /// policy as the history cache; never seal/auto-reclaim scratch content.
    async fn private_object_view(&self,ctx:&Context,cancel:&Cancel)->Result<cache_lease::Cache> {
        let raw_objects=self.query(&ctx.cwd,&["rev-parse","--path-format=absolute","--git-path","objects"],cancel).await?;
        let objects_line=line(&raw_objects)?;
        if objects_line.is_empty()||objects_line.len()>8192||
            objects_line.chars().any(|c| matches!(c,'\r'|'\n'|'\0'))||!Path::new(&objects_line).is_absolute() {
            return Err(unsupported());
        }
        let common=Path::new(&ctx.repo.common_dir);
        let expected=common.join("objects");
        if !std::fs::symlink_metadata(&expected).map_err(|_|unsupported())?.file_type().is_dir() {
            return Err(unsupported());
        }
        let objects=Path::new(&objects_line).canonicalize().map_err(|_|failed())?;
        if objects!=expected.canonicalize().map_err(|_|failed())? {return Err(unsupported());}
        // Use only an application-created, per-user private temporary Git
        // directory outside the source repository and both metadata roots.
        let temp=std::env::temp_dir().canonicalize().map_err(|_|failed())?;
        if [ctx.cwd.as_path(),Path::new(&ctx.repo.git_dir),common,objects.as_path()]
            .iter().any(|root|temp.starts_with(root)) {return Err(unsupported());}
        let scratch=cache_lease::Cache::new(&temp).map_err(|_|failed())?;
        let private=scratch.path();
        let init_arg=format!("--object-format={}",ctx.repo.object_format);
        self.query(private,&["init","--bare","--template=","--initial-branch=main",&init_arg,"."],cancel).await?;
        // Private objects are the primary namespace; the source object
        // directory is an alternate used only for reading immutable objects.
        use std::io::Write;
        let mut alternate=std::fs::OpenOptions::new().create_new(true).write(true)
            .open(private.join("objects/info/alternates")).map_err(|_|failed())?;
        writeln!(alternate,"{objects_line}").map_err(|_|failed())?;
        drop(alternate);
        Ok(scratch)
    }

    /// The deliberately limited first workspace view: only HEAD vs index.
    /// No working-tree Git status operation, clean filter, external diff, or
    /// pathspec is used. Read results do not grant write permissions.
    pub async fn staged(&self,ctx:&Context,q:&crate::pb::StagedQuery,cancel:Cancel)->Result<StagedList> {
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        if ctx.repo.bare { return Err(unsupported()); }
        let check_lock=|| -> Result<()> {
            match std::fs::symlink_metadata(Path::new(&ctx.repo.git_dir).join("index.lock")) {
                Ok(_)=>Err(failure(ErrorCode::Busy,"索引被占用；释放后请重新读取，不会自动删除锁")),
                Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(()),
                Err(_)=>Err(failed()),
            }
        };
        check_lock()?;
        self.verify_staged_head(ctx,&cancel).await?;
        // Git can freshen sharedindex.* even with optional locks disabled.
        // Never interpret the source index in its original Git directory.
        let scratch=self.private_object_view(ctx,&cancel).await?;
        let private=scratch.path();
        let source=Path::new(&ctx.repo.git_dir);
        let source_path=source.to_path_buf();
        let private_index=private.join("index");
        let observe_cancel=cancel.clone();
        let captured=tokio::task::spawn_blocking(move ||
            staged_index::capture(&source_path,Some(&private_index),&observe_cancel))
            .await.map_err(|_|failed())??;
        let mut args=vec!["diff","--cached","--raw","-z","--no-abbrev","--no-renames",
            "--no-ext-diff","--no-textconv","--no-color","--ita-invisible-in-index","--ignore-submodules=dirty"];
        if !ctx.repo.head_oid.is_empty() { args.push(&ctx.repo.head_oid); }
        args.push("--");
        // Split indexes require sharedindex.* from their own Git directory;
        // none is copied. Such a query must fail closed, not fall back to the
        // source directory or reconstruct partial data.
        let (code,raw)=self.run_status(Some(private),&args.iter().map(|x|x.to_string()).collect::<Vec<_>>(),cancel.clone()).await?;
        if code!=Some(0) {
            return Err(failure(ErrorCode::Unsupported,"私有索引快照无法读取；拆分索引等格式暂不支持，未回退到源库"));
        }
        let files=parse_staged(&raw,ctx.oid_len)?;
        let source_path=source.to_path_buf();
        let observe_cancel=cancel.clone();
        let repeated=tokio::task::spawn_blocking(move ||
            staged_index::capture(&source_path,None,&observe_cancel))
            .await.map_err(|_|failed())??;
        self.verify_staged_head(ctx,&cancel).await?;
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        check_lock()?;
        if captured!=repeated { return Err(failure(ErrorCode::StaleContext,"暂存区已变化，请重新读取")); }
        let mut digest=Sha256::new();
        for bytes in [ctx.repo.tree_id.as_bytes(),ctx.head_ref_raw.as_bytes(),ctx.repo.head_oid.as_bytes(),raw.as_slice()] {
            digest.update((bytes.len() as u64).to_be_bytes()); digest.update(bytes);
        }
        if let Some(index_digest)=captured {digest.update([1]);digest.update(index_digest);}
        else {digest.update([0]);}
        let snapshot_id=format!("{:x}",digest.finalize());
        Ok(StagedList {tree_id:q.tree_id.clone(),head_oid:ctx.repo.head_oid.clone(),snapshot_id,files})
    }

    async fn revision(&self, ctx: &Context, oid: &str, cancel: &Cancel) -> Result<Revision> {
        if !is_oid(oid, ctx.oid_len) { return Err(invalid()); }
        let out = self.query(&ctx.cwd, &["log", "-z", "-1", "--no-show-signature", "--no-notes", "--no-decorate", FORMAT, oid, "--"], cancel).await?;
        let revs = parse_revisions(&out, ctx.oid_len)?;
        revs.into_iter().find(|r| r.oid == oid).ok_or_else(failed)
    }

    pub async fn detail(&self, ctx: &Context, q: &crate::pb::Detail, cancel: Cancel) -> Result<CommitDetail> {
        self.check_context(ctx, &q.tree_id, &cancel).await?;
        let revision = self.revision(ctx, &q.oid, &cancel).await?;
        let base_oid = if q.base_oid.is_empty() {
            revision.parents.first().cloned().unwrap_or_default()
        } else { self.revision(ctx, &q.base_oid, &cancel).await?.oid };
        // Even commit-to-commit diff-tree may read the source index to
        // resolve attributes, freshening split-index metadata. Do not run
        // either raw or numstat in the source repository. Bind attributes to
        // the fixed destination commit; user/global/system attrs aren't used.
        if ctx.repo.shallow && base_oid.is_empty() {
            // An omitted parent at a shallow boundary is not an empty tree.
            return Err(failure(ErrorCode::Unsupported,"浅克隆边界无法安全确定比较基准；请选择明确的可用提交"));
        }
        let scratch=self.private_object_view(ctx,&cancel).await?;
        let private=scratch.path();
        let attr_source=format!("--attr-source={}",revision.oid);
        // Inspect path list and blob sizes first; don't materialize giant diffs.
        let mut raw_args = vec![attr_source.as_str(),"diff-tree", "-r", "--no-commit-id", "--raw", "-z",
            "--no-abbrev", "--no-renames", "--no-ext-diff", "--no-textconv", "--no-color"];
        if base_oid.is_empty() { raw_args.push("--root"); } else { raw_args.push(&base_oid); }
        raw_args.push(&revision.oid);
        raw_args.push("--");
        let raw = self.query(private, &raw_args, &cancel).await?;
        let (summary, objects) = parse_raw(&raw, ctx.oid_len)?;
        let safe = if objects.is_empty() { true } else {
            let input = objects.iter().map(|s| format!("{s}\n")).collect::<String>().into_bytes();
            let (status, sizes) = self.run_input(Some(private),
                &["cat-file".into(), "--batch-check=%(objecttype) %(objectsize)".into()], Some(input), cancel.clone()).await?;
            status == Some(0) && within_blob_budget(&sizes, objects.len())
        };
        if !safe {
            self.check_context(ctx,&q.tree_id,&cancel).await?;
            return Ok(CommitDetail { revision: Some(revision), base_oid, files: summary, tree_id: q.tree_id.clone(),
                stats_available: false, notice: "对象过大或不可用；仅显示路径摘要，不读取补丁。".into() });
        }
        let mut args = vec![attr_source.as_str(),"diff-tree", "-r", "--no-commit-id", "--numstat", "-z",
            "--no-renames", "--no-ext-diff", "--no-textconv", "--no-color"];
        if base_oid.is_empty() { args.push("--root"); } else { args.push(&base_oid); }
        args.push(&revision.oid);
        args.push("--");
        let files = parse_stats(&self.query(private, &args, &cancel).await?)?;
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        Ok(CommitDetail { revision: Some(revision), base_oid, files, tree_id: q.tree_id.clone(), stats_available: true, notice: String::new() })
    }
}

fn line(data: &[u8]) -> Result<String> {
    let data = data.strip_suffix(b"\n").unwrap_or(data);
    std::str::from_utf8(data).map(str::to_owned).map_err(|_| unsupported())
}
fn canonical_path(data: &[u8]) -> Result<PathBuf> {
    let s = line(data)?;
    let p = Path::new(&s);
    if !p.is_absolute() { return Err(unsupported()); }
    p.canonicalize().map_err(|_| failed())
}
fn path_string(path: &Path) -> Result<String> {
    path.to_str().filter(|s| s.len() <= 8192).map(str::to_owned).ok_or_else(unsupported)
}
fn boolean(data: &[u8]) -> Result<bool> {
    match line(data)?.as_str() { "true" => Ok(true), "false" => Ok(false), _ => Err(failed()) }
}
pub fn is_oid(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn display(s: &str, max: usize) -> String {
    let lower = s.to_ascii_lowercase();
    if ["password=", "token=", "authorization:", "private key", "secret=", "https://"].iter().any(|p| lower.contains(p)) {
        return "[敏感内容已隐藏]".into();
    }
    let mut text: String = s.chars().take(max).map(|c| if c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') { '�' } else { c }).collect();
    if s.chars().count() > max { text.push('…'); }
    text
}
fn parse_revisions(data: &[u8], oid_len: usize) -> Result<Vec<Revision>> {
    if data.is_empty() { return Ok(vec![]); }
    let body = data.strip_suffix(&[0]).ok_or_else(failed)?;
    let fields: Vec<_> = body.split(|b| *b == 0).collect();
    if fields.len() % 7 != 0 || fields.len() / 7 > PAGE_MAX as usize + 1 { return Err(failed()); }
    fields.chunks_exact(7).map(|f| {
        let oid = std::str::from_utf8(f[0]).map_err(|_| failed())?;
        let parent_text = std::str::from_utf8(f[1]).map_err(|_| failed())?;
        let parents: Vec<String> = parent_text.split_whitespace().map(str::to_owned).collect();
        if !is_oid(oid, oid_len) || parents.len() > 32 || parents.iter().any(|p| !is_oid(p, oid_len)) {
            return Err(limited());
        }
        let field = |n: usize, max| display(&String::from_utf8_lossy(f[n]), max);
        Ok(Revision { oid: oid.into(), parents, author: field(2, 128), authored_at: field(3, 40),
            subject: field(4, 512), committer: field(5, 128), committed_at: field(6, 40) })
    }).collect()
}
fn path_display(path: &[u8]) -> String {
let escaped: String = String::from_utf8_lossy(path).chars().flat_map(|c| match c {
            '\n' => "\\n".chars().collect::<Vec<_>>(),
            '\r' => "\\r".chars().collect(), '\t' => "\\t".chars().collect(), _ => vec![c]
        }).collect();
    display(&escaped, 512)
}

fn parse_raw(data: &[u8], oid_len: usize) -> Result<(Vec<FileStat>, Vec<String>)> {
    if data.is_empty() { return Ok((vec![], vec![])); }
    let body = data.strip_suffix(&[0]).ok_or_else(failed)?;
    let mut parts = body.split(|b| *b == 0);
    let mut files = Vec::new();
    let mut ids = HashSet::new();
    while let Some(header) = parts.next() {
        let path = parts.next().ok_or_else(failed)?;
        if path.is_empty() || path.len() > 4096 || files.len() >= 1000 { return Err(limited()); }
        let text = std::str::from_utf8(header).map_err(|_| failed())?;
        let fields: Vec<_> = text.strip_prefix(':').ok_or_else(failed)?.split_whitespace().collect();
        if fields.len() != 5 || !is_oid(fields[2], oid_len) || !is_oid(fields[3], oid_len) {
            return Err(failed());
        }
        for id in [fields[2], fields[3]] {
            if id.bytes().any(|b| b != b'0') { ids.insert(id.to_owned()); }
        }
        files.push(FileStat { path_key: path.to_vec(), display_path: path_display(path),
            added: 0, deleted: 0, binary: false });
    }
    let mut objects: Vec<_> = ids.into_iter().collect();
    objects.sort_unstable();
    Ok((files, objects))
}
fn parse_staged(data:&[u8],oid_len:usize)->Result<Vec<StagedFile>> {
    if data.is_empty(){return Ok(vec![]);}
    let body=data.strip_suffix(&[0]).ok_or_else(failed)?;
    let mut parts=body.split(|b|*b==0);
    let mut files=Vec::new();
    let mut paths=HashSet::new();
    let mode=|s:&str|->Result<u32>{
        match s {
            "000000"|"100644"|"100755"|"120000"|"160000"=>u32::from_str_radix(s,8).map_err(|_|failed()),
            _=>Err(unsupported()),
        }
    };
    while let Some(header)=parts.next(){
        let path=parts.next().ok_or_else(failed)?;
        if path.is_empty()||path.len()>4096||files.len()>=1000{return Err(limited());}
        if !paths.insert(path){return Err(failed());}
        let text=std::str::from_utf8(header).map_err(|_|failed())?;
        let fields:Vec<_>=text.strip_prefix(':').ok_or_else(failed)?.split_whitespace().collect();
        if fields.len()!=5||!is_oid(fields[2],oid_len)||!is_oid(fields[3],oid_len){return Err(failed());}
        let old_mode=mode(fields[0])?; let new_mode=mode(fields[1])?;
        let old_zero=fields[2].bytes().all(|b|b==b'0');
        let new_zero=fields[3].bytes().all(|b|b==b'0');
        let kind=match fields[4]{
            "A" if old_mode==0&&old_zero&&new_mode!=0&&!new_zero=>StagedChangeKind::StagedAdded,
            "D" if old_mode!=0&&!old_zero&&new_mode==0&&new_zero=>StagedChangeKind::StagedDeleted,
            "M" if old_mode!=0&&!old_zero&&new_mode!=0&&!new_zero=>StagedChangeKind::StagedModified,
            "T" if old_mode!=0&&!old_zero&&new_mode!=0&&!new_zero=>StagedChangeKind::StagedTypeChanged,
            "U"=>StagedChangeKind::StagedUnmerged,
            _=>return Err(unsupported()),
        };
        files.push(StagedFile{path_key:path.to_vec(),display_path:path_display(path),kind:kind as i32,
            old_mode,new_mode,old_oid:fields[2].into(),new_oid:fields[3].into()});
    }
    Ok(files)
}
fn within_blob_budget(data: &[u8], expected: usize) -> bool {
    let Ok(text) = std::str::from_utf8(data) else { return false; };
    let mut count = 0;
    let mut total = 0_u64;
    for line in text.lines() {
        let Some(size) = line.strip_prefix("blob ").and_then(|s| s.parse::<u64>().ok()) else { return false; };
        if size > 4*1024*1024 { return false; }
        total = total.saturating_add(size);
        if total > 64*1024*1024 { return false; }
        count += 1;
    }
    count == expected
}

fn parse_stats(data: &[u8]) -> Result<Vec<FileStat>> {
    if data.is_empty() { return Ok(vec![]); }
    let body = data.strip_suffix(&[0]).ok_or_else(failed)?;
    let mut files = Vec::new();
    for record in body.split(|b| *b == 0) {
        let mut fields = record.splitn(3, |b| *b == b'\t');
        let added = fields.next().ok_or_else(failed)?;
        let deleted = fields.next().ok_or_else(failed)?;
        let path = fields.next().ok_or_else(failed)?;
        if files.len() >= 1000 || path.len() > 4096 || path.is_empty() { return Err(limited()); }
        let binary = added == b"-" && deleted == b"-";
        let number = |b: &[u8]| -> Result<u64> {
            std::str::from_utf8(b).ok().and_then(|s| s.parse().ok()).ok_or_else(failed)
        };

        files.push(FileStat { path_key: path.to_vec(), display_path: path_display(path),
            added: if binary { 0 } else { number(added)? }, deleted: if binary { 0 } else { number(deleted)? }, binary });
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_nul_delimited_paths_and_binary() {
        let files = parse_stats(b"2\t1\t-a b\nfile\0-\t-\timage.bin\0").unwrap();
        assert_eq!(files[0].path_key, b"-a b\nfile");
        assert_eq!(files[0].display_path, "-a b\\nfile");
        assert!(files[1].binary);
        assert!(parse_stats(b"1\t0\tbad").is_err());
    }
    #[test]
    fn validates_full_object_ids() {
        assert!(is_oid(&"a".repeat(40), 40));
        assert!(is_oid(&"0".repeat(64), 64));
        assert!(!is_oid("--all", 40));
        assert!(!is_oid(&"a".repeat(40), 64));
    }
}
