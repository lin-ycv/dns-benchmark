use crate::dns::wire::{self, DnsResponse};
use crate::models::{DnsServer, Protocol};
use bytes::Bytes;
use rustls::pki_types::ServerName;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpStream, UdpSocket};
use tokio::time::timeout;
use tokio_rustls::client::TlsStream;
use tokio_rustls::TlsConnector;

pub fn build_tls_config() -> Arc<rustls::ClientConfig> {
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut root_store = rustls::RootCertStore::empty();
    let native = rustls_native_certs::load_native_certs();
    for cert in native.certs {
        let _ = root_store.add(cert);
    }
    let cfg = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("default TLS versions")
        .with_root_certificates(root_store)
        .with_no_client_auth();
    Arc::new(cfg)
}

pub fn build_doh_tls_config(base: &rustls::ClientConfig) -> Arc<rustls::ClientConfig> {
    let mut cfg = base.clone();
    cfg.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Arc::new(cfg)
}

pub fn build_doq_client_config(base: &rustls::ClientConfig) -> Result<quinn::ClientConfig, String> {
    let mut cfg = base.clone();
    cfg.alpn_protocols = vec![b"doq".to_vec()];
    let quic_crypto = quinn::crypto::rustls::QuicClientConfig::try_from(cfg)
        .map_err(|e| format!("DoQ TLS config error: {}", e))?;
    Ok(quinn::ClientConfig::new(Arc::new(quic_crypto)))
}

#[derive(Debug, Clone)]
pub struct QueryOutcome {
    pub rtt_ms: f64,
    pub response: DnsResponse,
}

/// Persistent transport session for one DNS server.
/// UDP opens an ephemeral socket per query; TCP/DoT/DoH (HTTP/2 or HTTP/1.1)/DoQ reuse a warm connection.
pub struct DnsSession {
    server: DnsServer,
    tls_config: Arc<rustls::ClientConfig>,
    doh_tls_config: Arc<rustls::ClientConfig>,
    doq_config: Option<quinn::ClientConfig>,
    timeout_dur: Duration,
    tcp_stream: Option<TcpStream>,
    tls_stream: Option<TlsStream<TcpStream>>,
    h2_sender: Option<h2::client::SendRequest<Bytes>>,
    doq_endpoint: Option<quinn::Endpoint>,
    doq_conn: Option<quinn::Connection>,
    pub handshake_ms: Option<f64>,
}

impl DnsSession {
    pub fn new(
        server: DnsServer,
        tls_config: Arc<rustls::ClientConfig>,
        doh_tls_config: Arc<rustls::ClientConfig>,
        doq_config: Option<quinn::ClientConfig>,
        timeout_dur: Duration,
    ) -> Self {
        Self {
            server,
            tls_config,
            doh_tls_config,
            doq_config,
            timeout_dur,
            tcp_stream: None,
            tls_stream: None,
            h2_sender: None,
            doq_endpoint: None,
            doq_conn: None,
            handshake_ms: None,
        }
    }

    /// Pre-warm persistent connection (for TCP/DoT/DoH/DoQ) and record `handshake_ms`.
    pub async fn connect_if_needed(&mut self) -> Result<(), String> {
        match self.server.protocol {
            Protocol::Udp => Ok(()),
            Protocol::Tcp => {
                if self.tcp_stream.is_none() {
                    let start = Instant::now();
                    let addr = SocketAddr::new(self.server.ip, self.server.port);
                    let stream = timeout(self.timeout_dur, TcpStream::connect(addr))
                        .await
                        .map_err(|_| "TCP connect timeout".to_string())?
                        .map_err(|e| format!("TCP connect: {}", e))?;
                    let _ = stream.set_nodelay(true);
                    self.handshake_ms
                        .get_or_insert_with(|| start.elapsed().as_secs_f64() * 1000.0);
                    self.tcp_stream = Some(stream);
                }
                Ok(())
            }
            Protocol::Dot => {
                if self.tls_stream.is_none() {
                    let start = Instant::now();
                    let addr = SocketAddr::new(self.server.ip, self.server.port);
                    let tcp = timeout(self.timeout_dur, TcpStream::connect(addr))
                        .await
                        .map_err(|_| "TLS TCP connect timeout".to_string())?
                        .map_err(|e| format!("TLS TCP connect: {}", e))?;
                    let _ = tcp.set_nodelay(true);
                    let server_name = self.server_name()?;
                    let connector = TlsConnector::from(Arc::clone(&self.tls_config));
                    let tls = timeout(self.timeout_dur, connector.connect(server_name, tcp))
                        .await
                        .map_err(|_| "TLS handshake timeout".to_string())?
                        .map_err(|e| format!("TLS handshake: {}", e))?;
                    self.handshake_ms
                        .get_or_insert_with(|| start.elapsed().as_secs_f64() * 1000.0);
                    self.tls_stream = Some(tls);
                }
                Ok(())
            }
            Protocol::Doh => {
                if self.h2_sender.is_none() && self.tls_stream.is_none() {
                    let start = Instant::now();
                    let addr = SocketAddr::new(self.server.ip, self.server.port);
                    let tcp = timeout(self.timeout_dur, TcpStream::connect(addr))
                        .await
                        .map_err(|_| "DoH TCP connect timeout".to_string())?
                        .map_err(|e| format!("DoH TCP connect: {}", e))?;
                    let _ = tcp.set_nodelay(true);
                    let server_name = self.server_name()?;
                    let connector = TlsConnector::from(Arc::clone(&self.doh_tls_config));
                    let tls = timeout(self.timeout_dur, connector.connect(server_name, tcp))
                        .await
                        .map_err(|_| "DoH TLS handshake timeout".to_string())?
                        .map_err(|e| format!("DoH TLS handshake: {}", e))?;

                    let negotiated_h2 = tls.get_ref().1.alpn_protocol() == Some(b"h2");
                    if negotiated_h2 {
                        let (send_req, connection) = timeout(self.timeout_dur, h2::client::handshake(tls))
                            .await
                            .map_err(|_| "DoH HTTP/2 handshake timeout".to_string())?
                            .map_err(|e| format!("DoH HTTP/2 handshake: {}", e))?;
                        tokio::spawn(async move {
                            let _ = connection.await;
                        });
                        self.h2_sender = Some(send_req);
                    } else {
                        self.tls_stream = Some(tls);
                    }
                    self.handshake_ms
                        .get_or_insert_with(|| start.elapsed().as_secs_f64() * 1000.0);
                }
                Ok(())
            }
            Protocol::Doq => {
                if self.doq_conn.is_none() {
                    let start = Instant::now();
                    let client_cfg = self
                        .doq_config
                        .clone()
                        .ok_or_else(|| "DoQ config unavailable".to_string())?;
                    let bind_addr: SocketAddr = if self.server.ip.is_ipv6() {
                        "[::]:0".parse().unwrap()
                    } else {
                        "0.0.0.0:0".parse().unwrap()
                    };
                    let mut endpoint = quinn::Endpoint::client(bind_addr)
                        .map_err(|e| format!("DoQ bind: {}", e))?;
                    endpoint.set_default_client_config(client_cfg);
                    let addr = SocketAddr::new(self.server.ip, self.server.port);
                    let sni = self
                        .server
                        .hostname
                        .clone()
                        .unwrap_or_else(|| self.server.ip.to_string());
                    let connecting = endpoint
                        .connect(addr, &sni)
                        .map_err(|e| format!("DoQ connect init: {}", e))?;
                    let conn = timeout(self.timeout_dur, connecting)
                        .await
                        .map_err(|_| "DoQ handshake timeout".to_string())?
                        .map_err(|e| format!("DoQ handshake: {}", e))?;
                    self.handshake_ms
                        .get_or_insert_with(|| start.elapsed().as_secs_f64() * 1000.0);
                    self.doq_endpoint = Some(endpoint);
                    self.doq_conn = Some(conn);
                }
                Ok(())
            }
        }
    }

    fn server_name(&self) -> Result<ServerName<'static>, String> {
        let host = self
            .server
            .hostname
            .clone()
            .unwrap_or_else(|| self.server.ip.to_string());
        ServerName::try_from(host).map_err(|_| "invalid TLS server name".to_string())
    }

    fn reset_conn(&mut self) {
        self.tcp_stream = None;
        self.tls_stream = None;
        self.h2_sender = None;
        if let Some(conn) = self.doq_conn.take() {
            conn.close(0u32.into(), b"reset");
        }
        self.doq_endpoint = None;
    }

    pub async fn query(
        &mut self,
        domain: &str,
        qtype: u16,
        dnssec: bool,
    ) -> Result<QueryOutcome, String> {
        match self.server.protocol {
            Protocol::Udp => {
                let res = udp_query(
                    self.server.ip,
                    self.server.port,
                    domain,
                    qtype,
                    dnssec,
                    self.timeout_dur,
                )
                .await?;
                // Match real OS/router behavior: auto-fallback to TCP:53 if UDP response is truncated (TC=1)
                if res.response.truncated {
                    let txid = fastrand::u16(..);
                    let pkt = wire::build_query(domain, qtype, txid, dnssec)?;
                    let addr = SocketAddr::new(self.server.ip, self.server.port);
                    if let Ok(Ok(mut tcp)) =
                        timeout(self.timeout_dur, TcpStream::connect(addr)).await
                    {
                        let _ = tcp.set_nodelay(true);
                        if let Ok(Ok(tcp_res)) = timeout(
                            self.timeout_dur,
                            length_prefixed_exchange(&mut tcp, &pkt, txid),
                        )
                        .await
                        {
                            return Ok(QueryOutcome {
                                rtt_ms: res.rtt_ms + tcp_res.rtt_ms,
                                response: tcp_res.response,
                            });
                        }
                    }
                }
                Ok(res)
            }
            Protocol::Tcp => {
                self.connect_if_needed().await?;
                match self.tcp_once(domain, qtype, dnssec).await {
                    Ok(res) => Ok(res),
                    Err(_) => {
                        self.reset_conn();
                        self.connect_if_needed().await?;
                        self.tcp_once(domain, qtype, dnssec).await
                    }
                }
            }
            Protocol::Dot => {
                self.connect_if_needed().await?;
                match self.dot_once(domain, qtype, dnssec).await {
                    Ok(res) => Ok(res),
                    Err(_) => {
                        self.reset_conn();
                        self.connect_if_needed().await?;
                        self.dot_once(domain, qtype, dnssec).await
                    }
                }
            }
            Protocol::Doh => {
                self.connect_if_needed().await?;
                match self.doh_once(domain, qtype, dnssec).await {
                    Ok(res) => Ok(res),
                    Err(_) => {
                        self.reset_conn();
                        self.connect_if_needed().await?;
                        self.doh_once(domain, qtype, dnssec).await
                    }
                }
            }
            Protocol::Doq => {
                self.connect_if_needed().await?;
                match self.doq_once(domain, qtype, dnssec).await {
                    Ok(res) => Ok(res),
                    Err(_) => {
                        self.reset_conn();
                        self.connect_if_needed().await?;
                        self.doq_once(domain, qtype, dnssec).await
                    }
                }
            }
        }
    }

    async fn tcp_once(
        &mut self,
        domain: &str,
        qtype: u16,
        dnssec: bool,
    ) -> Result<QueryOutcome, String> {
        let txid = fastrand::u16(..);
        let pkt = wire::build_query(domain, qtype, txid, dnssec)?;
        let stream = self.tcp_stream.as_mut().ok_or("TCP not connected")?;
        let t = self.timeout_dur;
        timeout(t, length_prefixed_exchange(stream, &pkt, txid))
            .await
            .map_err(|_| "TCP query timeout".to_string())?
    }

    async fn dot_once(
        &mut self,
        domain: &str,
        qtype: u16,
        dnssec: bool,
    ) -> Result<QueryOutcome, String> {
        let txid = fastrand::u16(..);
        let pkt = wire::build_query(domain, qtype, txid, dnssec)?;
        let stream = self.tls_stream.as_mut().ok_or("DoT not connected")?;
        let t = self.timeout_dur;
        timeout(t, length_prefixed_exchange(stream, &pkt, txid))
            .await
            .map_err(|_| "DoT query timeout".to_string())?
    }

    async fn doh_once(
        &mut self,
        domain: &str,
        qtype: u16,
        dnssec: bool,
    ) -> Result<QueryOutcome, String> {
        let txid = fastrand::u16(..);
        let pkt = wire::build_query(domain, qtype, txid, dnssec)?;
        let host = self
            .server
            .hostname
            .clone()
            .unwrap_or_else(|| self.server.ip.to_string());
        let path = self
            .server
            .doh_path
            .clone()
            .unwrap_or_else(|| "/dns-query".to_string());
        let t = self.timeout_dur;

        if let Some(sender) = &self.h2_sender {
            let sender = sender.clone();
            timeout(t, doh_h2_exchange(sender, &host, &path, pkt, txid))
                .await
                .map_err(|_| "DoH query timeout".to_string())?
        } else {
            let stream = self.tls_stream.as_mut().ok_or("DoH not connected")?;
            timeout(t, doh_http11_exchange(stream, &host, &path, &pkt, txid))
                .await
                .map_err(|_| "DoH query timeout".to_string())?
        }
    }

    async fn doq_once(
        &mut self,
        domain: &str,
        qtype: u16,
        dnssec: bool,
    ) -> Result<QueryOutcome, String> {
        // RFC 9250 §4.2.1 requires Message ID = 0 for DoQ
        let pkt = wire::build_query(domain, qtype, 0, dnssec)?;
        let conn = self.doq_conn.as_ref().ok_or("DoQ not connected")?;
        let t = self.timeout_dur;
        timeout(t, doq_stream_exchange(conn, &pkt))
            .await
            .map_err(|_| "DoQ query timeout".to_string())?
    }

    pub fn close(mut self) {
        self.reset_conn();
    }

    /// Borrowed reference to active DoQ connection for concurrent burst QPS tests.
    pub fn doq_connection(&self) -> Option<quinn::Connection> {
        self.doq_conn.clone()
    }

    /// Borrowed handle to active HTTP/2 DoH sender for concurrent burst QPS tests.
    pub fn h2_sender(&self) -> Option<h2::client::SendRequest<Bytes>> {
        self.h2_sender.clone()
    }
}

pub async fn doh_h2_exchange(
    sender: h2::client::SendRequest<Bytes>,
    host: &str,
    path: &str,
    pkt: Vec<u8>,
    txid: u16,
) -> Result<QueryOutcome, String> {
    let mut ready = sender
        .ready()
        .await
        .map_err(|e| format!("DoH HTTP/2 ready: {}", e))?;

    let uri = format!("https://{}{}", host, path);
    let req = http::Request::builder()
        .method(http::Method::POST)
        .uri(uri)
        .header("content-type", "application/dns-message")
        .header("accept", "application/dns-message")
        .header("content-length", pkt.len())
        .header("user-agent", concat!("dns-benchmark/", env!("CARGO_PKG_VERSION")))
        .body(())
        .map_err(|e| format!("DoH HTTP/2 req: {}", e))?;

    let start = Instant::now();
    let (resp_fut, mut send_stream) = ready
        .send_request(req, false)
        .map_err(|e| format!("DoH HTTP/2 send: {}", e))?;
    send_stream
        .send_data(Bytes::from(pkt), true)
        .map_err(|e| format!("DoH HTTP/2 body: {}", e))?;

    let resp = resp_fut
        .await
        .map_err(|e| format!("DoH HTTP/2 resp: {}", e))?;
    let status = resp.status();
    if status != http::StatusCode::OK {
        return Err(format!("DoH HTTP {}", status.as_u16()));
    }

    let mut body = resp.into_body();
    let mut dns_bytes = Vec::with_capacity(512);
    while let Some(chunk) = body.data().await {
        let chunk = chunk.map_err(|e| format!("DoH HTTP/2 read: {}", e))?;
        let len = chunk.len();
        dns_bytes.extend_from_slice(&chunk);
        let _ = body.flow_control().release_capacity(len);
    }

    let rtt_ms = start.elapsed().as_secs_f64() * 1000.0;
    let response = wire::parse_response(&dns_bytes, txid)?;
    Ok(QueryOutcome { rtt_ms, response })
}

pub async fn udp_query(
    ip: IpAddr,
    port: u16,
    domain: &str,
    qtype: u16,
    dnssec: bool,
    timeout_dur: Duration,
) -> Result<QueryOutcome, String> {
    let bind_addr: SocketAddr = if ip.is_ipv6() {
        "[::]:0".parse().unwrap()
    } else {
        "0.0.0.0:0".parse().unwrap()
    };
    let target = SocketAddr::new(ip, port);
    let txid = fastrand::u16(..);
    let pkt = wire::build_query(domain, qtype, txid, dnssec)?;

    let socket = UdpSocket::bind(bind_addr)
        .await
        .map_err(|e| format!("UDP bind: {}", e))?;

    let start = Instant::now();
    timeout(timeout_dur, async {
        socket
            .send_to(&pkt, target)
            .await
            .map_err(|e| format!("UDP send: {}", e))?;
        let mut buf = [0u8; 4096];
        loop {
            let (n, peer) = socket
                .recv_from(&mut buf)
                .await
                .map_err(|e| format!("UDP recv: {}", e))?;
            if peer.ip() != target.ip() {
                continue;
            }
            if let Ok(response) = wire::parse_response(&buf[..n], txid) {
                let rtt_ms = start.elapsed().as_secs_f64() * 1000.0;
                return Ok(QueryOutcome { rtt_ms, response });
            }
        }
    })
    .await
    .map_err(|_| "UDP timeout".to_string())?
}

async fn length_prefixed_exchange<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    pkt: &[u8],
    txid: u16,
) -> Result<QueryOutcome, String> {
    let start = Instant::now();
    let len_prefix = (pkt.len() as u16).to_be_bytes();
    stream
        .write_all(&len_prefix)
        .await
        .map_err(|e| format!("write len: {}", e))?;
    stream
        .write_all(pkt)
        .await
        .map_err(|e| format!("write body: {}", e))?;
    stream.flush().await.map_err(|e| format!("flush: {}", e))?;

    let mut rlen_buf = [0u8; 2];
    stream
        .read_exact(&mut rlen_buf)
        .await
        .map_err(|e| format!("read len: {}", e))?;
    let rlen = u16::from_be_bytes(rlen_buf) as usize;
    let mut rbuf = vec![0u8; rlen];
    stream
        .read_exact(&mut rbuf)
        .await
        .map_err(|e| format!("read body: {}", e))?;
    let rtt_ms = start.elapsed().as_secs_f64() * 1000.0;
    let response = wire::parse_response(&rbuf, txid)?;
    Ok(QueryOutcome { rtt_ms, response })
}

pub async fn doq_stream_exchange(
    conn: &quinn::Connection,
    pkt: &[u8],
) -> Result<QueryOutcome, String> {
    let start = Instant::now();
    let (mut send, mut recv) = conn
        .open_bi()
        .await
        .map_err(|e| format!("DoQ open_bi: {}", e))?;
    let len_prefix = (pkt.len() as u16).to_be_bytes();
    send.write_all(&len_prefix)
        .await
        .map_err(|e| format!("DoQ write len: {}", e))?;
    send.write_all(pkt)
        .await
        .map_err(|e| format!("DoQ write body: {}", e))?;
    send.finish().map_err(|e| format!("DoQ finish: {}", e))?;

    let mut rlen_buf = [0u8; 2];
    recv.read_exact(&mut rlen_buf)
        .await
        .map_err(|e| format!("DoQ read len: {}", e))?;
    let rlen = u16::from_be_bytes(rlen_buf) as usize;
    let mut rbuf = vec![0u8; rlen];
    recv.read_exact(&mut rbuf)
        .await
        .map_err(|e| format!("DoQ read body: {}", e))?;
    let rtt_ms = start.elapsed().as_secs_f64() * 1000.0;
    let response = wire::parse_response(&rbuf, 0)?;
    Ok(QueryOutcome { rtt_ms, response })
}

async fn doh_http11_exchange<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    host: &str,
    path: &str,
    pkt: &[u8],
    txid: u16,
) -> Result<QueryOutcome, String> {
    let req_header = format!(
        "POST {} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/dns-message\r\nAccept: application/dns-message\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n",
        path,
        host,
        pkt.len()
    );
    let start = Instant::now();
    stream
        .write_all(req_header.as_bytes())
        .await
        .map_err(|e| format!("DoH write hdr: {}", e))?;
    stream
        .write_all(pkt)
        .await
        .map_err(|e| format!("DoH write body: {}", e))?;
    stream.flush().await.map_err(|e| format!("DoH flush: {}", e))?;

    let mut buf = Vec::with_capacity(1024);
    let mut tmp = [0u8; 1024];
    let hdr_end = loop {
        if let Some(pos) = find_header_end(&buf) {
            break pos;
        }
        let n = stream
            .read(&mut tmp)
            .await
            .map_err(|e| format!("DoH read hdr: {}", e))?;
        if n == 0 {
            return Err("DoH EOF reading headers".to_string());
        }
        buf.extend_from_slice(&tmp[..n]);
        if buf.len() > 16 * 1024 {
            return Err("DoH header too large".to_string());
        }
    };

    let header_str = String::from_utf8_lossy(&buf[..hdr_end]);
    let status_line = header_str.lines().next().unwrap_or("");
    let status_ok = status_line.contains(" 200 ");
    if !status_ok {
        return Err(format!("DoH HTTP status: {}", status_line.trim()));
    }

    let mut content_length: Option<usize> = None;
    let mut is_chunked = false;
    for line in header_str.lines().skip(1) {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().to_ascii_lowercase();
            if key == "content-length" {
                content_length = val.parse::<usize>().ok();
            } else if key == "transfer-encoding" && val.contains("chunked") {
                is_chunked = true;
            }
        }
    }

    let body_start = hdr_end + 4;
    let mut body_buf = buf[body_start..].to_vec();

    let dns_bytes = if let Some(len) = content_length {
        while body_buf.len() < len {
            let n = stream
                .read(&mut tmp)
                .await
                .map_err(|e| format!("DoH read body: {}", e))?;
            if n == 0 {
                return Err("DoH EOF reading body".to_string());
            }
            body_buf.extend_from_slice(&tmp[..n]);
        }
        body_buf.truncate(len);
        body_buf
    } else if is_chunked {
        read_chunked_body(stream, body_buf).await?
    } else {
        return Err("DoH response missing Content-Length".to_string());
    };

    let rtt_ms = start.elapsed().as_secs_f64() * 1000.0;
    let response = wire::parse_response(&dns_bytes, txid)?;
    Ok(QueryOutcome { rtt_ms, response })
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

async fn read_chunked_body<S: AsyncRead + Unpin>(
    stream: &mut S,
    mut buf: Vec<u8>,
) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut tmp = [0u8; 1024];
    loop {
        let line_end = loop {
            if let Some(p) = buf.windows(2).position(|w| w == b"\r\n") {
                break p;
            }
            let n = stream.read(&mut tmp).await.map_err(|e| e.to_string())?;
            if n == 0 {
                return Err("DoH EOF in chunk size".to_string());
            }
            buf.extend_from_slice(&tmp[..n]);
        };
        let size_str = String::from_utf8_lossy(&buf[..line_end]);
        let size_hex = size_str.split(';').next().unwrap_or("").trim();
        let chunk_size =
            usize::from_str_radix(size_hex, 16).map_err(|_| "DoH bad chunk size".to_string())?;
        buf.drain(..line_end + 2);
        if chunk_size == 0 {
            if buf.len() < 2 {
                let _ = stream.read(&mut tmp).await;
            }
            return Ok(out);
        }
        while buf.len() < chunk_size + 2 {
            let n = stream.read(&mut tmp).await.map_err(|e| e.to_string())?;
            if n == 0 {
                return Err("DoH EOF in chunk data".to_string());
            }
            buf.extend_from_slice(&tmp[..n]);
        }
        out.extend_from_slice(&buf[..chunk_size]);
        buf.drain(..chunk_size + 2);
    }
}

/// Measure TCP:443 connect RTT to a resolved IP for CDN routing accuracy.
pub async fn tcp_connect_rtt_ms(ip: IpAddr, timeout_dur: Duration) -> Option<f64> {
    let addr = SocketAddr::new(ip, 443);
    let start = Instant::now();
    match timeout(timeout_dur, TcpStream::connect(addr)).await {
        Ok(Ok(_stream)) => Some(start.elapsed().as_secs_f64() * 1000.0),
        _ => None,
    }
}
