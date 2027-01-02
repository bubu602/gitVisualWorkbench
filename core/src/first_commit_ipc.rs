//! Framed transaction authorization boundary, instantiated only in disposable
//! tests. The installed dispatcher explicitly rejects every write action.
use crate::{first_commit::{self as fc,Prepared,Receipt,Active,CommitStamp},pb::{self,request::Action,response::Result as Reply,Request,Response},
    task_ledger::{Key,Ledger,State,Task,Unresolved},task_store::{Kind,RecordSpec,Store}};
use sha2::{Digest,Sha256};
use std::io::Read;
use crate::index_transaction::{Error,Result};

pub(crate) struct Session{
    generation:u64,last_request:u64,plan:Key,receipt_digest:Key,challenge:[u8;32],
    candidate:Option<CommitStamp>,prepared:Option<Prepared>,receipt:Receipt,
    task:Option<i64>,
}
fn task_result(plan:Key,t:Task)->pb::FirstCommitTask{
    use pb::FirstCommitTaskState as S;
    let state=match t.state{State::Queued=>S::Queued,State::Running=>S::Running,State::CancelRequested=>S::CancelRequested,
        State::Paused=>S::Paused,State::Partial=>S::Partial,State::Unknown=>S::Unknown,State::Completed=>S::Completed,
        State::Failed=>S::Failed,State::Canceled=>S::Canceled,State::Abandoned=>S::Abandoned};
    pb::FirstCommitTask{plan_id:plan.0.to_vec(),task_id:t.id,sequence:t.sequence,state:state as i32}
}
impl Session{
    pub(crate) fn prepared(generation:u64,prepared:Prepared)->Result<Self>{
        if generation==0{return Err(Error::Invalid);}
        let candidate=prepared.candidate_stamp().clone();let receipt=prepared.receipt().clone();let plan=receipt.plan_key();
        let receipt_digest=Key(Sha256::digest(receipt.encode()).into());let mut challenge=[0;32];
        std::fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|Error::Unverified)?;
        Ok(Self{generation,last_request:0,plan,receipt_digest,challenge,candidate:Some(candidate),prepared:Some(prepared),receipt,task:None})
    }
    pub(crate) fn recovery(generation:u64,ledger:&Ledger,entry:&Unresolved,store:&Store,stored:RecordSpec)->Result<Self>{
        if generation==0||entry.task.id<=0||stored.kind!=Kind::Receipt||stored.id!=entry.plan{return Err(Error::Invalid);}
        let mut bytes=Vec::new();
        store.read(stored,||false).map_err(|_|Error::Unverified)?.read_to_end(&mut bytes).map_err(|_|Error::Unverified)?;
        let receipt=Receipt::load_unresolved(ledger,entry,&bytes)?;let task=entry.task.id;
        let plan=receipt.plan_key();let receipt_digest=Key(Sha256::digest(receipt.encode()).into());
        Ok(Self{generation,last_request:0,plan,receipt_digest,challenge:[0;32],candidate:None,prepared:None,receipt,task:Some(task)})
    }
    pub(crate) fn dispatch(&mut self,r:Request,ledger:&mut Ledger,store:&Store,stored:RecordSpec,
        execute:impl FnOnce(Active,&mut Ledger)->Result<Task>,guard:&impl fc::RecoveryGuard)->Response{
        let request_id=r.request_id;let generation=r.generation;
        let result=(||{
            if request_id==0||request_id<=self.last_request{return Err(Error::Stale);}
            self.last_request=request_id;
            if generation!=self.generation{return Err(Error::Stale);}
            match r.action{
                Some(Action::FirstCommitReview(_))=>{
                    let c=self.candidate.as_ref().ok_or(Error::Stale)?;
                    if self.prepared.is_none(){return Err(Error::Stale);}
                    Ok(Reply::FirstCommitReview(pb::FirstCommitPlan{plan_id:self.plan.0.to_vec(),receipt_digest:self.receipt_digest.0.to_vec(),
                        challenge:self.challenge.to_vec(),candidate_oid:String::from_utf8(c.oid.clone()).map_err(|_|Error::Invalid)?,
                        tree_oid:String::from_utf8(c.tree_oid.clone()).map_err(|_|Error::Invalid)?,independently_restored:true}))
                }
                Some(Action::FirstCommitConfirm(q))=>{
                    if q.plan_id!=self.plan.0||q.receipt_digest!=self.receipt_digest.0||q.challenge!=self.challenge||
                        !q.explicitly_confirmed||self.candidate.is_none(){return Err(Error::Invalid);}
                    if let Some(id)=self.task{return Ok(Reply::FirstCommitConfirm(task_result(self.plan,ledger.get(id)?)));}
                    // No client can supply serialized receipt bytes or a claim.
                    // Read and verify the enrolled persistent record afresh.
                    if stored.kind!=Kind::Receipt||stored.id!=self.plan||stored.digest!=self.receipt_digest{return Err(Error::Unverified);}
                    let mut bytes=Vec::new();
                    store.read(stored,||false).map_err(|_|Error::Unverified)?.read_to_end(&mut bytes).map_err(|_|Error::Unverified)?;
                    if bytes!=self.receipt.encode(){return Err(Error::Unverified);}
                    let prepared=self.prepared.take().ok_or(Error::Stale)?;
                    let (submitted,pending)=prepared.confirm(ledger,&bytes)?;
                    self.task=Some(submitted.id);
                    let task=match pending{
                        Some(p)=>{let active=p.claim(ledger)?;execute(active,ledger)?},
                        None=>submitted,
                    };
                    Ok(Reply::FirstCommitConfirm(task_result(self.plan,task)))
                }
                Some(Action::FirstCommitStatus(q))=>{
                    if q.plan_id!=self.plan.0{return Err(Error::Stale);}
                    Ok(Reply::FirstCommitStatus(task_result(self.plan,ledger.get(self.task.ok_or(Error::Stale)?)?)))
                }
                Some(Action::FirstCommitReconcile(q))=>{
                    if q.plan_id!=self.plan.0{return Err(Error::Stale);}
                    let t=self.receipt.reconcile(ledger,self.task.ok_or(Error::Stale)?,guard)?;
                    Ok(Reply::FirstCommitReconcile(task_result(self.plan,t)))
                }
                _=>Err(Error::Unsupported),
            }
        })().unwrap_or_else(|e|{
            let code=match e{Error::Stale=>pb::ErrorCode::StaleContext,Error::Unsupported=>pb::ErrorCode::Unsupported,
                Error::Busy=>pb::ErrorCode::Busy,Error::Canceled=>pb::ErrorCode::Canceled,_=>pb::ErrorCode::InvalidRequest};
            Reply::Failure(pb::Failure{code:code as i32,message:"transaction request refused".into(),..Default::default()})
        });
        Response{request_id,generation,result:Some(result)}
    }
}
