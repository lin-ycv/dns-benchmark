# DNS Benchmark (v0.1.0)

A lightweight, portable Windows utility for finding the fastest and most reliable DNS server for your internet connection. No installation required — just extract and run `dns-benchmark.exe`.

---

## Quick Start

1. Extract the folder anywhere you like (Desktop, Downloads, USB drive, etc.).
2. Double-click **`dns-benchmark.exe`**.
3. *(Optional)* Choose which protocols, IP mode, timeout, and number of rounds to test in the top toolbar.
4. Click **Start Benchmark**.
5. When it finishes, open the **Recommendations** tab to see your best overall DNS and copy its address with one click.

Your current computer's DNS server is automatically detected and tagged with a **SYSTEM** badge so you can compare it directly against popular providers (Cloudflare, Google, Quad9, AdGuard, NextDNS, OpenDNS, Control D, Mullvad, DNS.SB, CleanBrowsing, Gcore, Verisign, HiNet, TWNIC Quad101, and more — 64 endpoints built in, plus 130 popular and diverse test domains).

---

## Top Toolbar Controls

| Control | What It Does |
| --- | --- |
| **Start Benchmark / Stop** | Starts a new benchmark run or cancels one in progress. |
| **Protocols** | Toggle which DNS types to test:<br>• **Standard** — Normal DNS on port 53 (what Windows and routers use by default; automatically handles large replies).<br>• **DoT** — DNS over TLS (port 853), encrypted DNS supported by many routers and Android Private DNS.<br>• **DoH** — DNS over HTTPS (port 443), encrypted DNS supported by Windows 11 and modern browsers.<br>• **DoQ** — DNS over QUIC (port 853), modern low-latency encrypted DNS. |
| **IP Mode** | Choose **IPv4 + IPv6**, **IPv4 only**, or **IPv6 only**. If your network does not have working IPv6, a warning banner will appear. |
| **Timeout (ms)** | How long to wait before giving up on a slow or unresponsive query. Default: **1500 ms** (range: 200–15000 ms). |
| **Rounds** | How many times each test tier is measured per DNS server. More rounds give steadier averages. Default: **5** (range: 1–20). |
| **Dark / Light** | Switches between Light and Dark themes. |
| **Language** | Switches between built-in **English (en-US)** and any additional language files in the `locales/` folder (such as `zh-TW.json`). |

---

## How to Read the Results

### 1. Results & Chart Tab

- **Horizontal Bar Chart:** Each DNS server shows three color-coded average latency bars (shorter is faster):
  - **Blue — Cached:** Popular websites the DNS server already remembers.
  - **Green — Uncached:** Less common websites the DNS server has to look up fresh.
  - **Amber — Dotcom / TLD:** Nonexistent `.com` lookups (also checks for fake/hijacked replies).
  - **Thin horizontal line (whisker):** The **Min–Max** latency range across rounds. A shorter line means more consistent speeds.
- **Click to Copy:** Left-click any row in the bar chart to copy that DNS server's address (`1.1.1.1`, hostname, or `https://...` URL) straight to your clipboard.
- **Hover Tooltip:** Hover over any bar row to see exact success counts (e.g., `14/15 queries OK`), per-tier counts, connection handshake time (for encrypted DNS), jitter, loss, CDN latency, QPS, and the last error message if any query failed.
- **Sort by:** Sort the chart and table by **Overall Avg**, **Cached Avg**, **Uncached Avg**, **Dotcom Avg**, **Lowest Jitter**, or **Success Rate**.

#### Status Labels

- **Latency number (normal):** All queries succeeded.
- **DEGRADED (amber, e.g. `18.4 ms (7%)`):** Some queries succeeded and some timed out. Averages are still shown, but check the hover tooltip to see how many failed.
- **TIMEOUT (amber):** All queries ran out of time before getting a reply.
- **UNREACHABLE (red):** Could not connect to the server at all (blocked, offline, or no route).
- **PROTO ERR (purple):** Connected, but the server returned an unexpected HTTP, TLS, or DNS error. Hover over the entry to see the exact reason.

#### Table Columns

| Column | Meaning |
| --- | --- |
| **Resolver** | Server name with its address/URL shown underneath. |
| **Proto** | `DNS` (Standard), `DoT`, `DoH`, or `DoQ`. |
| **Cached / Uncached / Dotcom** | Average response time (ms) for each test tier. Lower is faster. |
| **Overall Avg** | Combined average response time (ms) across all measured queries. |
| **Min / Max** | Fastest and slowest single query measured (ms). |
| **Jitter** | How much response times bounce around (ms). Lower is steadier. |
| **Loss %** | Percentage of timed-out or failed queries. Lower is better (0% is ideal). |
| **CDN RTT** | Time (ms) to connect to websites hosted on major CDNs using the IP returned by this DNS. Lower means better regional routing. |
| **QPS** | Quick 12-query burst speed estimate (Queries Per Second). Higher means more headroom. |
| **DNSSEC** | **PASS** if the server properly rejects broken DNSSEC signatures (with validation lookup time shown), **FAIL** if it accepts them. |
| **Hijack** | **CLEAN** if nonexistent domains properly fail, **HIJACK** if the server returns fake redirect pages instead. |

---

### 2. Recommendations Tab

- **Recommended Everyday DNS (highlighted blue-bordered card):** The single best overall choice based on speed and reliability across all tests. Use the **Copy** button next to **Set DNS to:** to copy the address for your Windows or router settings. Below it, you'll see how much faster it is than your current **System DNS**. *(If your PC points to a local router IP like `192.168.1.1`, your router forwards DNS requests to its upstream DNS — changing DNS on your router applies it to your whole network.)*
- **Best by Use Case:**
  - **Everyday Browsing (Cached):** Best when you mostly revisit popular sites.
  - **New & Diverse Sites (Uncached):** Best when clicking lots of new links or unfamiliar sites.
  - **Gaming & Low Jitter:** Most consistent response times with minimal spikes and high reliability.
  - **Encrypted & Verified:** Fastest encrypted DNS (DoH/DoT/DoQ) that passes DNSSEC and hijack checks.
  - **Best IPv6 Resolver:** Fastest reachable IPv6 server (shown when IPv6 results are available).
- **Supporting Metrics (Informational):** Extra highlights for best **CDN Accuracy**, highest **Burst Throughput (QPS)**, and fastest **DNSSEC Validation**. These provide extra context without overriding latency rankings.
- **Export:** Save a readable summary with **Export Report (.md)** or spreadsheet data with **Export Results (.csv)**.

---

### 3. DNS Servers Tab

- Check or uncheck servers to include/skip them in benchmarks, or filter by name/IP or **IPv4 / IPv6**.
- **Refresh System DNS:** Re-detects your active Windows DNS servers.
- **Add Server:** Add a custom Standard (`DNS`), `DoT`, `DoH`, or `DoQ` server.
- **Import List:** Paste or open a file containing plain IPs (one per line), CSV, `https://` DoH URLs, `tls://` DoT addresses, `quic://` DoQ addresses, or an exported JSON list. Duplicates are merged automatically.
- **Remove Dead / Slow:** Clean out unreachable/timeout servers, protocol/HTTP/TLS errors, or servers slower than a latency threshold (with an option to always keep your System DNS).
- **Export List / Reset Defaults:** Save your curated list as JSON or restore the built-in defaults.

---

### 4. Domains Tab

- View, enable/disable, or remove websites used in the Cached and Uncached tests.
- Add your own favorite websites (single domain or comma-separated list) or import a text/CSV file to personalize the benchmark.

---

## Portable Settings & Languages

- **Settings file:** Customizations (theme, language, timeout, rounds, server list, and domains) are saved locally to **`dns-bench.json`** in the same folder as `dns-benchmark.exe`. If that folder is read-only, settings are saved to `%APPDATA%\DNS-Benchmark\dns-bench.json` instead.
- **Languages:** English (`en-US`) is built directly into `dns-benchmark.exe`. Additional languages live as `.json` files in the optional **`locales/`** folder next to the executable (for example, `locales/zh-TW.json` for Traditional Chinese).
  - If you delete the `locales/` folder, the app simply runs in English and will **not** recreate the folder.
  - To add or customize a translation, place a `<lang>.json` file inside `locales/` (missing entries automatically fall back to English).
