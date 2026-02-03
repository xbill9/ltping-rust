use anyhow::Result;
use axum::{
    extract::State,
    response::{Html, IntoResponse, Json},
    routing::{get, post},
    Router,
};
use byteorder::{BigEndian, ByteOrder};
use clap::Parser;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::io;
use std::mem::MaybeUninit;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Parser, Debug, Clone)]
#[command(author, version, about = "Long-term ping monitor (Web)", long_about = None)]
struct Args {
    /// Hostname or IP address to ping
    #[arg(default_value = "8.8.8.8")]
    target: String,

    /// Time windows (e.g. 10s 30s 60s 5m 1h)
    #[arg(short, long, default_values = &["10s", "30s", "60s"], num_args = 1..)]
    windows: Vec<String>,

    /// Seconds between pings
    #[arg(short, long, default_value_t = 1.0)]
    interval: f64,

    /// Seconds to wait for each reply
    #[arg(short, long, default_value_t = 2.0)]
    timeout: f64,
}

#[derive(Clone, Serialize, Deserialize)]
struct Config {
    target: String,
    interval: f64,
    timeout: f64,
    #[serde(default = "default_true")]
    is_running: bool,
}

fn default_true() -> bool { true }

#[derive(Clone, Serialize)]
struct PingRecord {
    #[serde(skip)]
    timestamp: Instant,
    rtt_ms: Option<f64>,
}

struct StatsWindow {
    duration: Duration,
    records: VecDeque<PingRecord>,
}

impl StatsWindow {
    fn new(duration: Duration) -> Self {
        Self {
            duration,
            records: VecDeque::new(),
        }
    }

    fn append(&mut self, record: PingRecord) {
        self.records.push_back(record);
    }

    fn trim(&mut self, now: Instant) {
        let cutoff = now.checked_sub(self.duration).unwrap_or(now);
        while let Some(front) = self.records.front() {
            if front.timestamp < cutoff {
                self.records.pop_front();
            } else {
                break;
            }
        }
    }

    fn stats(&mut self, now: Instant) -> WindowStats {
        self.trim(now);
        let total = self.records.len();
        let rtts: Vec<f64> = self
            .records
            .iter()
            .filter_map(|r| r.rtt_ms)
            .collect();
        let received = rtts.len();

        if total == 0 {
            return WindowStats::default();
        }

        let loss_pct = 100.0 * (total - received) as f64 / total as f64;

        if received == 0 {
            return WindowStats {
                duration_sec: self.duration.as_secs(),
                total,
                received,
                loss_pct,
                ..Default::default()
            };
        }

        let min_rtt = rtts.iter().cloned().fold(f64::INFINITY, f64::min);
        let max_rtt = rtts.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        let avg_rtt = rtts.iter().sum::<f64>() / received as f64;

        let jitter = if received > 1 {
            let sum_diffs: f64 = rtts.windows(2).map(|w| (w[1] - w[0]).abs()).sum();
            Some(sum_diffs / (received - 1) as f64)
        } else {
            Some(0.0)
        };

        WindowStats {
            duration_sec: self.duration.as_secs(),
            total,
            received,
            loss_pct,
            min_rtt: Some(min_rtt),
            max_rtt: Some(max_rtt),
            avg_rtt: Some(avg_rtt),
            jitter,
        }
    }
}

#[derive(Default, Serialize, Clone)]
struct WindowStats {
    duration_sec: u64,
    total: usize,
    received: usize,
    loss_pct: f64,
    min_rtt: Option<f64>,
    max_rtt: Option<f64>,
    avg_rtt: Option<f64>,
    jitter: Option<f64>,
}

#[derive(Clone)]
struct AppState {
    config: Arc<RwLock<Config>>,
    stats: Arc<RwLock<Vec<WindowStats>>>,
    // We store the windows protected by a lock to update them
    windows: Arc<RwLock<Vec<(Duration, StatsWindow)>>>,
}

fn checksum(data: &[u8]) -> u16 {
    let mut sum = 0u32;
    for i in (0..data.len() - 1).step_by(2) {
        sum += u32::from(data[i]) + (u32::from(data[i + 1]) << 8);
    }
    if data.len() % 2 == 1 {
        sum += u32::from(data[data.len() - 1]);
    }
    while (sum >> 16) != 0 {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    !(sum as u16)
}

fn build_echo_request(seq: u16) -> Vec<u8> {
    let mut packet = vec![0u8; 8 + 16];
    packet[0] = 8; // type: echo request
    packet[1] = 0; // code
    BigEndian::write_u16(&mut packet[4..6], 0); // ident
    BigEndian::write_u16(&mut packet[6..8], seq);
    let chk = checksum(&packet);
    packet[2] = (chk & 0xff) as u8;
    packet[3] = (chk >> 8) as u8;
    packet
}

fn ping_once(target_ip: IpAddr, seq: u16, timeout: Duration) -> Result<Option<Duration>> {
    use socket2::{Domain, Protocol, Socket, Type};
    let socket = match Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::ICMPV4)) {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Cannot open ICMP ping socket: {}", e);
            return Err(e.into());
        }
    };

    socket.set_read_timeout(Some(timeout))?;
    let addr = SocketAddr::new(target_ip, 0);
    let packet = build_echo_request(seq);
    let start = Instant::now();
    socket.send_to(&packet, &addr.into())?;

    let mut buf = [MaybeUninit::<u8>::uninit(); 1024];
    loop {
        let elapsed = start.elapsed();
        if elapsed >= timeout {
            return Ok(None);
        }
        socket.set_read_timeout(Some(timeout - elapsed))?;

        match socket.recv_from(&mut buf) {
            Ok((n, _)) => {
                if n < 8 {
                    continue;
                }
                let initialized_buf =
                    unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, n) };
                let typ = initialized_buf[0];
                let r_seq = BigEndian::read_u16(&initialized_buf[6..8]);
                if typ == 0 && r_seq == seq {
                    return Ok(Some(start.elapsed()));
                }
            }
            Err(e)
                if e.kind() == io::ErrorKind::WouldBlock || e.kind() == io::ErrorKind::TimedOut =>
            {
                return Ok(None);
            }
            Err(e) => return Err(e.into()),
        }
    }
}

fn parse_window_spec(spec: &str) -> Result<Duration> {
    let spec = spec.trim().to_lowercase();
    if spec.ends_with('s') {
        let val = spec[..spec.len() - 1].parse::<u64>()?;
        Ok(Duration::from_secs(val))
    } else if spec.ends_with('m') {
        let val = spec[..spec.len() - 1].parse::<u64>()?;
        Ok(Duration::from_secs(val * 60))
    } else if spec.ends_with('h') {
        let val = spec[..spec.len() - 1].parse::<u64>()?;
        Ok(Duration::from_secs(val * 3600))
    } else {
        let val = spec.parse::<u64>()?;
        Ok(Duration::from_secs(val))
    }
}

async fn index_handler() -> Html<&'static str> {
    Html(include_str!("index.html"))
}

#[derive(Serialize)]
struct StatusResponse {
    config: Config,
    stats: Vec<WindowStats>,
}

async fn status_handler(State(state): State<AppState>) -> Json<StatusResponse> {
    let config = state.config.read().clone();
    let stats = state.stats.read().clone();
    Json(StatusResponse { config, stats })
}

#[derive(Deserialize)]
struct UpdateRequest {
    target: String,
    interval: f64,
    timeout: f64,
    is_running: bool,
}

async fn update_handler(
    State(state): State<AppState>,
    Json(payload): Json<UpdateRequest>,
) -> impl IntoResponse {
    let mut config = state.config.write();
    let target_changed = config.target != payload.target;
    config.target = payload.target;
    config.interval = payload.interval;
    config.timeout = payload.timeout;
    config.is_running = payload.is_running;
    
    // Reset stats if target changed
    if target_changed {
        let mut windows = state.windows.write();
        for (_, w) in windows.iter_mut() {
            w.records.clear();
        }
    }
    
    Json(serde_json::json!({ "status": "updated" }))
}

async fn pinger_task(state: AppState) {
    let mut seq = 0u16;
    
    loop {
        // Read config
        let (target, interval, timeout, is_running) = {
            let cfg = state.config.read();
            (cfg.target.clone(), cfg.interval, cfg.timeout, cfg.is_running)
        };

        if !is_running {
            tokio::time::sleep(Duration::from_millis(500)).await;
            continue;
        }

        let target_ip_res = tokio::task::spawn_blocking(move || {
            dns_lookup::lookup_host(&target)?
                .into_iter()
                .find(|ip| ip.is_ipv4())
                .ok_or_else(|| anyhow::anyhow!("No IPv4"))
        }).await;

        let target_ip = match target_ip_res {
            Ok(Ok(ip)) => ip,
            _ => {
                tracing::warn!("Failed to resolve target, retrying...");
                tokio::time::sleep(Duration::from_secs_f64(interval)).await;
                continue;
            }
        };

        // Ping
        let timeout_dur = Duration::from_secs_f64(timeout);
        let ping_res = tokio::task::spawn_blocking(move || {
            ping_once(target_ip, seq, timeout_dur)
        }).await;

        let rtt = match ping_res {
            Ok(Ok(r)) => r,
            _ => None,
        };

        // Update stats
        let now = Instant::now();
        let record = PingRecord {
            timestamp: now,
            rtt_ms: rtt.map(|d| d.as_secs_f64() * 1000.0),
        };

        {
            let mut windows = state.windows.write();
            let mut stats_out = Vec::new();
            for (_, window) in windows.iter_mut() {
                window.append(record.clone());
                stats_out.push(window.stats(now));
            }
            *state.stats.write() = stats_out;
        }

        seq = seq.wrapping_add(1);
        tokio::time::sleep(Duration::from_secs_f64(interval)).await;
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .json()
        .with_writer(std::io::stderr)
        .init();
    let args = Args::parse();

    let window_durations: Vec<Duration> = args
        .windows
        .iter()
        .map(|w| parse_window_spec(w))
        .collect::<Result<Vec<_>>>()?;
    
    let windows: Vec<(Duration, StatsWindow)> = window_durations
        .into_iter()
        .map(|d| (d, StatsWindow::new(d)))
        .collect();

    let initial_config = Config {
        target: args.target,
        interval: args.interval,
        timeout: args.timeout,
        is_running: true,
    };

    let state = AppState {
        config: Arc::new(RwLock::new(initial_config)),
        stats: Arc::new(RwLock::new(Vec::new())),
        windows: Arc::new(RwLock::new(windows)),
    };

    // Start Pinger
    tokio::spawn(pinger_task(state.clone()));

    // Start Web Server
    let app = Router::new()
        .route("/", get(index_handler))
        .route("/api/stats", get(status_handler))
        .route("/api/update", post(update_handler))
        .with_state(state);

    let port = std::env::var("PORT").unwrap_or_else(|_| "8080".to_string());
    let addr = format!("0.0.0.0:{}", port);
    tracing::info!("Listening on {}", addr);
    
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_window_spec() {
        assert_eq!(parse_window_spec("10s").unwrap(), Duration::from_secs(10));
        assert_eq!(parse_window_spec("5m").unwrap(), Duration::from_secs(300));
        assert_eq!(parse_window_spec("1h").unwrap(), Duration::from_secs(3600));
        assert_eq!(parse_window_spec("120").unwrap(), Duration::from_secs(120));
        assert!(parse_window_spec("invalid").is_err());
    }

    #[test]
    fn test_stats_window() {
        let duration = Duration::from_secs(10);
        let mut window = StatsWindow::new(duration);
        let now = Instant::now();

        // Add some records
        window.append(PingRecord {
            timestamp: now,
            rtt_ms: Some(10.0),
        });
        window.append(PingRecord {
            timestamp: now,
            rtt_ms: Some(20.0),
        });

        let stats = window.stats(now);
        assert_eq!(stats.total, 2);
        assert_eq!(stats.received, 2);
        assert_eq!(stats.avg_rtt, Some(15.0));
        assert_eq!(stats.min_rtt, Some(10.0));
        assert_eq!(stats.max_rtt, Some(20.0));

        // Test jitter (difference between 20 and 10 is 10)
        // With 2 items, jitter is sum of diffs / (n-1) = 10 / 1 = 10
        assert_eq!(stats.jitter, Some(10.0));
    }
}