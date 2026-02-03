# ltping - Long-term Ping Monitor (Web)

`ltping` is a Rust-based network monitoring tool that provides a real-time web dashboard for tracking connectivity over extended periods. Unlike standard `ping`, it aggregates statistics over configurable sliding time windows (e.g., last 10 seconds, 1 minute, 1 hour) and exposes them via a modern web interface.

## Features

*   **Web Dashboard:** Real-time visualization of network health at `http://localhost:8080`.
*   **Dynamic Configuration:** Change the target host, ping interval, and timeout directly from the browser without restarting.
*   **Sliding Windows:** Tracks statistics for multiple time intervals simultaneously.
*   **Detailed Metrics:**
    *   Packet Loss %
    *   RTT (Round Trip Time): Min, Max, Average
    *   Jitter estimation
*   **Control:** Pause and resume monitoring with a click.
*   **JSON Logging:** Structured logs for easy parsing and integration.
*   **Raw Sockets:** Uses ICMP echo requests directly (no external `ping` command dependency).

## Prerequisites

*   **Rust Toolchain:** [Install Rust](https://www.rust-lang.org/tools/install)
*   **Linux/Unix:** The application relies on raw sockets.

## Build

```bash
cargo build --release
```

The binary will be available at `target/release/ltping`.

## Usage

### Permissions
Because `ltping` uses raw ICMP sockets, it requires special permissions. You have two options:

1.  **Run as root:**
    ```bash
    sudo ./target/release/ltping
    ```

2.  **Allow unprivileged ping (Recommended):**
    Configure your system to allow your user group to create ICMP sockets.
    ```bash
    sudo sysctl -w net.ipv4.ping_group_range='0 2147483647'
    ```
    *Note: This setting resets on reboot unless added to `/etc/sysctl.conf`.*

### Running the Monitor

Start the application (defaults to `0.0.0.0:8080`):

```bash
cargo run --release -- 8.8.8.8
```

Open your browser and navigate to: **http://localhost:8080**

### CLI Options

You can set the *initial* configuration via CLI arguments:

*   `TARGET`: Initial hostname or IP address to ping (default: 8.8.8.8).
*   `-w`, `--windows <WINDOWS>...`: Time windows to track (e.g., `10s`, `1m`, `1h`).
*   `-i`, `--interval <SECONDS>`: Seconds between pings (default: 1.0).
*   `-t`, `--timeout <SECONDS>`: Seconds to wait for a reply (default: 2.0).

### Environment Variables

*   `PORT`: Port to listen on (default: 8080).

## Development

*   **Build:** `cargo build`
*   **Check:** `cargo check`
*   **Lint:** `cargo clippy`
