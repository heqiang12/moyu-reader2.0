use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use std::future::Future;
use serde_json::{json, Value};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
#[path = "lifetime.rs"]
mod lifetime;

const MAX_FRAME_BYTES: u64 = 8 * 1024 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

fn java_resource_path(root: &Path) -> Result<PathBuf, String> {
    let path = root.to_str().ok_or("核心路径不是有效Unicode")?;
    // Java classpath does not recognize Windows canonical-path prefixes (including verbatim UNC).
    #[cfg(windows)]
    let path = match path.strip_prefix(r"\\?\UNC\") {
        Some(unc) => format!(r"\\{unc}"),
        None => path.strip_prefix(r"\\?\").unwrap_or(path).to_owned(),
    };
    Ok(PathBuf::from(path))
}

pub struct Legado {
    java: PathBuf,
    classpath: String,
    process: Option<Process>,
}

impl Clone for Legado {
    fn clone(&self) -> Self {
        Self {
            java: self.java.clone(),
            classpath: self.classpath.clone(),
            process: None,
        }
    }
}

struct Process {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    diagnostics: tokio::task::JoinHandle<String>,
}

async fn read_frame(output: &mut (impl AsyncBufRead + Unpin)) -> Result<Value, String> {
    let mut frame = Vec::new();
    let bytes = output.take(MAX_FRAME_BYTES + 1).read_until(b'\n', &mut frame).await.map_err(|e| format!("读取Legado响应失败: {e}"))?;
    if bytes == 0 { return Err("Legado进程已退出，未收到完整响应".into()); }
    if bytes as u64 > MAX_FRAME_BYTES || frame.last() != Some(&b'\n') { return Err("Legado响应帧超过8MiB或未完整结束".into()); }
    let response: Value = serde_json::from_slice(&frame).map_err(|e| format!("Legado响应不是有效JSON: {e}"))?;
    if response.get("protocol").and_then(Value::as_u64) != Some(1) { return Err("Legado响应协议版本不匹配".into()); }
    Ok(response)
}

impl Legado {
    pub fn from_runtime(root: &Path) -> Result<Self, String> {
        let root = java_resource_path(root)?;
        for file in ["java/bin/java.exe", "bridge.jar", "core.jar"] {
            if !root.join(file).is_file() { return Err(format!("随包核心资源缺失: {}", root.join(file).display())); }
        }
        if !root.join("lib").is_dir() { return Err("随包核心依赖目录缺失".into()); }
        let classpath = [root.join("bridge.jar"), root.join("core.jar"), root.join("lib/*")];
        let classpath = std::env::join_paths(classpath).map_err(|e| e.to_string())?.into_string().map_err(|_| "核心路径不是有效Unicode")?;
        Ok(Self::new(root.join("java/bin/java.exe"), classpath))
    }

    pub fn new(java: impl AsRef<Path>, classpath: String) -> Self {
        Self { java: java.as_ref().to_path_buf(), classpath, process: None }
    }

    async fn start(&self) -> Result<Process, String> {
        lifetime::ensure_child_lifetime()?;
        let mut command = Command::new(&self.java);
        command.args(["-Xms8m", "-Xmx64m", "-XX:+UseSerialGC", "-XX:TieredStopAtLevel=1", "-Dfile.encoding=UTF-8", "-cp", &self.classpath, "moyu.legado.Bridge"])
            .env_remove("JAVA_TOOL_OPTIONS").env_remove("JDK_JAVA_OPTIONS").env_remove("_JAVA_OPTIONS")
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
        #[cfg(windows)]
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
        let mut child = command.spawn().map_err(|e| format!("启动Legado进程失败: {e}"))?;
        let input = child.stdin.take().ok_or("Legado标准输入不可用")?;
        let output = BufReader::new(child.stdout.take().ok_or("Legado标准输出不可用")?);
        let stderr = child.stderr.take().ok_or("Legado标准错误不可用")?;
        let diagnostics = tokio::spawn(async move {
            let mut bytes = Vec::new();
            let _ = stderr.take(8192).read_to_end(&mut bytes).await;
            String::from_utf8_lossy(&bytes).into_owned()
        });
        let mut process = Process { child, input, output, diagnostics };
        let greeting = read_frame(&mut process.output).await?;
        if greeting.get("ready") != Some(&Value::Bool(true)) || greeting.get("core").and_then(Value::as_str) != Some("reader-2.5.4") {
            return Err("Legado启动握手不匹配".into());
        }
        Ok(process)
    }

    pub async fn request(&mut self, request: Value) -> Result<Value, String> {
        self.request_with_host(request, |_| async { Err("此探测没有连接业务宿主".into()) }).await
    }

    pub async fn request_with_host<F, Fut>(&mut self, mut request: Value, mut host: F) -> Result<Value, String>
    where F: FnMut(Value) -> Fut, Fut: Future<Output = Result<Value, String>> {
        let object = request.as_object_mut().ok_or("Legado请求必须是JSON对象")?;
        object.insert("protocol".into(), json!(1));
        if !matches!(object.get("op").and_then(Value::as_str), Some("batch" | "url" | "kinds" | "search" | "explore" | "info" | "toc" | "content")) { return Err("Legado操作尚未接入".into()); }
        let mut bytes = serde_json::to_vec(&request).map_err(|e| e.to_string())?;
        bytes.push(b'\n');
        if bytes.len() as u64 > MAX_FRAME_BYTES { return Err("Legado请求帧超过8MiB限制".into()); }
        let result = tokio::time::timeout(REQUEST_TIMEOUT, async {
            // Own the in-flight child: cancellation drops/kills it rather than reusing a desynchronized pipe.
            let mut process = match self.process.take() { Some(process) => process, None => self.start().await? };
            process.input.write_all(&bytes).await.map_err(|e| format!("写入Legado请求失败: {e}"))?;
            process.input.flush().await.map_err(|e| format!("发送Legado请求失败: {e}"))?;
            let mut host_calls = 0;
            let mut previous_id = 0;
            let response = loop {
                let response = match read_frame(&mut process.output).await {
                Ok(response) => response,
                Err(error) => {
                    let _ = process.child.kill().await;
                    let _ = process.child.wait().await;
                    let diagnostic = process.diagnostics.await.unwrap_or_default();
                    return Err(format!("{error}\n{diagnostic}"));
                }
                };
                if response.get("op").and_then(Value::as_str) != Some("host") { break response; }
                host_calls += 1;
                let id = response.get("id").and_then(Value::as_u64).filter(|id| *id > previous_id)
                    .ok_or("Legado宿主回调身份无效")?;
                if host_calls > 256 || response.get("method").and_then(Value::as_str).is_none() || response.get("args").is_none() {
                    return Err("Legado宿主回调超过预算或格式无效".into());
                }
                previous_id = id;
                let answer = match host(response).await {
                    Ok(value) => json!({"protocol":1,"op":"hostResult","id":id,"ok":true,"result":value}),
                    Err(error) => json!({"protocol":1,"op":"hostResult","id":id,"ok":false,"error":error}),
                };
                let mut frame = serde_json::to_vec(&answer).map_err(|e| e.to_string())?;
                frame.push(b'\n');
                if frame.len() as u64 > MAX_FRAME_BYTES { return Err("Legado宿主响应超过8MiB限制".into()); }
                process.input.write_all(&frame).await.map_err(|e| format!("写入Legado宿主响应失败: {e}"))?;
                process.input.flush().await.map_err(|e| e.to_string())?;
            };
            self.process = Some(process);
            Ok(response)
        }).await.unwrap_or_else(|_| Err("Legado请求超过15秒限制，已停止该进程".into()));
        let response = match result {
            Ok(response) => response,
            Err(error) => { self.stop().await; return Err(error); }
        };
        match response.get("ok").and_then(Value::as_bool) {
            Some(true) if response.get("rows").is_some_and(Value::is_array) || response.get("request").is_some_and(Value::is_object)
                || response.get("result").is_some_and(|value| value.is_array() || value.is_object() || value.is_string()) => Ok(response),
            Some(false) => Err(response.get("error").and_then(Value::as_str).unwrap_or("Legado规则执行失败").to_string()),
            _ => { self.stop().await; Err("Legado响应缺少有效结果".into()) }
        }
    }

    pub fn pid(&self) -> Option<u32> { self.process.as_ref().and_then(|process| process.child.id()) }

    pub async fn stop(&mut self) {
        if let Some(mut process) = self.process.take() {
            let _ = process.child.kill().await;
            let _ = process.child.wait().await;
        }
    }

    pub async fn shutdown(&mut self) -> Result<(), String> {
        let Some(mut process) = self.process.take() else { return Ok(()); };
        let result = tokio::time::timeout(Duration::from_secs(3), async {
            process.input.write_all(b"{\"protocol\":1,\"op\":\"quit\"}\n").await.map_err(|e| e.to_string())?;
            process.input.flush().await.map_err(|e| e.to_string())?;
            let status = process.child.wait().await.map_err(|e| e.to_string())?;
            if !status.success() { return Err(format!("Legado退出异常: {status}")); }
            Ok(())
        }).await.unwrap_or_else(|_| Err("Legado退出超时".into()));
        let _ = process.child.kill().await;
        let _ = process.child.wait().await;
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn java_paths_preserve_drive_unc_spaces_and_unicode() {
        for (input, expected) in [
            (r"\\?\C:\QA 阅读\legado", r"C:\QA 阅读\legado"),
            (r"\\?\UNC\server\shared folder\legado", r"\\server\shared folder\legado"),
            (r"C:\QA 阅读\legado", r"C:\QA 阅读\legado"),
            (r"\\server\shared folder\legado", r"\\server\shared folder\legado"),
        ] { assert_eq!(java_resource_path(Path::new(input)).unwrap(), PathBuf::from(expected)); }
    }

    #[tokio::test]
    async fn rejects_corrupt_incomplete_and_incompatible_frames() {
        for data in ["not-json\n", "{\"protocol\":2}\n", "{\"protocol\":1}", ""] {
            let mut reader = BufReader::new(std::io::Cursor::new(data.as_bytes()));
            assert!(read_frame(&mut reader).await.is_err());
        }
        let mut reader = BufReader::new(std::io::Cursor::new(b"{\"protocol\":1,\"ok\":true}\n"));
        assert_eq!(read_frame(&mut reader).await.unwrap()["ok"], true);
        let oversized = vec![b'x'; MAX_FRAME_BYTES as usize + 1];
        assert!(read_frame(&mut BufReader::new(std::io::Cursor::new(oversized))).await.is_err());
    }
}
