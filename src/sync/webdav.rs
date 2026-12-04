use std::{io::Read, sync::Arc, thread, time::Duration};

use base64::{engine::general_purpose::STANDARD, Engine};
use quick_xml::{events::Event, Reader};
use ureq::{Agent, AgentBuilder};

use super::models::{DavEntry, RemoteError, RemoteStore};

pub struct WebDavClient {
    base: String,
    auth: String,
    agent: Agent,
}

impl WebDavClient {
    pub fn new(base_url: &str, username: &str, token: &str) -> Self {
        let base = base_url.trim_end_matches('/').to_string();
        let auth = STANDARD.encode(format!("{username}:{token}"));
        let tls = ureq::native_tls::TlsConnector::new().expect("native TLS");
        let agent = AgentBuilder::new()
            .tls_connector(Arc::new(tls))
            .timeout_connect(Duration::from_secs(30))
            .timeout_read(Duration::from_secs(60))
            .timeout_write(Duration::from_secs(60))
            .build();
        Self { base, auth, agent }
    }

    fn url(&self, path: &str) -> String {
        let clean = path.trim().trim_start_matches('/');
        if clean.is_empty() {
            format!("{}/", self.base)
        } else {
            format!("{}/{}", self.base, encode_path(clean))
        }
    }

    fn send(
        &self,
        method: &str,
        path: &str,
        depth: Option<u32>,
        body: Option<&[u8]>,
        content_type: Option<&str>,
    ) -> Result<ureq::Response, RemoteError> {
        let mut attempt = 0usize;
        let delays = [2u64, 8, 30];
        loop {
            let mut request = self
                .agent
                .request(method, &self.url(path))
                .set("Authorization", &format!("Basic {}", self.auth));
            if let Some(depth) = depth {
                request = request.set("Depth", &depth.to_string());
            }
            if let Some(content_type) = content_type {
                request = request.set("Content-Type", content_type);
            }
            let result = match body {
                Some(bytes) => request.send_bytes(bytes),
                None => request.call(),
            };
            match result {
                Ok(response) => return Ok(response),
                Err(ureq::Error::Status(401, _)) => return Err(RemoteError::Unauthorized),
                Err(ureq::Error::Status(code, _)) if code >= 500 && attempt < delays.len() => {
                    thread::sleep(Duration::from_secs(delays[attempt]));
                    attempt += 1;
                }
                Err(ureq::Error::Status(code, _)) => return Err(RemoteError::Status(code)),
                Err(ureq::Error::Transport(error)) => {
                    if attempt >= delays.len() {
                        return Err(RemoteError::Io(error.to_string()));
                    }
                    thread::sleep(Duration::from_secs(delays[attempt]));
                    attempt += 1;
                }
            }
        }
    }
}

impl RemoteStore for WebDavClient {
    fn propfind(&mut self, path: &str, depth: u32) -> Result<Vec<DavEntry>, RemoteError> {
        let body = r#"<?xml version="1.0" encoding="utf-8"?>
<d:propfind xmlns:d="DAV:">
  <d:prop>
    <d:getetag/>
    <d:getcontentlength/>
    <d:getlastmodified/>
    <d:resourcetype/>
  </d:prop>
</d:propfind>"#;
        let response = self.send(
            "PROPFIND",
            path,
            Some(depth),
            Some(body.as_bytes()),
            Some("application/xml; charset=utf-8"),
        )?;
        let status = response.status();
        if status != 207 && status != 200 {
            return Err(RemoteError::Status(status));
        }
        let text = response.into_string().map_err(|error| RemoteError::Io(error.to_string()))?;
        parse_multistatus(&text)
    }

    fn head(&mut self, path: &str) -> Result<Option<DavEntry>, RemoteError> {
        match self.send("HEAD", path, None, None, None) {
            Ok(response) => Ok(Some(DavEntry {
                href: path.trim_start_matches('/').to_string(),
                etag: response.header("ETag").map(str::to_string),
                size: response
                    .header("Content-Length")
                    .and_then(|value| value.parse().ok()),
                is_directory: false,
                last_modified: response.header("Last-Modified").map(str::to_string),
            })),
            Err(RemoteError::Status(404)) => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn get(&mut self, path: &str) -> Result<Vec<u8>, RemoteError> {
        let response = self.send("GET", path, None, None, None)?;
        let status = response.status();
        if status != 200 {
            return Err(RemoteError::Status(status));
        }
        let mut bytes = Vec::new();
        response
            .into_reader()
            .read_to_end(&mut bytes)
            .map_err(|error| RemoteError::Io(error.to_string()))?;
        Ok(bytes)
    }

    fn put(&mut self, path: &str, bytes: &[u8]) -> Result<Option<String>, RemoteError> {
        let response = self.send(
            "PUT",
            path,
            None,
            Some(bytes),
            Some("text/markdown; charset=utf-8"),
        )?;
        let status = response.status();
        if !(200..300).contains(&status) {
            return Err(RemoteError::Status(status));
        }
        Ok(response.header("ETag").map(str::to_string))
    }

    fn delete(&mut self, path: &str) -> Result<(), RemoteError> {
        match self.send("DELETE", path, None, None, None) {
            Ok(response) => {
                let status = response.status();
                if (200..300).contains(&status) {
                    Ok(())
                } else {
                    Err(RemoteError::Status(status))
                }
            }
            Err(RemoteError::Status(404)) => Ok(()),
            Err(error) => Err(error),
        }
    }

    fn mkcol(&mut self, path: &str) -> Result<(), RemoteError> {
        match self.send("MKCOL", path, None, None, None) {
            Ok(_) => Ok(()),
            Err(RemoteError::Status(405)) => Ok(()),
            Err(error) => Err(error),
        }
    }
}

pub fn parse_multistatus(xml: &str) -> Result<Vec<DavEntry>, RemoteError> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut entries = Vec::new();
    let mut current: Option<DavEntry> = None;
    let mut tag = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(event)) => {
                tag = String::from_utf8_lossy(event.local_name().as_ref()).to_string();
                if tag == "response" {
                    current = Some(DavEntry::default());
                } else if tag == "collection" {
                    if let Some(entry) = current.as_mut() {
                        entry.is_directory = true;
                    }
                }
            }
            Ok(Event::Empty(event)) => {
                let name = event.local_name();
                if name.as_ref() == b"collection" {
                    if let Some(entry) = current.as_mut() {
                        entry.is_directory = true;
                    }
                }
            }
            Ok(Event::Text(text)) => {
                if let Some(entry) = current.as_mut() {
                    let value = text.decode().unwrap_or_default().to_string();
                    match tag.as_str() {
                        "href" => entry.href = href_path(&value),
                        "getetag" => entry.etag = Some(value.trim().to_string()),
                        "getcontentlength" => entry.size = value.trim().parse().ok(),
                        "getlastmodified" => entry.last_modified = Some(value.trim().to_string()),
                        _ => {}
                    }
                }
            }
            Ok(Event::End(event)) => {
                if event.local_name().as_ref() == b"response" {
                    if let Some(entry) = current.take() {
                        if !entry.href.is_empty() {
                            entries.push(entry);
                        }
                    }
                }
                tag.clear();
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(error) => return Err(RemoteError::Io(error.to_string())),
        }
    }
    Ok(entries)
}

fn href_path(href: &str) -> String {
    let path = if let Some(index) = href.find("://") {
        let rest = &href[index + 3..];
        match rest.find('/') {
            Some(slash) => &rest[slash..],
            None => "/",
        }
    } else {
        href
    };
    percent_decode(path.trim_start_matches('/'))
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let (Some(high), Some(low)) = (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                output.push(high * 16 + low);
                index += 3;
                continue;
            }
        }
        output.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&output).to_string()
}

fn hex(value: u8) -> Option<u8> {
    match value {
        b'0'..=b'9' => Some(value - b'0'),
        b'a'..=b'f' => Some(value - b'a' + 10),
        b'A'..=b'F' => Some(value - b'A' + 10),
        _ => None,
    }
}

fn encode_path(path: &str) -> String {
    path.split('/')
        .map(encode_segment)
        .collect::<Vec<_>>()
        .join("/")
}

fn encode_segment(segment: &str) -> String {
    let mut output = String::new();
    for byte in segment.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            output.push(byte as char);
        } else {
            output.push_str(&format!("%{byte:02X}"));
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_multistatus_with_namespaces_and_encoding() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<D:multistatus xmlns:D="DAV:">
  <D:response>
    <D:href>/2026-12-04-ideia.md</D:href>
    <D:propstat>
      <D:prop>
        <D:getetag>"e1"</D:getetag>
        <D:getcontentlength>12</D:getcontentlength>
        <D:getlastmodified>Fri, 04 Dec 2026 12:00:00 GMT</D:getlastmodified>
        <D:resourcetype></D:resourcetype>
      </D:prop>
      <D:status>HTTP/1.1 200 OK</D:status>
    </D:propstat>
  </D:response>
  <D:response>
    <D:href>/media/</D:href>
    <D:propstat><D:prop><D:resourcetype><D:collection/></D:resourcetype></D:prop></D:propstat>
  </D:response>
  <D:response>
    <D:href>/nota%20com%20espa%C3%A7o.md</D:href>
    <D:propstat><D:prop><D:getetag>"e2"</D:getetag></D:prop></D:propstat>
  </D:response>
</D:multistatus>"#;

        let entries = parse_multistatus(xml).unwrap();
        assert_eq!(3, entries.len());
        assert_eq!("2026-12-04-ideia.md", entries[0].href);
        assert_eq!(Some("\"e1\"".to_string()), entries[0].etag);
        assert_eq!(Some(12), entries[0].size);
        assert!(!entries[0].is_directory);
        assert!(entries[1].is_directory);
        assert_eq!("nota com espaço.md", entries[2].href);
    }

    #[test]
    fn parses_absolute_href() {
        let xml = r#"<D:multistatus xmlns:D="DAV:"><D:response><D:href>https://ph-10d.tail6be179.ts.net:8450/a.md</D:href><D:propstat><D:prop><D:getetag>"x"</D:getetag></D:prop></D:propstat></D:response></D:multistatus>"#;
        let entries = parse_multistatus(xml).unwrap();
        assert_eq!("a.md", entries[0].href);
    }

    #[test]
    #[ignore = "usa servidor dufs real"]
    fn integration_round_trip() {
        let url = std::env::var("HASHIMEMO_DUFS_URL").expect("HASHIMEMO_DUFS_URL");
        let token = std::env::var("HASHIMEMO_DUFS_DESKTOP_TOKEN")
            .expect("HASHIMEMO_DUFS_DESKTOP_TOKEN");
        let mut client = WebDavClient::new(&url, "desktop", &token);
        let _root = client.propfind("", 1).expect("propfind raiz");

        let path = "_teste-sync.md";
        if client.stat(path).expect("stat teste").is_some() {
            eprintln!("_teste-sync.md já existe; pulando");
            return;
        }
        let content = b"---\nid: teste-sync-desktop\ntitle: \"[teste] sync\"\n---\nteste de sync do HashiMemo\n";
        client.put(path, content).expect("put");
        let stat = client.stat(path).expect("stat").expect("arquivo criado");
        assert!(stat.etag.is_some());
        assert_eq!(content.to_vec(), client.get(path).expect("get"));
        client.delete(path).expect("delete");
        assert!(client.stat(path).expect("stat final").is_none());
    }
}
