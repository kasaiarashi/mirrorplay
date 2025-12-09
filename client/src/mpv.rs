use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader as TokioBufReader};
use tokio::net::UnixStream;
use tokio::process::Command as TokioCommand;
use tracing::{error, info, warn};

#[cfg(target_os = "windows")]
use tokio::net::windows::named_pipe::ClientOptions;

/// MPV controller using JSON IPC
pub struct MpvController {
    #[cfg(unix)]
    stream: UnixStream,
    #[cfg(windows)]
    stream: tokio::net::windows::named_pipe::NamedPipeClient,
    request_id: u64,
}

/// MPV IPC command
#[derive(Debug, Serialize)]
struct MpvCommand {
    command: Vec<Value>,
    request_id: u64,
}

/// MPV IPC response
#[derive(Debug, Deserialize)]
struct MpvResponse {
    request_id: u64,
    error: String,
    data: Option<Value>,
}

impl MpvController {
    /// Connect to an existing MPV instance via IPC socket
    #[cfg(unix)]
    pub async fn connect<P: AsRef<Path>>(socket_path: P) -> io::Result<Self> {
        let stream = UnixStream::connect(socket_path).await?;
        info!("Connected to MPV IPC socket");
        Ok(Self {
            stream,
            request_id: 0,
        })
    }

    #[cfg(windows)]
    pub async fn connect<P: AsRef<Path>>(pipe_name: P) -> io::Result<Self> {
        let pipe_path = format!(r"\\.\pipe\{}", pipe_name.as_ref().display());
        let stream = ClientOptions::new().open(&pipe_path)?;
        info!("Connected to MPV IPC pipe: {}", pipe_path);
        Ok(Self {
            stream,
            request_id: 0,
        })
    }

    /// Spawn a new MPV instance with IPC enabled
    pub async fn spawn<P: AsRef<Path>>(
        socket_path: P,
        video_file: Option<P>,
    ) -> io::Result<(Self, Child)> {
        let socket_str = socket_path.as_ref().to_string_lossy().to_string();

        // Remove existing socket file
        #[cfg(unix)]
        {
            let _ = std::fs::remove_file(&socket_str);
        }

        // Build MPV command
        let mut cmd = TokioCommand::new("mpv");
        cmd.arg("--input-ipc-server")
            .arg(&socket_str)
            .arg("--idle")
            .arg("--force-window")
            .arg("--keep-open=yes");

        if let Some(video) = video_file {
            cmd.arg(video.as_ref());
        }

        info!("Spawning MPV with IPC socket: {}", socket_str);
        let child = cmd.spawn()?;

        // Wait a bit for MPV to create the socket
        tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;

        // Connect to the socket
        let controller = Self::connect(&socket_str).await?;

        Ok((controller, child))
    }

    /// Send a command to MPV and get the next request ID
    fn next_request_id(&mut self) -> u64 {
        self.request_id += 1;
        self.request_id
    }

    /// Send a command to MPV
    async fn send_command(&mut self, command: Vec<Value>) -> io::Result<()> {
        let cmd = MpvCommand {
            command,
            request_id: self.next_request_id(),
        };

        let json = serde_json::to_string(&cmd)?;
        let message = format!("{}\n", json);

        self.stream.write_all(message.as_bytes()).await?;
        self.stream.flush().await?;

        Ok(())
    }

    /// Play the video
    pub async fn play(&mut self) -> io::Result<()> {
        info!("MPV: Play");
        self.send_command(vec![json!("set"), json!("pause"), json!(false)])
            .await
    }

    /// Pause the video
    pub async fn pause(&mut self) -> io::Result<()> {
        info!("MPV: Pause");
        self.send_command(vec![json!("set"), json!("pause"), json!(true)])
            .await
    }

    /// Seek to a specific position in seconds
    pub async fn seek(&mut self, position: f64) -> io::Result<()> {
        info!("MPV: Seek to {:.2}s", position);
        self.send_command(vec![json!("seek"), json!(position), json!("absolute")])
            .await
    }

    /// Set playback speed/rate
    pub async fn set_speed(&mut self, rate: f64) -> io::Result<()> {
        info!("MPV: Set speed to {}", rate);
        self.send_command(vec![json!("set"), json!("speed"), json!(rate)])
            .await
    }

    /// Get current playback position
    pub async fn get_position(&mut self) -> io::Result<f64> {
        self.send_command(vec![json!("get_property"), json!("time-pos")])
            .await?;
        // Note: In a real implementation, you'd need to read and parse the response
        // This is simplified for the example
        Ok(0.0)
    }

    /// Load a file
    pub async fn load_file<P: AsRef<Path>>(&mut self, path: P) -> io::Result<()> {
        let path_str = path.as_ref().to_string_lossy();
        info!("MPV: Loading file {}", path_str);
        self.send_command(vec![json!("loadfile"), json!(path_str)])
            .await
    }

    /// Stop playback
    pub async fn stop(&mut self) -> io::Result<()> {
        info!("MPV: Stop");
        self.send_command(vec![json!("stop")]).await
    }
}

/// Example MPV JSON IPC commands for reference:
///
/// Play:     {"command": ["set", "pause", false]}
/// Pause:    {"command": ["set", "pause", true]}
/// Seek:     {"command": ["seek", 10.5, "absolute"]}
/// Speed:    {"command": ["set", "speed", 1.5]}
/// Position: {"command": ["get_property", "time-pos"]}
/// Load:     {"command": ["loadfile", "/path/to/video.mp4"]}
