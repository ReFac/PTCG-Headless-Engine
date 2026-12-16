//! Keep one process per scenario and read one complete reply per request.
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Child, ChildStdout, Command, Stdio},
};

pub struct Jsonl {
    child: Child,
    out: BufReader<ChildStdout>,
}

impl Jsonl {
    pub fn new(cmd: &mut Command) -> Self {
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        Self { child, out }
    }

    pub fn request(&mut self, req: Value) -> Value {
        writeln!(self.child.stdin.as_mut().unwrap(), "{req}").unwrap();
        let mut reply = String::new();
        assert!(self.out.read_line(&mut reply).unwrap() > 0, "{req}");
        serde_json::from_str(&reply).unwrap()
    }

    pub fn ok(&mut self, req: Value) -> Value {
        let reply = self.request(req);
        assert!(reply.get("error").is_none(), "{reply}");
        reply
    }
}

impl Drop for Jsonl {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let trailing = self.out.read_to_end(&mut Vec::new());
        let status = self.child.wait();
        if !std::thread::panicking() {
            assert_eq!(trailing.unwrap(), 0, "unexpected JSONL output");
            assert!(status.unwrap().success());
        }
    }
}
