# TLS/WSS Configuration for MirrorPlay

This guide explains how to set up TLS (WebSocket Secure) for production deployment.

## Why TLS?

- **Security**: Encrypts all communication between clients and server
- **Required for web clients**: Browsers require WSS for WebSocket connections
- **Best practice**: Should always use in production

## Option 1: Self-Signed Certificate (Testing Only)

For local testing or development environments.

### Generate Certificate

```bash
cd server

# Generate self-signed certificate (valid for 365 days)
openssl req -x509 \
  -newkey rsa:4096 \
  -keyout key.pem \
  -out cert.pem \
  -days 365 \
  -nodes \
  -subj "/CN=localhost"
```

This creates:
- `key.pem`: Private key
- `cert.pem`: Public certificate

### Server Code Modifications

Update `server/src/main.rs` to use TLS:

```rust
use tokio_rustls::rustls::{self, Certificate, PrivateKey};
use tokio_rustls::TlsAcceptor;
use std::fs::File;
use std::io::BufReader;

// Load certificates
fn load_certs(path: &str) -> Result<Vec<Certificate>, Box<dyn std::error::Error>> {
    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let certs = rustls_pemfile::certs(&mut reader)?
        .into_iter()
        .map(Certificate)
        .collect();
    Ok(certs)
}

// Load private key
fn load_key(path: &str) -> Result<PrivateKey, Box<dyn std::error::Error>> {
    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let keys = rustls_pemfile::pkcs8_private_keys(&mut reader)?;
    Ok(PrivateKey(keys[0].clone()))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // ... existing setup ...

    // Load TLS certificates
    let certs = load_certs("cert.pem")?;
    let key = load_key("key.pem")?;

    // Create TLS config
    let tls_config = rustls::ServerConfig::builder()
        .with_safe_defaults()
        .with_no_client_auth()
        .with_single_cert(certs, key)?;

    let tls_acceptor = TlsAcceptor::from(Arc::new(tls_config));

    // ... rest of server setup ...
}
```

**Note**: This requires adding to `server/Cargo.toml`:
```toml
tokio-rustls = "0.24"
rustls-pemfile = "1.0"
```

### Client Connection

```bash
# Connect with self-signed cert (disable verification for testing)
cargo run --release -- \
  --server wss://localhost:8080/ws \
  --room myroom \
  --file video.mp4 \
  --admin
```

**Warning**: Self-signed certificates will show security warnings. Only use for testing!

## Option 2: Let's Encrypt (Production)

Free, automated TLS certificates for production.

### Prerequisites

- Domain name pointing to your server
- Server accessible on port 80 and 443
- Root/sudo access on server

### Install Certbot

**Ubuntu/Debian**:
```bash
sudo apt update
sudo apt install certbot
```

**CentOS/RHEL**:
```bash
sudo yum install certbot
```

**macOS**:
```bash
brew install certbot
```

### Obtain Certificate

```bash
# Replace with your domain
sudo certbot certonly --standalone -d your-domain.com
```

Certificates will be saved to:
- Certificate: `/etc/letsencrypt/live/your-domain.com/fullchain.pem`
- Private key: `/etc/letsencrypt/live/your-domain.com/privkey.pem`

### Auto-Renewal

Let's Encrypt certificates expire after 90 days. Set up auto-renewal:

```bash
# Test renewal
sudo certbot renew --dry-run

# Add to crontab
sudo crontab -e

# Add this line (check daily, renew if needed)
0 0 * * * certbot renew --quiet && systemctl restart mirrorplay-server
```

### Server Configuration

Update `server/src/main.rs` to use Let's Encrypt certificates:

```rust
// Load certificates
let certs = load_certs("/etc/letsencrypt/live/your-domain.com/fullchain.pem")?;
let key = load_key("/etc/letsencrypt/live/your-domain.com/privkey.pem")?;
```

### Client Connection

```bash
cargo run --release -- \
  --server wss://your-domain.com/ws \
  --room myroom \
  --file video.mp4
```

## Option 3: Reverse Proxy (Recommended)

Use nginx or Caddy as reverse proxy for TLS termination.

### Nginx Setup

**Install nginx**:
```bash
sudo apt install nginx certbot python3-certbot-nginx
```

**Configure nginx** (`/etc/nginx/sites-available/mirrorplay`):
```nginx
upstream mirrorplay {
    server 127.0.0.1:8080;
}

server {
    listen 80;
    server_name your-domain.com;

    # Redirect HTTP to HTTPS
    return 301 https://$server_name$request_uri;
}

server {
    listen 443 ssl http2;
    server_name your-domain.com;

    # SSL configuration (certbot will add these)
    ssl_certificate /etc/letsencrypt/live/your-domain.com/fullchain.pem;
    ssl_certificate_key /etc/letsencrypt/live/your-domain.com/privkey.pem;

    # WebSocket proxy
    location /ws {
        proxy_pass http://mirrorplay;
        proxy_http_version 1.1;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection "upgrade";
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;

        # Timeouts
        proxy_connect_timeout 7d;
        proxy_send_timeout 7d;
        proxy_read_timeout 7d;
    }
}
```

**Enable and obtain certificate**:
```bash
sudo ln -s /etc/nginx/sites-available/mirrorplay /etc/nginx/sites-enabled/
sudo certbot --nginx -d your-domain.com
sudo systemctl restart nginx
```

**Server runs without TLS** (nginx handles it):
```bash
cd server
cargo run --release  # Still listens on localhost:8080
```

**Clients connect via HTTPS**:
```bash
cargo run --release -- \
  --server wss://your-domain.com/ws \
  ...
```

### Caddy Setup (Easier)

Caddy automatically obtains and renews Let's Encrypt certificates!

**Install Caddy**:
```bash
# Ubuntu/Debian
sudo apt install -y debian-keyring debian-archive-keyring apt-transport-https
curl -1sLf 'https://dl.cloudsmith.io/public/caddy/stable/gpg.key' | sudo gpg --dearmor -o /usr/share/keyrings/caddy-stable-archive-keyring.gpg
curl -1sLf 'https://dl.cloudsmith.io/public/caddy/stable/debian.deb.txt' | sudo tee /etc/apt/sources.list.d/caddy-stable.list
sudo apt update
sudo apt install caddy
```

**Configure Caddy** (`/etc/caddy/Caddyfile`):
```caddy
your-domain.com {
    reverse_proxy /ws localhost:8080 {
        # WebSocket configuration
        transport http {
            versions h2c 1.1
        }
    }
}
```

**Restart Caddy**:
```bash
sudo systemctl restart caddy
```

That's it! Caddy automatically gets certificates and renews them.

## Testing TLS

### Verify Certificate

```bash
# Check certificate details
openssl s_client -connect your-domain.com:443 -servername your-domain.com

# Should show certificate chain and validation
```

### Test WebSocket Connection

```bash
# Install websocat
cargo install websocat

# Test WSS connection
websocat wss://your-domain.com/ws
```

### Client Test

```bash
RUST_LOG=debug cargo run --release -- \
  --server wss://your-domain.com/ws \
  --room test \
  --file video.mp4
```

Check logs for successful TLS handshake.

## Security Best Practices

1. **Use TLS in production**: Never use `ws://` in production

2. **Keep certificates updated**: Set up auto-renewal

3. **Use strong ciphers**: Let certbot/Caddy handle this

4. **Firewall rules**:
   ```bash
   sudo ufw allow 80/tcp
   sudo ufw allow 443/tcp
   sudo ufw enable
   ```

5. **Close unnecessary ports**:
   ```bash
   # Only expose through reverse proxy
   # Server listens on 127.0.0.1:8080 (localhost only)
   ```

6. **Monitor logs**:
   ```bash
   sudo tail -f /var/log/nginx/error.log
   sudo journalctl -u mirrorplay-server -f
   ```

## Troubleshooting

### "Certificate verify failed"

**Cause**: Self-signed cert or invalid cert chain

**Solutions**:
- Use Let's Encrypt or valid CA
- For testing, client may need to disable verification (not recommended)

### "Connection refused" on 443

**Check**:
```bash
# Is nginx/Caddy running?
sudo systemctl status nginx
sudo systemctl status caddy

# Is port 443 open?
sudo netstat -tulpn | grep 443
```

### "502 Bad Gateway"

**Cause**: Reverse proxy can't reach backend server

**Check**:
```bash
# Is MirrorPlay server running?
ps aux | grep mirrorplay-server

# Can proxy reach it?
curl http://localhost:8080/
```

### Certificate Renewal Fails

**Check**:
```bash
# Test renewal
sudo certbot renew --dry-run

# Check logs
sudo tail /var/log/letsencrypt/letsencrypt.log
```

## Production Deployment Checklist

- [ ] Domain name configured and DNS pointing to server
- [ ] TLS certificate obtained (Let's Encrypt recommended)
- [ ] Reverse proxy configured (nginx or Caddy)
- [ ] Auto-renewal set up
- [ ] Firewall rules configured
- [ ] Server listens on localhost only (not 0.0.0.0)
- [ ] Clients connect via `wss://`
- [ ] Test connection from external network
- [ ] Monitor certificate expiry
- [ ] Logs configured and monitored

## Cost Summary

| Component | Cost |
|-----------|------|
| Let's Encrypt certificate | **Free** |
| Certbot (renewal tool) | **Free** |
| nginx/Caddy reverse proxy | **Free** |
| VPS hosting | $5-20/month |

**Total**: $5-20/month (VPS only)
