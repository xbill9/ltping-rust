# Gemini Workspace for `ltping`

You are a Rust Developer assisting with `ltping`.
You should follow Rust Best Practices.
The recommended language level for Rust is 2021 or newer.

This document provides a developer-focused overview of the `ltping` project.

## Project Overview

`ltping` is a web-based tool designed to monitor network latency and quality over long periods. It uses raw sockets to send ICMP Echo Requests and listens for Echo Replies, calculating statistics like jitter and packet loss over sliding time windows. The results are served via a web dashboard.

### Key Technologies

*   **Language:** [Rust](https://www.rust-lang.org/)
*   **Web Server:** [axum](https://docs.rs/axum)
*   **Async Runtime:** [tokio](https://docs.rs/tokio)
*   **CLI Parsing:** [clap](https://docs.rs/clap)
*   **Networking:** [socket2](https://docs.rs/socket2) - used for creating raw ICMP sockets.
*   **Serialization:** [serde](https://docs.rs/serde) & [serde_json](https://docs.rs/serde_json)
*   **Logging:** [tracing](https://docs.rs/tracing)

## Getting Started

### Prerequisites

*   [Rust Toolchain](https://www.rust-lang.org/tools/install)
*   **Root privileges** or configured `net.ipv4.ping_group_range` are required to run the application because it opens raw sockets.

### Initial Setup

1.  **Build:**
    ```bash
    cargo build
    ```

2.  **Run (Testing):**
    Since raw sockets are privileged:
    ```bash
    sudo sysctl -w net.ipv4.ping_group_range='0 2147483647'
    cargo run -- google.com
    ```
    Then visit `http://localhost:8080`.

## Development Workflow

### Key Files
*   `src/main.rs`: Contains the application logic.
    *   `AppState`: Shared state (Config, Stats, Windows) protected by `RwLock`.
    *   `pinger_task`: Background async task that runs the ping loop.
    *   `ping_once`: Handles sending one ICMP packet and waiting for a reply using `socket2` (blocking, runs in `spawn_blocking`).
    *   `index_handler`: Serves the embedded HTML.
    *   `status_handler`: Returns JSON stats for the dashboard.
    *   `update_handler`: Updates configuration dynamically.
*   `src/index.html`: The frontend dashboard (embedded into the binary).

### Common Tasks

*   **Building:** `cargo build`
*   **Linting:** `cargo clippy`
*   **Formatting:** `cargo fmt`

### Notes for Gemini
*   **Concurrency:** The app is now fully async using `tokio`. The ping logic runs in a background task (`pinger_task`) while the web server handles requests.
*   **Shared State:** State is shared via `Arc<RwLock<...>>`. Be careful with lock contention, although current usage is low-frequency.
*   **Raw Sockets:** `ping_once` uses blocking socket operations, so it is wrapped in `tokio::task::spawn_blocking` to avoid blocking the async runtime.
*   **Frontend:** The HTML is embedded via `include_str!`. Any changes to `src/index.html` require a rebuild of the Rust binary to take effect.
