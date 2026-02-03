# Gemini Workspace for `ltping`

You are a Rust Developer assisting with `ltping`.
You should follow Rust Best Practices.
The recommended language level for Rust is 2021 or newer.

This document provides a developer-focused overview of the `ltping` project.

## Project Overview

`ltping` is a CLI tool designed to monitor network latency and quality over long periods. It uses raw sockets to send ICMP Echo Requests and listens for Echo Replies, calculating statistics like jitter and packet loss over sliding time windows.

### Key Technologies

*   **Language:** [Rust](https://www.rust-lang.org/)
*   **CLI Parsing:** [clap](https://docs.rs/clap)
*   **Terminal UI:** [crossterm](https://docs.rs/crossterm) - used for cursor movement and colorization to create a dashboard effect.
*   **Networking:** [socket2](https://docs.rs/socket2) - used for creating raw ICMP sockets.
*   **Error Handling:** [anyhow](https://docs.rs/anyhow)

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
    sudo ./target/debug/ltping google.com
    ```
    Or configure sysctl:
    ```bash
    sudo sysctl -w net.ipv4.ping_group_range='0 2147483647'
    cargo run -- google.com
    ```

## Development Workflow

### Key Files
*   `src/main.rs`: Contains the entire application logic.
    *   `Args` struct: CLI argument definition.
    *   `StatsWindow`: Logic for maintaining a sliding window of ping records.
    *   `ping_once`: Handles sending one ICMP packet and waiting for a reply using `socket2`.
    *   `main`: The main event loop (send -> record -> render -> sleep).

### Common Tasks

*   **Building:** `cargo build`
*   **Linting:** `cargo clippy`
*   **Formatting:** `cargo fmt`

### Notes for Gemini
*   **Raw Sockets:** The `ping_once` function manually constructs ICMP packets (Type 8) and calculates checksums. When modifying this, ensure the checksum calculation remains correct.
*   **Concurrency:** The app uses `ctrlc` to handle interrupts gracefully (`Arc<AtomicBool>`). The main loop is synchronous but uses non-blocking/timeout-based socket reads.
*   **UI/UX:** The app repaints part of the screen using `crossterm`. It tracks the number of lines printed (`num_lines`) to clear them before the next update. Ensure any new output respects this refresh cycle to avoid visual glitches.