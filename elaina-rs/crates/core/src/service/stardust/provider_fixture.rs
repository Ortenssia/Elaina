//! A scripted OpenAI-compatible provider for service tests: each request
//! waits until the test answers it, so a test can inspect a request before
//! choosing the reply.
use serde_json::{json, Value};
use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::{mpsc, oneshot},
    task::JoinSet,
};

pub(crate) struct Captured {
    pub(crate) body: Value,
    pub(crate) headers: String,
    answer: oneshot::Sender<(u16, Vec<u8>, oneshot::Sender<()>)>,
}
impl Captured {
    pub(crate) async fn reply(self, status: u16, body: Vec<u8>) {
        let (done, rx) = oneshot::channel();
        let _ = self.answer.send((status, body, done));
        let _ = tokio::time::timeout(Duration::from_secs(5), rx)
            .await
            .unwrap();
    }
    pub(crate) async fn text(self, text: &str) {
        self.reply(200, sse_text(text)).await;
    }
    pub(crate) async fn calls(self, calls: Vec<Value>) {
        self.reply(200, sse_calls(calls)).await;
    }
}
pub(crate) struct HttpFixture {
    pub(crate) url: String,
    requests: mpsc::UnboundedReceiver<Captured>,
    pub(crate) count: Arc<AtomicUsize>,
    task: tokio::task::JoinHandle<()>,
}
impl HttpFixture {
    pub(crate) async fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let (tx, requests) = mpsc::unbounded_channel();
        let count = Arc::new(AtomicUsize::new(0));
        let counter = count.clone();
        let task = tokio::spawn(async move {
            let mut children = JoinSet::new();
            loop {
                tokio::select! {
                    accepted=listener.accept()=>{let Ok((mut socket,_))=accepted else{break};let tx=tx.clone();let counter=counter.clone();children.spawn(async move{let mut bytes=Vec::new();let mut buffer=[0;4096];let(headers,body)=loop{let read=socket.read(&mut buffer).await.unwrap();if read==0{return}bytes.extend_from_slice(&buffer[..read]);assert!(bytes.len()<=2*1024*1024);let Some(end)=bytes.windows(4).position(|w|w==b"\r\n\r\n")else{continue};let headers=String::from_utf8(bytes[..end].to_vec()).unwrap();let length=headers.lines().find_map(|l|l.to_ascii_lowercase().strip_prefix("content-length: ").map(str::to_owned)).unwrap().parse::<usize>().unwrap();if bytes.len()<end+4+length{continue}break(headers,serde_json::from_slice::<Value>(&bytes[end+4..end+4+length]).unwrap())};counter.fetch_add(1,Ordering::SeqCst);let(answer,rx)=oneshot::channel();if tx.send(Captured{body,headers,answer}).is_err(){return}let Ok((status,body,done))=rx.await else{return};let head=format!("HTTP/1.1 {status} Result\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len());let _=socket.write_all(head.as_bytes()).await;let _=socket.write_all(&body).await;let _=done.send(());});},
                    _=children.join_next(),if !children.is_empty()=>{}
                }
            }
        });
        Self {
            url,
            requests,
            count,
            task,
        }
    }
    pub(crate) async fn next(&mut self) -> Captured {
        tokio::time::timeout(Duration::from_secs(5), self.requests.recv())
            .await
            .unwrap()
            .unwrap()
    }
}
impl Drop for HttpFixture {
    fn drop(&mut self) {
        self.task.abort();
    }
}
pub(crate) fn call(id: &str, name: &str, args: Value) -> Value {
    json!({"index":0,"id":id,"type":"function","function":{"name":name,"arguments":args.to_string()}})
}
pub(crate) fn sse_text(text: &str) -> Vec<u8> {
    format!(
        "data: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
        json!({"choices":[{"index":0,"delta":{"content":text}}]}),
        json!({"choices":[{"index":0,"delta":{},"finish_reason":"stop"}]})
    )
    .into_bytes()
}
pub(crate) fn sse_calls(mut calls: Vec<Value>) -> Vec<u8> {
    for (index, call) in calls.iter_mut().enumerate() {
        call["index"] = json!(index);
    }
    format!(
        "data: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
        json!({"choices":[{"index":0,"delta":{"tool_calls":calls}}]}),
        json!({"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]})
    )
    .into_bytes()
}
