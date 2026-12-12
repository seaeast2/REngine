//! Only native CLI executables and fixed arguments are accepted. Neither a
//! prompt nor a diagnostic from the CLI is ever appended to a command line.
use super::{Provider, Result};
use base64::prelude::*;
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, Read, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

const MAX_TEXT: usize = 2 * 1024 * 1024;
const MAX_LOG: u64 = 8 * 1024 * 1024;
const MAX_FRAME: usize = 16 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(300);
const POLL: Duration = Duration::from_millis(35);

pub(super) struct Scratch(pub(super) PathBuf, Vec<PathBuf>);

impl Scratch {
    pub(super) fn new() -> Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let builder = fs::DirBuilder::new();
        #[cfg(unix)]
        let builder = {
            use std::os::unix::fs::DirBuilderExt;
            let mut builder = builder;
            builder.mode(0o700);
            builder
        };
        for _ in 0..128 {
            let path = env::temp_dir().join(format!(
                "rengine-ai-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match builder.create(&path) {
                Ok(()) => return Ok(Self(path, vec![])),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        }
        Err("Cannot create a private AI working directory".into())
    }
    fn frame(&mut self, path: &std::path::Path) -> Result<String> {
        let (mime, data) = read_frame(path)?;
        let ext = if mime == "image/png" { "png" } else { "jpg" };
        let name = format!("frame-{}.{}", self.1.len(), ext);
        let target = self.0.join(&name);
        let mut output = fs::File::create_new(&target)?;
        self.1.push(target);
        output.write_all(&data)?;
        Ok(name)
    }
}

fn read_frame(path: &std::path::Path) -> Result<(&'static str, Vec<u8>)> {
    if !path.symlink_metadata()?.file_type().is_file() {
        return Err("Expected a regular image file".into());
    }
    let data = bounded(fs::File::open(path)?, MAX_FRAME, "image")?;
    let format = image::guess_format(&data)?;
    let mime = match format {
        image::ImageFormat::Png => "image/png",
        image::ImageFormat::Jpeg => "image/jpeg",
        _ => return Err("Expected a PNG or JPEG frame".into()),
    };
    // Reject corrupt frames before either CLI starts. Do not re-encode the
    // input: the bytes sent should match the recorded visual evidence.
    let mut decoder = image::ImageReader::with_format(io::Cursor::new(&data), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 * 1024 * 1024);
    decoder.limits(limits);
    decoder.decode()?;
    Ok((mime, data))
}

// One line, one user turn. Only image bytes travel with the prompt. The
// local paths and the project directory are never made available as tools.
fn claude_input(prompt: &str, frames: &[PathBuf], cancel: &dyn Fn() -> bool) -> Result<String> {
    let mut content = vec![json!({"type":"text","text":prompt})];
    for path in frames {
        if cancel() {
            return Err("AI request cancelled".into());
        }
        let (mime, bytes) = read_frame(path)?;
        let mut item = json!({"type":"image","source":{"type":"base64","media_type":mime}});
        item["source"]["data"] = Value::String(BASE64_STANDARD.encode(bytes));
        content.push(item);
    }
    let mut request = json!({"type":"user","message":{"role":"user"}});
    request["message"]["content"] = Value::Array(content);
    let mut line = serde_json::to_string(&request)?;
    line.push('\n');
    Ok(line)
}

fn claude_result(events: &str) -> Result<String> {
    let mut result = None;
    for line in events.lines().filter(|s| !s.trim().is_empty()) {
        let mut event: Value =
            serde_json::from_str(line).map_err(|_| "Claude Code returned invalid stream-json")?;
        match event["type"].as_str() {
            Some("result") => {
                if result.is_some() || event["subtype"] != "success" || event["is_error"] != false {
                    return Err(
                        "Claude Code did not return a single successful image response".into(),
                    );
                }
                match event["result"].take() {
                    Value::String(text) if !text.trim().is_empty() => result = Some(text),
                    _ => return Err("Claude Code returned an empty image response".into()),
                }
            }
            Some("control_request") => {
                return Err("Claude Code requested interactive access".into());
            }
            Some(_) => {} // system events and intermediate assistant text are not the answer
            None => return Err("Malformed Claude Code stream event".into()),
        }
    }
    result.ok_or_else(|| "Claude Code stream ended without an image result".into())
}

impl Drop for Scratch {
    fn drop(&mut self) {
        for frame in &self.1 {
            let _ = fs::remove_file(frame);
        }
        let _ = fs::remove_dir(&self.0);
    }
}

fn bounded(reader: impl Read, limit: usize, label: &str) -> io::Result<Vec<u8>> {
    let mut data = Vec::new();
    reader.take(limit as u64 + 1).read_to_end(&mut data)?;
    if data.len() > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("AI {label} exceeds {limit} bytes"),
        ));
    }
    Ok(data)
}

fn arguments(
    provider: Provider,
    cmd: &mut Command,
    frames: &[PathBuf],
    scratch: &mut Scratch,
) -> Result<()> {
    match provider {
        Provider::Codex => {
            cmd.args([
                "exec",
                "--ephemeral",
                "--skip-git-repo-check",
                "--ignore-user-config",
                "--sandbox",
                "read-only",
                "--color",
                "never",
            ]);
            for feature in [
                "shell_tool",
                "view_image",
                "plugins",
                "apps",
                "hooks",
                "multi_agent",
            ] {
                cmd.args(["--disable", feature]);
            }
            cmd.args(["-c", r#"web_search="disabled""#]);
            for frame in frames {
                cmd.arg("--image").arg(scratch.frame(frame)?);
            }
            cmd.arg("-");
        }
        Provider::Claude => {
            // --bare discards normal Claude login credentials. Restrict tools,
            // MCP, hooks and skill discovery while retaining that login.
            cmd.arg("-p");
            if frames.is_empty() {
                cmd.args(["--output-format", "text"]);
            } else {
                cmd.args([
                    "--input-format",
                    "stream-json",
                    "--output-format",
                    "stream-json",
                    "--verbose",
                ]);
            }
            cmd.args([
                "--tools",
                "",
                "--strict-mcp-config",
                "--disallowedTools",
                "mcp__*",
                "--disable-slash-commands",
                "--setting-sources",
                "user",
                "--settings",
                r#"{"disableAllHooks":true}"#,
                "--permission-mode",
                "dontAsk",
                "--no-session-persistence",
                "--max-turns",
                "1",
            ]);
        }
    }
    Ok(())
}

pub(super) fn ask(
    provider: Provider,
    prompt: &str,
    frames: &[PathBuf],
    cancel: &dyn Fn() -> bool,
) -> Result<String> {
    if cancel() {
        return Err("AI request cancelled".into());
    }
    if prompt.trim().is_empty() || prompt.len() > MAX_TEXT {
        return Err("Expected a non-empty AI request of at most 2 MiB".into());
    }
    if frames.len() > 4 {
        return Err("At most four AI input frames are supported".into());
    }
    let exe = provider.executable().ok_or_else(|| {
        format!(
            "{} CLI not found. Install it or set {} to its executable path.",
            provider.label(),
            provider.variable()
        )
    })?;
    let mut scratch = Scratch::new()?;
    let mut cmd = Command::new(exe);
    arguments(provider, &mut cmd, frames, &mut scratch)?;
    cmd.current_dir(&scratch.0);
    if provider == Provider::Claude && !frames.is_empty() {
        let request = claude_input(prompt, frames, cancel)?;
        let events = execute(cmd, provider, request, cancel, TIMEOUT)?;
        claude_result(&events)
    } else {
        execute(cmd, provider, prompt, cancel, TIMEOUT)
    }
}

// Ensure a cancellation, thread creation failure, or pipe error never leaves
// the provider running. Never wait on a pipe before checking the deadline.
struct Running(Child);
impl Drop for Running {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

fn execute(
    mut cmd: Command,
    provider: Provider,
    prompt: impl Into<String>,
    cancel: &dyn Fn() -> bool,
    timeout: Duration,
) -> Result<String> {
    if cancel() {
        return Err("AI request cancelled".into());
    }
    let label = provider.label();
    let since = Instant::now();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let mut running = Running(
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| {
                format!(
                    "Cannot launch {label} CLI ({e}). Check {}.",
                    provider.variable()
                )
            })?,
    );
    let child = &mut running.0;
    let mut stdin = child.stdin.take().ok_or("Missing AI stdin")?;
    let stdout = child.stdout.take().ok_or("Missing AI stdout")?;
    let stderr = child.stderr.take().ok_or("Missing AI stderr")?;
    let request = prompt.into().into_bytes();
    // Drain both pipes while feeding stdin. A command may fill stderr before
    // it consumes a large request. Diagnostics can echo user content or tokens.
    enum Pipe {
        Input(io::Result<()>),
        Output(io::Result<Vec<u8>>),
        Log(io::Result<u64>),
    }
    let (sender, messages) = mpsc::channel();
    let tx = sender.clone();
    thread::Builder::new().spawn(move || {
        let sent = stdin.write_all(&request);
        drop(stdin);
        let _ = tx.send(Pipe::Input(sent));
    })?;
    let tx = sender.clone();
    thread::Builder::new().spawn(move || {
        let _ = tx.send(Pipe::Output(bounded(stdout, MAX_TEXT, "output")));
    })?;
    thread::Builder::new().spawn(move || {
        let _ = sender.send(Pipe::Log(io::copy(
            &mut stderr.take(MAX_LOG + 1),
            &mut io::sink(),
        )));
    })?;

    let mut received = 0;
    let mut answer = Vec::new();
    loop {
        if cancel() {
            return Err("AI request cancelled".into());
        }
        if since.elapsed() >= timeout {
            return Err(format!("{label} CLI timeout after {} seconds", timeout.as_secs()).into());
        }
        if let Some(status) = child.try_wait()? {
            if !status.success() {
                return Err(format!("{label} CLI failed ({status}). Check the CLI version, login and service availability.").into());
            }
            if received == 3 {
                break;
            }
        }
        if received == 3 {
            thread::sleep(POLL);
            continue;
        }
        match messages.recv_timeout(POLL) {
            Ok(Pipe::Input(sent)) => sent.map_err(|e| format!("{label} CLI input failed ({e})"))?,
            Ok(Pipe::Output(output)) => answer = output?,
            Ok(Pipe::Log(log)) => {
                if log? > MAX_LOG {
                    return Err(format!("{label} CLI diagnostic limit exceeded").into());
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err("AI process pipe failed".into());
            }
        }
        received += 1;
    }
    let output =
        String::from_utf8(answer).map_err(|_| format!("{label} CLI returned non-UTF-8 text"))?;
    if output.trim().is_empty() {
        return Err(format!("{label} CLI returned no answer").into());
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn pipe_pressure_cancellation_and_timeout() {
        // Reuse this test executable as an offline child. Write more than
        // a pipe buffer on stderr *before* trying to read the large prompt.
        const CHILD: &str = "RENGINE_TEST_PIPE_HELPER";
        if env::var_os(CHILD).is_some() {
            io::stderr().write_all(&vec![b'!'; 256 * 1024]).unwrap();
            let mut input = String::new();
            io::stdin().read_to_string(&mut input).unwrap();
            assert_eq!(input, "x".repeat(256 * 1024));
            println!("finished reading request");
            return;
        }
        let cli = || {
            let mut c = Command::new(env::current_exe().unwrap());
            c.args(["--nocapture", "pipe_pressure_cancellation_and_timeout"])
                .env(CHILD, "1");
            c
        };
        let prompt = "x".repeat(256 * 1024);
        let output = execute(
            cli(),
            Provider::Codex,
            &prompt,
            &|| false,
            Duration::from_secs(30),
        )
        .unwrap();
        assert!(output.contains("finished reading request"));
        assert!(!output.contains("!!!!!!!!!!"));
        let requested = Cell::new(false);
        let err = execute(
            cli(),
            Provider::Claude,
            &prompt,
            &|| requested.replace(true),
            TIMEOUT,
        )
        .unwrap_err();
        assert!(err.to_string().contains("cancelled"));
        let err = execute(cli(), Provider::Claude, &prompt, &|| false, Duration::ZERO).unwrap_err();
        assert!(err.to_string().contains("timeout"));
    }

    #[test]
    fn fixed_arguments_keep_prompts_off_the_command_line() {
        let mut scratch = Scratch::new().unwrap();
        let mut claude = Command::new("claude");
        arguments(Provider::Claude, &mut claude, &[], &mut scratch).unwrap();
        let args: Vec<_> = claude.get_args().map(|a| a.to_str().unwrap()).collect();
        assert!(args.windows(2).any(|pair| pair == ["--tools", ""]));
        assert!(args.contains(&"--strict-mcp-config"));
        assert!(
            args.windows(2)
                .any(|pair| pair == ["--output-format", "text"])
        );
        assert!(!args.contains(&"--input-format"));
        assert!(!args.contains(&"--bare"));
        let mut codex = Command::new("codex");
        arguments(Provider::Codex, &mut codex, &[], &mut scratch).unwrap();
        let args: Vec<_> = codex.get_args().map(|a| a.to_str().unwrap()).collect();
        assert!(
            args.windows(2)
                .any(|pair| pair == ["--sandbox", "read-only"])
        );
        assert!(
            args.windows(2)
                .any(|pair| pair == ["--disable", "shell_tool"])
        );
        assert_eq!(args.last(), Some(&"-"));
    }

    #[test]
    fn images_keep_order_bytes_and_mime_types_in_both_transports() {
        let mut source = Scratch::new().unwrap();
        let mut scratch = Scratch::new().unwrap();
        let mut frames = vec![];
        for i in 0..4u8 {
            let ext = if i % 2 == 0 { "png" } else { "jpg" };
            let path = source.0.join(format!("private name {i}.{ext}"));
            source.1.push(path.clone());
            image::RgbImage::from_pixel(8, 8, image::Rgb([i * 60, 127, 30]))
                .save(&path)
                .unwrap();
            frames.push(path);
        }
        let prompt = "첫 장과 마지막 장\n{\"type\":\"result\"}";
        for count in 1..=4 {
            let request = claude_input(prompt, &frames[..count], &|| false).unwrap();
            assert_eq!(request.lines().count(), 1);
            assert!(request.ends_with('\n') && !request.contains("private name"));
            let envelope: Value = serde_json::from_str(&request).unwrap();
            assert_eq!(envelope["type"], "user");
            let content = envelope["message"]["content"].as_array().unwrap();
            assert_eq!(content.len(), count + 1);
            assert_eq!(content[0]["text"], prompt);
            for (i, block) in content[1..].iter().enumerate() {
                assert_eq!(block["type"], "image");
                let src = &block["source"];
                assert_eq!(src["type"], "base64");
                assert_eq!(
                    src["media_type"],
                    if i % 2 == 0 {
                        "image/png"
                    } else {
                        "image/jpeg"
                    }
                );
                let bytes = BASE64_STANDARD
                    .decode(src["data"].as_str().unwrap())
                    .unwrap();
                assert_eq!(bytes, fs::read(&frames[i]).unwrap());
            }
        }
        let mut cmd = Command::new("claude");
        arguments(Provider::Claude, &mut cmd, &frames, &mut scratch).unwrap();
        let args: Vec<_> = cmd.get_args().map(|a| a.to_str().unwrap()).collect();
        for key in ["--input-format", "--output-format"] {
            assert!(args.windows(2).any(|pair| pair == [key, "stream-json"]));
        }
        assert!(args.contains(&"--verbose"));
        assert!(!args.iter().any(|arg| arg.contains("private name")));
        assert!(scratch.1.is_empty());
        let mut cmd = Command::new("codex");
        arguments(Provider::Codex, &mut cmd, &frames, &mut scratch).unwrap();
        let args: Vec<_> = cmd.get_args().map(|a| a.to_str().unwrap()).collect();
        let staged: Vec<_> = args
            .windows(2)
            .filter(|pair| pair[0] == "--image")
            .map(|pair| scratch.0.join(pair[1]))
            .collect();
        assert_eq!(staged.len(), 4);
        for (a, b) in staged.iter().zip(&frames) {
            assert_eq!(fs::read(a).unwrap(), fs::read(b).unwrap());
        }
        fs::write(&frames[2], b"\x89PNG\r\n\x1a\ntruncated").unwrap();
        assert!(claude_input(prompt, &frames, &|| false).is_err());
        assert!(scratch.frame(&frames[2]).is_err());
    }

    #[test]
    fn only_the_claude_terminal_success_event_is_a_reply() {
        let response =
            r#"{"type":"result","subtype":"success","is_error":false,"result":"{\"x\":1}"}"#;
        let prior = r#"{"type":"assistant","message":{"content":[{"text":"intermediate"}]}}"#;
        assert_eq!(
            claude_result(&format!("{prior}\r\n{response}\r\n")).unwrap(),
            r#"{"x":1}"#
        );
        for invalid in [
            prior.to_string(),
            String::new(),
            "plain answer".to_string(),
            format!("{response}\n{response}"),
            response.replace("success", "error_max_turns"),
            response.replace("false", "true"),
            response.replace("result\":\"", "other\":\""),
        ] {
            assert!(claude_result(&invalid).is_err(), "{invalid}");
        }
    }

    #[test]
    fn bounds_cancel_and_invalid_images_fail_before_execution() {
        assert!(bounded(&b"abcd"[..], 3, "test").is_err());
        assert_eq!(bounded(&b"abc"[..], 3, "test").unwrap(), b"abc");
        assert!(
            Provider::Codex
                .ask("x", &[], &|| true)
                .unwrap_err()
                .to_string()
                .contains("cancelled")
        );
        assert!(
            Provider::Claude
                .ask("x", &vec![PathBuf::from("x.png"); 5], &|| false)
                .unwrap_err()
                .to_string()
                .contains("four")
        );
        assert!(
            Provider::Codex
                .ask(&"x".repeat(MAX_TEXT + 1), &[], &|| false)
                .is_err()
        );
    }
}
