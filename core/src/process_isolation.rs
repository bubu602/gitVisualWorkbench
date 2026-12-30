//! OS containment for the core's fixed, read-only Git command allowlist.
//! The caller owns the child and guard together and never reaps the leader
//! independently: on Unix we signal its group while its PID is still reserved.
use std::{io, process::ExitStatus};
use tokio::process::{Child, Command};

const MIB: u64 = 1024 * 1024;
#[cfg(unix)]
pub(crate) const FILE_LIMIT: u64 = 128 * MIB;
#[cfg(target_os = "linux")]
const ADDRESS_SPACE_LIMIT: u64 = 2048 * MIB;
#[cfg(windows)]
const JOB_MEMORY_LIMIT: usize = 768 * MIB as usize;
#[cfg(windows)]
const JOB_ACTIVE_PROCESS_LIMIT:u32=16;

pub(crate) struct Isolation {
    #[cfg(unix)]
    pid: libc::pid_t,
    #[cfg(unix)]
    active: bool,
    #[cfg(windows)]
    job: Option<std::os::windows::io::OwnedHandle>,
}

// An observer has no termination or admission rights. On Windows the
// already admitted kernel job is the authoritative membership boundary;
// parent-PID snapshots can contain stale/reused identifiers.
pub(crate) struct ResourceObservation {
    #[cfg(unix)]
    pub(crate) pid:u32,
    #[cfg(windows)]
    inner:windows::JobObservation,
}
#[cfg(windows)]
pub(crate) struct ResourceMembers {
    pub(crate) ids:Vec<u32>,
    inner:windows::PinnedMembers,
}
#[cfg(windows)]
impl ResourceMembers {
    pub(crate) fn is_live(&self,id:u32)->io::Result<bool>{self.inner.is_live(id)}
}
impl ResourceObservation {
    #[cfg(windows)]
    pub(crate) fn members(&self)->io::Result<ResourceMembers>{
        let inner=self.inner.members()?;let ids=inner.ids();Ok(ResourceMembers{ids,inner})
    }
}

pub(crate) async fn spawn(mut command: Command) -> io::Result<(Child, Isolation)> {
    command.kill_on_drop(true);
    #[cfg(unix)]
    {
        unix::configure(&mut command);
        let child = command.spawn()?;
        let pid = child.id().ok_or_else(|| io::Error::other("child PID missing"))?;
        let pid = libc::pid_t::try_from(pid)
            .map_err(|_| io::Error::other("child PID out of range"))?;
        if pid <= 1 { return Err(io::Error::other("invalid child PID")); }
        Ok((child, Isolation { pid, active: true }))
    }
    #[cfg(windows)]
    {
        // Do not let the Git process execute even one user-mode instruction
        // until it is assigned to the bounded, non-inheritable job.
        use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, CREATE_SUSPENDED};
        let job = windows::new_job()?;
        command.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
        let mut child = command.spawn()?;
        if let Err(e) = windows::attach_and_resume(&job, &child) {
            // Even if assignment failed, the suspended leader must be reaped.
            drop(job);
            let _ = child.start_kill();
            let _ = child.wait().await;
            return Err(e);
        }
        Ok((child, Isolation { job: Some(job) }))
    }
}

impl Isolation {
    pub(crate) fn resource_observation(&self,child:&Child)->io::Result<ResourceObservation>{
        #[cfg(unix)] {let pid=child.id().ok_or_else(||io::Error::other("child PID missing"))?;if pid!=self.pid as u32{return Err(io::Error::other("child PID changed"));}Ok(ResourceObservation{pid})}
        #[cfg(windows)] {let job=self.job.as_ref().ok_or_else(||io::Error::other("job unavailable"))?;Ok(ResourceObservation{inner:windows::JobObservation::new(job,child)?})}
    }

    /// Stop only the process group/job created by this exact spawn. Unix checks
    /// that the PID is still an unreaped direct child before signalling.
    pub(crate) fn stop(&mut self) -> io::Result<()> {
        #[cfg(unix)]
        {
            if self.active {
                // WNOWAIT: never permit a reused PID to select an unrelated group.
                let _leader_exited = match unix::exited(self.pid) {
                    Ok(exited) => exited,
                    Err(e) if e.raw_os_error() == Some(libc::ECHILD) => {
                        self.active = false;
                        return Err(e);
                    },
                    Err(e) => return Err(e),
                };
                let r = unsafe { libc::kill(-self.pid, libc::SIGKILL) };
                if r != 0 {
                    let e = io::Error::last_os_error();
                    let no_group = e.raw_os_error() == Some(libc::ESRCH);
                    // Darwin may report EPERM when the group exists only
                    // because the already-exited leader is still unreaped.
                    // Do not blindly ignore EPERM: require a bounded kernel
                    // group enumeration with no other member.
                    #[cfg(target_os = "macos")]
                    let no_group = no_group || (e.raw_os_error() == Some(libc::EPERM)
                        && _leader_exited && unix::only_exited_leader(self.pid));
                    if !no_group { return Err(e); }
                }
                self.active = false;
            }
        }
        #[cfg(windows)]
        {
            // Explicit termination uses a defined nonzero exit code rather
            // than depending on the kernel's kill-on-close exit status.
            // Dropping the last handle remains the crash/failure backstop.
            if let Some(job) = self.job.take() {
                let result = windows::terminate(&job);
                drop(job);
                result?;
            }
        }
        Ok(())
    }

    /// On successful as well as canceled queries, terminate remaining members
    /// before returning. Pipe readers can run concurrently with this method.
    pub(crate) async fn wait(&mut self, child: &mut Child) -> io::Result<ExitStatus> {
        #[cfg(unix)]
        {
            // Observe exit without reaping, keeping the group leader's PID
            // reserved. Even a helper which closed inherited pipes is stopped.
            while !unix::exited(self.pid)? {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
            self.stop()?;
            child.wait().await
        }
        #[cfg(windows)]
        {
            let status = child.wait().await?;
            self.stop()?;
            Ok(status)
        }
    }
}

impl Drop for Isolation {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

#[cfg(unix)]
mod unix {
    use super::*;
    // pre_exec is called after fork on a multithreaded process. Only bounded,
    // async-signal-safe libc operations and raw OS errors are used here.
    pub(super) fn configure(command: &mut Command) {
        command.process_group(0);
        #[cfg(target_os = "linux")]
        let parent = std::process::id() as libc::pid_t;
        unsafe {
            command.pre_exec(move || {
                #[cfg(target_os = "linux")]
                {
                    if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                        return Err(io::Error::last_os_error());
                    }
                    if libc::getppid() != parent {
                        return Err(io::Error::from_raw_os_error(libc::ESRCH));
                    }
                    // Virtual address space, NOT RSS; a huge mapped pack may be
                    // rejected even without high resident memory. Never raise an
                    // inherited (stricter) resource limit.
                    cap(libc::RLIMIT_AS as libc::c_int, ADDRESS_SPACE_LIMIT)?;
                }
                cap(libc::RLIMIT_FSIZE as libc::c_int, FILE_LIMIT)?;
                cap(libc::RLIMIT_CORE as libc::c_int, 0)?;
                Ok(())
            });
        }
    }

    unsafe fn cap(resource: libc::c_int, ceiling: u64) -> io::Result<()> {
        let mut old: libc::rlimit = std::mem::zeroed();
        if libc::getrlimit(resource as _, &mut old) != 0 {
            return Err(io::Error::last_os_error());
        }
        let ceiling = ceiling as libc::rlim_t;
        let next = libc::rlimit {
            rlim_cur: old.rlim_cur.min(ceiling),
            rlim_max: old.rlim_max.min(ceiling),
        };
        if libc::setrlimit(resource as _, &next) != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    #[cfg(target_os = "macos")]
    pub(super) fn only_exited_leader(pid: libc::pid_t) -> bool {
        // proc_listpgrppids uses the documented libproc group filter. A zero
        // result with errno set is a lookup failure, not an empty group.
        // The caller still holds the leader's unreaped child PID.
        let mut members = [0 as libc::pid_t; 129];
        let n = unsafe {
            *libc::__error() = 0;
            libc::proc_listpgrppids(pid, members.as_mut_ptr().cast(),
                std::mem::size_of_val(&members) as libc::c_int)
        };
        if n < 0 || n as usize >= members.len() ||
            (n == 0 && io::Error::last_os_error().raw_os_error() != Some(0)) {
            return false;
        }
        members[..n as usize].iter().all(|&member| member == pid)
    }

    pub(super) fn exited(pid: libc::pid_t) -> io::Result<bool> {
        // No reap here: the caller retains the child and explicitly waits.
        loop {
            let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
            let result = unsafe {
                libc::waitid(libc::P_PID, pid as libc::id_t, &mut info,
                    libc::WEXITED | libc::WNOHANG | libc::WNOWAIT)
            };
            if result == 0 { return Ok(info.si_signo != 0); }
            let err = io::Error::last_os_error();
            if err.raw_os_error() != Some(libc::EINTR) { return Err(err); }
        }
    }
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::{mem::{size_of, zeroed}, os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle}, ptr};
    use windows_sys::Win32::{
        Foundation::{DuplicateHandle, GetLastError, ERROR_NO_MORE_FILES, INVALID_HANDLE_VALUE, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
        System::{
            Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Thread32First, Thread32Next, THREADENTRY32, TH32CS_SNAPTHREAD},
            JobObjects::{AssignProcessToJobObject, CreateJobObjectW, SetInformationJobObject, TerminateJobObject,
                JobObjectExtendedLimitInformation, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, QueryInformationJobObject, JobObjectBasicProcessIdList, IsProcessInJob,
                JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_JOB_MEMORY, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE},
            Threading::{GetCurrentProcess,GetProcessId,GetProcessIdOfThread,OpenProcess,OpenThread,ResumeThread,WaitForSingleObject,PROCESS_QUERY_LIMITED_INFORMATION,THREAD_QUERY_LIMITED_INFORMATION,THREAD_SUSPEND_RESUME},
        },
    };

    // Documented job query access right; duplicate with only this right,
    // not DUPLICATE_SAME_ACCESS. The root handle is query/synchronize only.
    const JOB_QUERY_RIGHT:u32=0x0004;
    const SYNCHRONIZE_RIGHT:u32=0x00100000;
    const MEMBER_LIMIT:usize=128;
    #[repr(C)]
    struct BasicProcessIdList { assigned:u32, listed:u32, ids:[usize;MEMBER_LIMIT] }
    pub(super) struct JobObservation {job:OwnedHandle,root:OwnedHandle,root_pid:u32}
    pub(super) struct PinnedMembers { entries:Vec<(u32,OwnedHandle)> }
    fn duplicate(raw:HANDLE,rights:u32)->io::Result<OwnedHandle>{
        let current=unsafe{GetCurrentProcess()};let mut out=ptr::null_mut();
        if unsafe{DuplicateHandle(current,raw,current,&mut out,rights,0,0)}==0{return Err(io::Error::last_os_error());}
        if out.is_null(){return Err(io::Error::other("empty observer handle"));}
        Ok(unsafe{OwnedHandle::from_raw_handle(out)})
    }
    fn live(handle:&OwnedHandle)->io::Result<bool>{
        match unsafe{WaitForSingleObject(handle.as_raw_handle(),0)}{WAIT_OBJECT_0=>Ok(false),WAIT_TIMEOUT=>Ok(true),_=>Err(io::Error::last_os_error())}
    }
    fn member_of(process:&OwnedHandle,job:&OwnedHandle)->io::Result<bool>{
        let mut yes=0;
        if unsafe{IsProcessInJob(process.as_raw_handle(),job.as_raw_handle(),&mut yes)}==0{return Err(io::Error::last_os_error());}
        Ok(yes!=0)
    }
    fn checked_ids(assigned:u32,listed:u32,ids:&[usize])->io::Result<Vec<u32>>{
        if assigned!=listed||assigned>JOB_ACTIVE_PROCESS_LIMIT||listed as usize>MEMBER_LIMIT||listed as usize>ids.len(){return Err(io::Error::other("job membership unavailable or truncated"));}
        let mut out=Vec::new();
        for &raw in &ids[..listed as usize]{let id=u32::try_from(raw).map_err(|_|io::Error::other("job PID out of range"))?;
            if id<=1||out.contains(&id){return Err(io::Error::other("invalid job member identity"));}out.push(id);}
        out.sort_unstable();Ok(out)
    }
    impl JobObservation {
        pub(super) fn new(job:&OwnedHandle,child:&Child)->io::Result<Self>{
            let root_pid=child.id().ok_or_else(||io::Error::other("child PID missing"))?;
            let raw=child.raw_handle().ok_or_else(||io::Error::other("child handle missing"))?;
            let root=duplicate(raw,PROCESS_QUERY_LIMITED_INFORMATION|SYNCHRONIZE_RIGHT)?;
            let job=duplicate(job.as_raw_handle(),JOB_QUERY_RIGHT)?;
            if unsafe{GetProcessId(root.as_raw_handle())}!=root_pid{return Err(io::Error::other("child identity changed"));}
            if live(&root)?&&!member_of(&root,&job)?{return Err(io::Error::other("live child not admitted to observer job"));}
            Ok(Self{job,root,root_pid})
        }
        fn listed_ids(&self)->io::Result<Vec<u32>>{
            let mut out:BasicProcessIdList=unsafe{zeroed()};let mut returned=0u32;
            if unsafe{QueryInformationJobObject(self.job.as_raw_handle(),JobObjectBasicProcessIdList,
                (&mut out as *mut BasicProcessIdList).cast(),size_of::<BasicProcessIdList>()as u32,&mut returned)}==0{return Err(io::Error::last_os_error());}
            let needed=8usize.checked_add((out.listed as usize).checked_mul(size_of::<usize>()).ok_or_else(||io::Error::other("job list size"))?).ok_or_else(||io::Error::other("job list size"))?;
            if (returned as usize)<needed||(returned as usize)>size_of::<BasicProcessIdList>(){return Err(io::Error::other("incomplete observer job list"));}
            let ids=checked_ids(out.assigned,out.listed,&out.ids)?;
            if live(&self.root)?&&!ids.contains(&self.root_pid){return Err(io::Error::other("live root missing from job list"));}
            Ok(ids)
        }
        pub(super) fn members(&self)->io::Result<PinnedMembers>{
            // Brief membership churn (a helper exits during handle opening)
            // is retried once with a fresh bounded exact list, never replaced
            // by a parent-PID graph or a larger budget.
            for attempt in 0..2 {
                let ids=self.listed_ids()?;let mut entries=Vec::new();let mut inconsistent=false;
                for id in &ids{
                    let raw=unsafe{OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION|SYNCHRONIZE_RIGHT,0,*id)};
                    if raw.is_null(){inconsistent=true;break;}
                    let handle=unsafe{OwnedHandle::from_raw_handle(raw)};
                    if unsafe{GetProcessId(handle.as_raw_handle())}!=*id||!member_of(&handle,&self.job)?{inconsistent=true;break;}
                    entries.push((*id,handle));
                }
                let after=self.listed_ids()?;
                if !inconsistent&&after==ids{return Ok(PinnedMembers{entries});}
                if attempt==1||after==ids{return Err(io::Error::other("job membership identity inconsistent"));}
            }
            Err(io::Error::other("job membership unavailable"))
        }
    }
    impl PinnedMembers {
        pub(super) fn ids(&self)->Vec<u32>{self.entries.iter().map(|(id,_)|*id).collect()}
        pub(super) fn is_live(&self,id:u32)->io::Result<bool>{
            let (_,handle)=self.entries.iter().find(|(pid,_)|*pid==id).ok_or_else(||io::Error::other("not an admitted sampled PID"))?;
            if unsafe{GetProcessId(handle.as_raw_handle())}!=id{return Err(io::Error::other("sample member identity changed"));}live(handle)
        }
    }
    #[cfg(test)]
    mod membership_tests {
        use super::*;
        #[test]
        fn stale_parent_pids_do_not_expand_authoritative_job_membership(){
            // An untrusted system PID snapshot can attribute >128 old
            // parent identifiers to a recycled root. Only the two actual
            // kernel-listed member IDs are eligible in the observer.
            let root=400usize;let admitted=[root,401];
            let stale:Vec<_>=(1000..1200).map(|pid|(pid,root)).collect();
            let observed=checked_ids(2,2,&admitted).unwrap();
            assert!(stale.len()+1>MEMBER_LIMIT);assert_eq!(observed,vec![400,401]);assert!(stale.iter().all(|(id,_)|!observed.contains(&(*id as u32))));
            assert!(checked_ids(129,129,&[2;128]).is_err());assert!(checked_ids(3,2,&admitted).is_err());assert!(checked_ids(2,2,&[400,400]).is_err());
        }
    }

    pub(super) fn terminate(job: &OwnedHandle) -> io::Result<()> {
        if unsafe { TerminateJobObject(job.as_raw_handle(), 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub(super) fn new_job() -> io::Result<OwnedHandle> {
        let job = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
        if job.is_null() { return Err(io::Error::last_os_error()); }
        let job = unsafe { OwnedHandle::from_raw_handle(job) };
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { zeroed() };
        limits.BasicLimitInformation.LimitFlags =
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_JOB_MEMORY | JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
        limits.BasicLimitInformation.ActiveProcessLimit = JOB_ACTIVE_PROCESS_LIMIT;
        // This is aggregate committed memory, not resident memory.
        limits.JobMemoryLimit = JOB_MEMORY_LIMIT;
        if unsafe { SetInformationJobObject(job.as_raw_handle(), JobObjectExtendedLimitInformation,
            &limits as *const _ as *const _, size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(job)
    }

    pub(super) fn attach_and_resume(job: &OwnedHandle, child: &Child) -> io::Result<()> {
        let pid = child.id().ok_or_else(|| io::Error::other("child PID missing"))?;
        let process = child.raw_handle().ok_or_else(|| io::Error::other("child handle missing"))?;
        if unsafe { AssignProcessToJobObject(job.as_raw_handle(), process) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // Rust exposes the process handle but does not retain PROCESS_INFORMATION's
        // thread handle. A CREATE_SUSPENDED process has exactly one initial thread.
        // Use only documented Win32 APIs; fail closed if that invariant is false.
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
        if snapshot == INVALID_HANDLE_VALUE { return Err(io::Error::last_os_error()); }
        let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot) };
        let mut entry: THREADENTRY32 = unsafe { zeroed() };
        entry.dwSize = size_of::<THREADENTRY32>() as u32;
        if unsafe { Thread32First(snapshot.as_raw_handle(), &mut entry) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut thread_id = None;
        loop {
            if entry.dwSize < size_of::<THREADENTRY32>() as u32 {
                return Err(io::Error::other("incomplete thread snapshot"));
            }
            if entry.th32OwnerProcessID == pid && thread_id.replace(entry.th32ThreadID).is_some() {
                return Err(io::Error::other("unexpected suspended process threads"));
            }
            entry.dwSize = size_of::<THREADENTRY32>() as u32;
            if unsafe { Thread32Next(snapshot.as_raw_handle(), &mut entry) } == 0 {
                if unsafe { GetLastError() } != ERROR_NO_MORE_FILES {
                    return Err(io::Error::last_os_error());
                }
                break;
            }
        }
        let thread_id = thread_id.ok_or_else(|| io::Error::other("initial thread not found"))?;
        let thread = unsafe { OpenThread(THREAD_SUSPEND_RESUME | THREAD_QUERY_LIMITED_INFORMATION, 0, thread_id) };
        if thread.is_null() { return Err(io::Error::last_os_error()); }
        let thread = unsafe { OwnedHandle::from_raw_handle(thread) };
        if unsafe { GetProcessIdOfThread(thread.as_raw_handle()) } != pid {
            return Err(io::Error::other("initial thread identity changed"));
        }
        if unsafe { ResumeThread(thread.as_raw_handle()) } != 1 {
            return Err(io::Error::other("initial thread did not resume safely"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{path::{Path, PathBuf}, process::Stdio, time::Duration};
    // These modes exist only in the test executable; no production CLI or IPC
    // exposes an arbitrary command, shell or fault-injection endpoint.
    const MODE: &str = "GITDOCK_TEST_ISOLATION_MODE";
    const ROOT: &str = "GITDOCK_TEST_ISOLATION_ROOT";
    const TEST: &str = "process_isolation::tests::helper_process";
    const DELAY: Duration = Duration::from_secs(4);

    fn helper(mode: &str, root: &Path) -> std::process::Command {
        let mut c = std::process::Command::new(std::env::current_exe().unwrap());
        c.args(["--exact", TEST, "--nocapture"]).env(MODE, mode).env(ROOT, root)
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        c
    }
    async fn ready(root: &Path) {
        tokio::time::timeout(Duration::from_secs(15), async {
            while !root.join("ready").exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }).await.expect("test helper did not start");
    }
    fn wait_ready_sync(root: &Path) {
        let start = std::time::Instant::now();
        while !root.join("ready").exists() {
            assert!(start.elapsed() < Duration::from_secs(15));
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn helper_process() {
        let Ok(mode) = std::env::var(MODE) else { return; };
        let root = PathBuf::from(std::env::var_os(ROOT).expect("test-only root"));
        match mode.as_str() {
            "descendant" => {
                std::fs::write(root.join("ready"), b"ready").unwrap();
                std::thread::sleep(DELAY);
                std::fs::write(root.join("survived"), b"unexpected").unwrap();
            },
            #[cfg(windows)]
            "observer-descendant-hold" => {
                std::fs::write(root.join("descendant-pid"),std::process::id().to_string()).unwrap();
                std::fs::write(root.join("ready"),b"ready").unwrap();
                let start=std::time::Instant::now();
                // The test stops its exact owned job after observing both
                // members. Keep the descendant alive until that cleanup,
                // independent of normal runner scheduling delays.
                while !root.join("release").exists(){assert!(start.elapsed()<Duration::from_secs(60));std::thread::sleep(Duration::from_millis(10));}
                std::fs::write(root.join("survived"),b"unexpected release").unwrap();
            },
            #[cfg(windows)]
            "observer-leader-hold" => {
                let mut grandchild=helper("observer-descendant-hold",&root).spawn().unwrap();
                wait_ready_sync(&root);let _=grandchild.wait();
                std::fs::write(root.join("leader-completed"),b"unexpected release").unwrap();
            },
            #[cfg(windows)]
            "observer-outsider" => {
                std::fs::write(root.join("ready"),b"ready").unwrap();
                let start=std::time::Instant::now();
                while !root.join("release").exists(){assert!(start.elapsed()<Duration::from_secs(60));std::thread::sleep(Duration::from_millis(10));}
                std::fs::write(root.join("survived"),b"unrelated test child").unwrap();
            },
            "leader-wait" | "leader-exit" => {
                let mut grandchild = helper("descendant", &root).spawn().unwrap();
                wait_ready_sync(&root);
                if mode == "leader-wait" {
                    let _ = grandchild.wait();
                    std::fs::write(root.join("leader-completed"), b"unexpected").unwrap();
                }
                // leader-exit intentionally does not wait; the isolation guard
                // must kill the detached-from-stdio, still-in-group descendant.
            },
            #[cfg(any(windows, target_os = "linux"))]
            "abrupt-parent" => {
                let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
                rt.block_on(async {
                    let (_child, _isolation) = spawn(Command::from(helper("descendant", &root))).await.unwrap();
                    ready(&root).await;
                    // Simulate abrupt core exit with no Rust destructors.
                    std::process::exit(91);
                });
            },
            #[cfg(unix)]
            "file-limit" => {
                // Truncate a dedicated disposable test file; no payload and
                // no real repository are involved.
                let file = std::fs::File::create(root.join("too-large")).unwrap();
                assert!(file.set_len(FILE_LIMIT + 4096).is_err());
            },
            #[cfg(target_os = "linux")]
            "memory-limit" => unsafe {
                // Reserve inaccessible address space; never allocate/touch RSS.
                let len = ADDRESS_SPACE_LIMIT as usize + 4096;
                let p = libc::mmap(std::ptr::null_mut(), len, libc::PROT_NONE,
                    libc::MAP_PRIVATE | libc::MAP_ANONYMOUS, -1, 0);
                if p != libc::MAP_FAILED {
                    libc::munmap(p, len);
                    panic!("virtual address limit not enforced");
                }
                assert_eq!(io::Error::last_os_error().raw_os_error(), Some(libc::ENOMEM));
            },
            #[cfg(windows)]
            "memory-limit" => unsafe {
                use windows_sys::Win32::System::Memory::{VirtualAlloc, VirtualFree,
                    MEM_COMMIT, MEM_RESERVE, MEM_RELEASE, PAGE_READWRITE};
                // Request commit beyond the kernel job cap without touching
                // the allocated pages. Release immediately if it is allowed.
                let p = VirtualAlloc(std::ptr::null(), JOB_MEMORY_LIMIT + 4096,
                    MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
                if !p.is_null() {
                    VirtualFree(p, 0, MEM_RELEASE);
                    panic!("job commitment limit not enforced");
                }
            },
            _ => panic!("unknown test-only mode"),
        }
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn windows_observer_samples_only_actual_admitted_job_members(){
        let other=tempfile::tempdir().unwrap();let d=tempfile::tempdir().unwrap();
        let mut outsider=Command::from(helper("observer-outsider",other.path())).kill_on_drop(true).spawn().unwrap();
        let outside_pid=outsider.id().unwrap();ready(other.path()).await;
        let (mut child,mut guard)=spawn(Command::from(helper("observer-leader-hold",d.path()))).await.unwrap();
        let root=child.id().unwrap();let observation=guard.resource_observation(&child).unwrap();ready(d.path()).await;
        let descendant=std::fs::read_to_string(d.path().join("descendant-pid")).unwrap().parse::<u32>().unwrap();
        let sample=observation.members().unwrap();let mut expected=vec![root,descendant];expected.sort_unstable();
        assert_eq!(sample.ids,expected);assert!(sample.is_live(root).unwrap()&&sample.is_live(descendant).unwrap());assert!(!sample.ids.contains(&outside_pid));
        drop(sample);guard.stop().unwrap();assert!(!tokio::time::timeout(Duration::from_secs(10),child.wait()).await.unwrap().unwrap().success());
        assert!(!d.path().join("release").exists()&&!d.path().join("survived").exists()&&!d.path().join("leader-completed").exists());
        // Only the owned admitted job was stopped. The unrelated disposable
        // process is released normally and proves it was not affected.
        std::fs::write(other.path().join("release"),b"release").unwrap();
        assert!(tokio::time::timeout(Duration::from_secs(10),outsider.wait()).await.unwrap().unwrap().success());
        assert!(other.path().join("survived").exists());
    }

    #[tokio::test]
    async fn canceled_process_group_stops_descendant() {
        let d = tempfile::tempdir().unwrap();
        let (mut child, mut guard) = spawn(Command::from(helper("leader-wait", d.path()))).await.unwrap();
        ready(d.path()).await;
        guard.stop().unwrap();
        let status = tokio::time::timeout(Duration::from_secs(10), child.wait()).await.unwrap().unwrap();
        assert!(!status.success());
        tokio::time::sleep(DELAY + Duration::from_millis(250)).await;
        assert!(!d.path().join("survived").exists(), "descendant escaped cancellation");
        assert!(!d.path().join("leader-completed").exists(), "leader escaped cancellation");
    }

    #[tokio::test]
    async fn successful_leader_exit_stops_descendant_without_pipes() {
        let d = tempfile::tempdir().unwrap();
        let (mut child, mut guard) = spawn(Command::from(helper("leader-exit", d.path()))).await.unwrap();
        let status = tokio::time::timeout(Duration::from_secs(15), guard.wait(&mut child)).await.unwrap().unwrap();
        assert!(status.success());
        assert!(d.path().join("ready").exists());
        tokio::time::sleep(DELAY + Duration::from_millis(250)).await;
        assert!(!d.path().join("survived").exists(), "descendant escaped normal exit");
    }

    #[cfg(any(windows, target_os = "linux"))]
    #[tokio::test]
    async fn direct_child_does_not_survive_abrupt_parent_exit() {
        let d = tempfile::tempdir().unwrap();
        let mut command = Command::from(helper("abrupt-parent", d.path()));
        command.kill_on_drop(true);
        let mut parent = command.spawn().unwrap();
        let status = tokio::time::timeout(Duration::from_secs(20), parent.wait()).await.unwrap().unwrap();
        assert_eq!(status.code(), Some(91));
        assert!(d.path().join("ready").exists());
        tokio::time::sleep(DELAY + Duration::from_millis(250)).await;
        assert!(!d.path().join("survived").exists(), "child escaped abrupt parent exit");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn unix_file_size_is_hard_limited() {
        let d = tempfile::tempdir().unwrap();
        let (mut child, mut guard) = spawn(Command::from(helper("file-limit", d.path()))).await.unwrap();
        let _status = tokio::time::timeout(Duration::from_secs(15), guard.wait(&mut child)).await.unwrap().unwrap();
        // SIGXFSZ may terminate the helper, or ftruncate may return EFBIG.
        assert!(std::fs::metadata(d.path().join("too-large")).unwrap().len() <= FILE_LIMIT);
    }

    #[cfg(any(windows, target_os = "linux"))]
    #[tokio::test]
    async fn os_memory_guard_rejects_over_limit() {
        let d = tempfile::tempdir().unwrap();
        let (mut child, mut guard) = spawn(Command::from(helper("memory-limit", d.path()))).await.unwrap();
        let status = tokio::time::timeout(Duration::from_secs(15), guard.wait(&mut child)).await.unwrap().unwrap();
        assert!(status.success(), "memory guard did not reject allocation");
    }
}
