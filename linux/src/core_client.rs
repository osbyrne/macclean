use std::env;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

pub const CLI_COMMANDS: &[&str] = &[
    "help",
    "-h",
    "--help",
    "-V",
    "--version",
    "scan",
    "clean",
    "autoclean",
    "check",
    "--worker",
];

pub fn locate_core_executable() -> Option<PathBuf> {
    if let Ok(explicit) = env::var("MACCLEAN_CORE_BIN") {
        let p = PathBuf::from(explicit);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Ok(exe) = env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join("macclean-core");
        if sibling.is_file() {
            return Some(sibling);
        }
    }
    for rel in ["target/macclean-core", "../target/macclean-core"] {
        let candidate = PathBuf::from(rel);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub fn try_passthrough_cli() -> Option<i32> {
    let args: Vec<String> = env::args().skip(1).collect();
    let first = args.first()?.as_str();
    if !CLI_COMMANDS.contains(&first) {
        return None;
    }
    let Some(core) = locate_core_executable() else {
        eprintln!("[MacClean] Missing macclean-core helper binary.");
        return Some(1);
    };
    let status = Command::new(core).args(&args).status();
    match status {
        Ok(s) => Some(s.code().unwrap_or(1)),
        Err(err) => {
            eprintln!("[MacClean] Failed to run macclean-core: {err}");
            Some(1)
        }
    }
}

struct WorkerProcess {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

#[allow(dead_code)]
pub struct CoreClient {
    inner: Mutex<Option<WorkerProcess>>,
    next_id: AtomicU64,
}

#[allow(dead_code)]
impl CoreClient {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(None),
            next_id: AtomicU64::new(1),
        }
    }

    pub fn call_with_progress<F>(
        &self,
        op: &str,
        mut params: Value,
        mut on_progress: F,
    ) -> Result<(Value, String), String>
    where
        F: FnMut(&Value),
    {
        let req_id = format!("req-{}", self.next_id.fetch_add(1, Ordering::Relaxed));
        if let Some(obj) = params.as_object_mut() {
            obj.insert("op".into(), json!(op));
            obj.insert("reqId".into(), json!(req_id));
        } else {
            params = json!({ "op": op, "reqId": req_id });
        }

        let mut guard = self
            .inner
            .lock()
            .map_err(|_| "Core lock poisoned".to_string())?;
        if guard.is_none() {
            *guard = Some(Self::spawn_worker()?);
        }

        let proc = guard.as_mut().ok_or("Core worker unavailable")?;
        let line = serde_json::to_string(&params).map_err(|e| e.to_string())?;
        if let Err(err) = writeln!(proc.stdin, "{line}").and_then(|()| proc.stdin.flush()) {
            *guard = None;
            return Err(format!("Failed writing to macclean-core: {err}"));
        }

        let mut raw = String::new();
        loop {
            raw.clear();
            let n = proc
                .stdout
                .read_line(&mut raw)
                .map_err(|e| format!("Failed reading from macclean-core: {e}"))?;
            if n == 0 {
                *guard = None;
                return Err("macclean-core exited unexpectedly".into());
            }
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            let msg: Value = match serde_json::from_str(trimmed) {
                Ok(v) => v,
                Err(_) => continue,
            };
            let kind = msg.get("kind").and_then(Value::as_str).unwrap_or("");
            let msg_req = msg.get("reqId").and_then(Value::as_str).unwrap_or("");
            if msg_req != req_id {
                continue;
            }
            if kind == "progress" {
                if let Some(data) = msg.get("data") {
                    on_progress(data);
                }
                continue;
            }
            if kind == "err" {
                let err_msg = msg
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("Core operation failed");
                return Err(err_msg.to_string());
            }
            let message = msg
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let data = msg.get("data").cloned().unwrap_or(Value::Null);
            return Ok((data, message));
        }
    }

    pub fn call(&self, op: &str, params: Value) -> Result<(Value, String), String> {
        self.call_with_progress(op, params, |_| {})
    }

    pub fn call_decoded<T: DeserializeOwned>(
        &self,
        op: &str,
        params: Value,
    ) -> Result<(T, String), String> {
        let (data, msg) = self.call(op, params)?;
        let decoded = serde_json::from_value(data).map_err(|e| format!("Decode error: {e}"))?;
        Ok((decoded, msg))
    }

    pub fn call_decoded_progress<T: DeserializeOwned, F: FnMut(&Value)>(
        &self,
        op: &str,
        params: Value,
        on_progress: F,
    ) -> Result<(T, String), String> {
        let (data, msg) = self.call_with_progress(op, params, on_progress)?;
        let decoded = serde_json::from_value(data).map_err(|e| format!("Decode error: {e}"))?;
        Ok((decoded, msg))
    }

    pub fn shutdown(&self) {
        if let Ok(mut guard) = self.inner.lock()
            && let Some(mut proc) = guard.take()
        {
            let _ = proc.child.kill();
            let _ = proc.child.wait();
        }
    }

    fn spawn_worker() -> Result<WorkerProcess, String> {
        let core_path = locate_core_executable()
            .ok_or_else(|| "Could not locate macclean-core helper binary.".to_string())?;
        let mut child = Command::new(core_path)
            .arg("--worker")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Failed to start macclean-core: {e}"))?;
        let stdin = child.stdin.take().ok_or("Missing worker stdin")?;
        let stdout = BufReader::new(child.stdout.take().ok_or("Missing worker stdout")?);
        Ok(WorkerProcess {
            child,
            stdin,
            stdout,
        })
    }
}

impl Drop for CoreClient {
    fn drop(&mut self) {
        self.shutdown();
    }
}
