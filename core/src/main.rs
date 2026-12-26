use gitdock_core::{framing, git::{self, Context, Git}, pb::{
    request::Action, response::Result as Reply, CancelAccepted, ErrorCode, HelloResult,
    Request, Response,
}};
use prost::Message;
use tokio::{io, sync::{mpsc, watch}, task::JoinHandle};

const MAJOR: u32 = 1;
enum Update { None, Git(Git), Repository(Context) }
struct Completion { response: Response, update: Update }
struct Active { id: u64, cancel: watch::Sender<bool>, worker: JoinHandle<Completion> }

fn reply(r: &Request, result: Reply) -> Response {
    Response { request_id: r.request_id, generation: r.generation, result: Some(result) }
}
fn error(r: &Request, code: ErrorCode, message: &str) -> Response {
    reply(r, Reply::Failure(git::failure(code, message)))
}

async fn execute(r: Request, git: Option<Git>, ctx: Option<Context>, cancel: git::Cancel) -> Completion {
    let mut update = Update::None;
    let result = match r.action.clone() {
        Some(Action::Hello(h)) if git.is_none() => {
            if h.major != MAJOR {
                Err(git::failure(ErrorCode::Incompatible, "协议主版本不匹配"))
            } else {
                Git::probe(&h.git_executable, cancel).await.map(|g| {
                    let info = HelloResult { major: MAJOR, git_version: g.version.clone(), read_only: true };
                    update = Update::Git(g);
                    Reply::Hello(info)
                })
            }
        },
        Some(Action::Open(o)) if git.is_some() => git.unwrap().open(&o.directory, o.trusted, cancel).await.map(|c| {
            let repo = c.repo.clone();
            update = Update::Repository(c);
            Reply::Repository(repo)
        }),
        Some(Action::History(h)) if git.is_some() && ctx.is_some() => {
            git.unwrap().history(&ctx.unwrap(), &h, cancel).await.map(Reply::History)
        },
        Some(Action::PrepareHistoryIndex(q)) if git.is_some() && ctx.is_some() => {
            let mut c = ctx.unwrap();
            git.unwrap().prepare_history_index(&mut c, &q, r.request_id, cancel).await.map(|info| {
                update = Update::Repository(c);
                Reply::HistoryIndex(info)
            })
        },
        Some(Action::Staged(q)) if git.is_some() && ctx.is_some() => {
            git.unwrap().staged(&ctx.unwrap(), &q, cancel).await.map(Reply::Staged)
        },
        Some(Action::StagedPreview(q)) if git.is_some() && ctx.is_some() => {
            git.unwrap().staged_preview(&ctx.unwrap(),&q,cancel).await.map(Reply::StagedPreview)
        },
        Some(Action::FilePreview(q)) if git.is_some() && ctx.is_some() => {
            let mut c=ctx.unwrap();
            git.unwrap().file_preview(&mut c,&q,cancel).await.map(|page|{
                update=Update::Repository(c);Reply::FilePreview(page)
            })
        },
        Some(Action::Detail(d)) if git.is_some() && ctx.is_some() => {
            git.unwrap().detail(&ctx.unwrap(), &d, cancel).await.map(Reply::Detail)
        },
        _ => Err(git::failure(ErrorCode::InvalidRequest, "请先握手并打开可信仓库"))
    };
    Completion { response: reply(&r, result.unwrap_or_else(Reply::Failure)), update }
}

async fn send(out: &mut io::Stdout, mut r: Response) -> std::io::Result<()> {
    if r.encoded_len() > framing::MAX_FRAME {
        r.result = Some(Reply::Failure(git::failure(ErrorCode::ResourceLimit, "响应超过安全预算")));
    }
    framing::write(out, &r).await
}

#[tokio::main(flavor = "multi_thread", worker_threads = 2)]
async fn main() -> std::io::Result<()> {
    // Separate reader task: select! must not cancel mid-frame reads.
    let (tx, mut rx) = mpsc::channel::<Request>(4);
    tokio::spawn(async move {
        let mut stdin = io::stdin();
        while let Ok(Some(r)) = framing::read(&mut stdin).await {
            if tx.send(r).await.is_err() { break; }
        }
    });
    let mut out = io::stdout();
    let mut git: Option<Git> = None;
    let mut ctx: Option<Context> = None;
    let mut active: Option<Active> = None;
    let mut last_id = 0;
    let mut idle_pending = false;
    loop {
        enum Event { IdleIndex, Request(Option<Request>), Complete(std::result::Result<Completion, tokio::task::JoinError>) }
        let event = if let Some(a) = active.as_mut() {
            tokio::select! {
                request = rx.recv() => Event::Request(request),
                result = &mut a.worker => Event::Complete(result)
            }
        } else if idle_pending {
            tokio::select! {
                biased;
                request = rx.recv() => Event::Request(request),
                _ = tokio::time::sleep(std::time::Duration::from_millis(500)) => Event::IdleIndex
            }
        } else { Event::Request(rx.recv().await) };
        match event {
            Event::IdleIndex => {
                idle_pending = false;
                if let Some(c) = ctx.as_ref() { c.schedule_index_idle(); }
            },
            Event::Request(None) => {
                if let Some(a) = active.take() {
                    let _ = a.cancel.send(true);
                    let _ = a.worker.await;
                }
                break;
            },
            Event::Request(Some(r)) => {
                if r.request_id == 0 || r.request_id <= last_id {
                    send(&mut out, error(&r, ErrorCode::InvalidRequest, "请求标识必须单调递增")).await?;
                    continue;
                }
                last_id = r.request_id;
                if let Some(Action::Cancel(c)) = &r.action {
                    let accepted = active.as_ref().is_some_and(|a| {
                        a.id == c.target_request_id && a.cancel.send(true).is_ok()
                    });
                    send(&mut out, reply(&r, Reply::Cancel(CancelAccepted { target_request_id: c.target_request_id, accepted }))).await?;
                    continue;
                }
                if active.is_some() {
                    send(&mut out, error(&r, ErrorCode::Busy, "已有查询运行，请取消或等待")).await?;
                    continue;
                }
                // A new open attempt invalidates the previous context, even if opening fails.
                if matches!(&r.action, Some(Action::Open(_))) { ctx = None; }
                if matches!(&r.action,Some(Action::FilePreview(q)) if q.snapshot_id.is_empty()) ||
                    matches!(&r.action,Some(Action::Detail(_)|Action::Staged(_)|Action::StagedPreview(_)|Action::PrepareHistoryIndex(_))) {
                    if let Some(c)=ctx.as_mut(){c.discard_preview();}
                }
                if matches!(&r.action, Some(Action::PrepareHistoryIndex(_))) {
                    if let Some(c) = ctx.as_mut() { c.discard_index(); }
                }
                let (cancel, receiver) = watch::channel(false);
                let id = r.request_id;
                let worker = tokio::spawn(execute(r, git.clone(), ctx.clone(), receiver));
                active = Some(Active { id, cancel, worker });
            },
            Event::Complete(result) => {
                let a = active.take().expect("active worker");
                idle_pending = true;
                let completion = match result {
                    Ok(c) => c,
                    Err(_) => {
                        // Do not emit arbitrary panic information or retry.
                        break;
                    }
                };
                let was_canceled = *a.cancel.borrow();
                if was_canceled {
                    let mut response = completion.response;
                    response.result = Some(Reply::Failure(git::failure(ErrorCode::Canceled, "查询已取消")));
                    send(&mut out, response).await?;
                    continue;
                }
                match completion.update {
                    Update::None => {},
                    Update::Git(value) => git = Some(value),
                    Update::Repository(value) => ctx = Some(value)
                }
                send(&mut out, completion.response).await?;
            }
        }
    }
    Ok(())
}
