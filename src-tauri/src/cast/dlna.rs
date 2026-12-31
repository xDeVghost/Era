use crate::models::CastDevice;
use std::collections::HashSet;
use std::net::UdpSocket;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const SSDP_ADDR: &str = "239.255.255.250:1900";
const AV_TRANSPORT_URN: &str = "urn:schemas-upnp-org:service:AVTransport:1";
const RENDERING_CONTROL_URN: &str = "urn:schemas-upnp-org:service:RenderingControl:1";

fn http_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(4))
                .timeout(Duration::from_secs(8))
                .user_agent(concat!("Era/", env!("CARGO_PKG_VERSION"), " UPnP/1.0"))
                .build()
                .map_err(|e| format!("DLNA HTTP client error: {e}"))
        })
        .as_ref()
        .map_err(Clone::clone)
}

pub async fn discover_dlna(timeout: Duration) -> Vec<CastDevice> {
    let locations = tokio::task::spawn_blocking(move || ssdp_discover_locations(timeout))
        .await
        .unwrap_or_default();

    let client = match http_client() {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };

    let mut handles = Vec::new();
    for loc in locations {
        let c = client.clone();
        handles.push(tokio::spawn(async move {
            let resp = c.get(&loc).timeout(Duration::from_secs(4)).send().await.ok()?;
            if !resp.status().is_success() {
                return None;
            }
            let xml = resp.text().await.ok()?;
            parse_device_xml(&loc, &xml)
        }));
    }

    let mut devices = Vec::new();
    let mut seen_ids = HashSet::new();
    for h in handles {
        if let Ok(Some(dev)) = h.await {
            if seen_ids.insert(dev.id.clone()) {
                devices.push(dev);
            }
        }
    }
    devices
}

fn ssdp_discover_locations(timeout: Duration) -> Vec<String> {
    let sock = match UdpSocket::bind("0.0.0.0:0") {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let _ = sock.set_read_timeout(Some(Duration::from_millis(250)));

    let targets = [
        "urn:schemas-upnp-org:device:MediaRenderer:1",
        AV_TRANSPORT_URN,
    ];

    for probe in 0..2 {
        for st in &targets {
            let msg = format!(
                "M-SEARCH * HTTP/1.1\r\n\
                 HOST: {SSDP_ADDR}\r\n\
                 MAN: \"ssdp:discover\"\r\n\
                 MX: 2\r\n\
                 ST: {st}\r\n\r\n"
            );
            let _ = sock.send_to(msg.as_bytes(), SSDP_ADDR);
        }
        if probe == 0 {
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    let deadline = Instant::now() + timeout;
    let mut buf = [0u8; 4096];
    let mut locations = HashSet::new();

    while Instant::now() < deadline {
        match sock.recv_from(&mut buf) {
            Ok((n, _)) => {
                let text = String::from_utf8_lossy(&buf[..n]);
                for line in text.lines() {
                    if let Some((k, v)) = line.split_once(':') {
                        if k.trim().eq_ignore_ascii_case("location") {
                            let url = v.trim().to_string();
                            if url.starts_with("http://") || url.starts_with("https://") {
                                locations.insert(url);
                            }
                        }
                    }
                }
            }
            Err(_) => continue,
        }
    }

    locations.into_iter().collect()
}

fn extract_tag_value(xml: &str, tag: &str) -> Option<String> {
    let lower = xml.to_ascii_lowercase();
    let needle = format!("<{}", tag.to_ascii_lowercase());
    let mut search_from = 0;
    while let Some(rel) = lower[search_from..].find(&needle) {
        let start = search_from + rel;
        let after_name = start + needle.len();
        let next_ch = xml.as_bytes().get(after_name).copied().unwrap_or(b' ');
        if next_ch != b'>' && next_ch != b'/' && !next_ch.is_ascii_whitespace() {
            search_from = after_name;
            continue;
        }
        let gt_rel = xml[after_name..].find('>')?;
        let gt_pos = after_name + gt_rel;
        if xml[after_name..gt_pos].trim_end().ends_with('/') {
            search_from = gt_pos + 1;
            continue;
        }
        let gt = gt_pos + 1;
        let close_needle = format!("</{}", tag.to_ascii_lowercase());
        let close_rel = lower[gt..].find(&close_needle)?;
        let raw = xml[gt..gt + close_rel].trim();
        return Some(xml_unescape(raw));
    }
    None
}

fn extract_service_control_url(xml: &str, service_urn_substr: &str) -> Option<String> {
    let lower = xml.to_ascii_lowercase();
    let target = service_urn_substr.to_ascii_lowercase();
    let mut pos = 0;
    while let Some(rel) = lower[pos..].find("<service") {
        let start = pos + rel;
        let after = start + 8;
        let next_ch = lower.as_bytes().get(after).copied().unwrap_or(b' ');
        if next_ch != b'>' && !next_ch.is_ascii_whitespace() {
            pos = after;
            continue;
        }
        let end_rel = lower[start..].find("</service>")?;
        let block = &xml[start..start + end_rel + 10];
        if block.to_ascii_lowercase().contains(&target) {
            if let Some(ctrl) = extract_tag_value(block, "controlURL") {
                if !ctrl.is_empty() {
                    return Some(ctrl);
                }
            }
        }
        pos = start + end_rel + 10;
    }
    None
}

fn split_origin(url: &str) -> (String, String, u16) {
    let (scheme, rest) = if let Some(r) = url.strip_prefix("https://") {
        ("https", r)
    } else if let Some(r) = url.strip_prefix("http://") {
        ("http", r)
    } else {
        ("http", url)
    };
    let authority = rest.split('/').next().unwrap_or(rest);
    let default_port = if scheme == "https" { 443 } else { 80 };
    let (host, port) = if authority.starts_with('[') {
        if let Some(close) = authority.find(']') {
            let h = authority[1..close].to_string();
            let p = authority[close + 1..]
                .strip_prefix(':')
                .and_then(|s| s.parse::<u16>().ok())
                .unwrap_or(default_port);
            (h, p)
        } else {
            (authority.trim_matches(&['[', ']'][..]).to_string(), default_port)
        }
    } else if let Some((h, p)) = authority.rsplit_once(':') {
        (h.to_string(), p.parse::<u16>().unwrap_or(default_port))
    } else {
        (authority.to_string(), default_port)
    };
    let origin = format!("{scheme}://{authority}");
    (origin, host, port)
}

fn resolve_url(base_location: &str, raw_control: &str) -> String {
    let trimmed = raw_control.trim();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return trimmed.to_string();
    }
    let (origin, _, _) = split_origin(base_location);
    if trimmed.starts_with('/') {
        format!("{origin}{trimmed}")
    } else {
        let after_scheme = base_location
            .split_once("://")
            .map(|(_, r)| r)
            .unwrap_or(base_location);
        if !after_scheme.contains('/') {
            format!("{origin}/{trimmed}")
        } else {
            let base_dir = base_location
                .rsplit_once('/')
                .map(|(dir, _)| dir)
                .unwrap_or(&origin);
            format!("{base_dir}/{trimmed}")
        }
    }
}

pub fn parse_device_xml(location: &str, xml: &str) -> Option<CastDevice> {
    let url_base = extract_tag_value(xml, "URLBase")
        .filter(|s| s.starts_with("http://") || s.starts_with("https://"));
    let base = url_base.as_deref().unwrap_or(location);

    let av_ctrl = extract_service_control_url(xml, "AVTransport")?;
    let control_url = resolve_url(base, &av_ctrl);
    let rendering_control_url =
        extract_service_control_url(xml, "RenderingControl").map(|u| resolve_url(base, &u));

    let name = extract_tag_value(xml, "friendlyName")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "DLNA Renderer".to_string());
    let model = extract_tag_value(xml, "modelName").filter(|s| !s.is_empty());
    let udn = extract_tag_value(xml, "UDN")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| location.to_string());
    let (_, host, port) = split_origin(location);

    Some(CastDevice {
        id: format!("dlna:{udn}"),
        name,
        protocol: "dlna".to_string(),
        host,
        port,
        model,
        control_url: Some(control_url),
        rendering_control_url,
    })
}

pub fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn xml_unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

pub fn format_hms(ms: u64) -> String {
    let total_secs = ms / 1000;
    let h = total_secs / 3600;
    let m = (total_secs % 3600) / 60;
    let s = total_secs % 60;
    format!("{h:02}:{m:02}:{s:02}")
}

pub fn parse_hms_ms(text: &str) -> u64 {
    let parts: Vec<&str> = text.trim().split(':').collect();
    if parts.len() != 3 {
        return 0;
    }
    let h = parts[0].parse::<u64>().unwrap_or(0);
    let m = parts[1].parse::<u64>().unwrap_or(0);
    let s = parts[2]
        .split('.')
        .next()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
    (h * 3600 + m * 60 + s) * 1000
}

async fn soap_request(
    control_url: &str,
    service_urn: &str,
    action: &str,
    inner_body: &str,
) -> Result<String, String> {
    let envelope = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/">
  <s:Body>
    <u:{action} xmlns:u="{service_urn}">
      {inner_body}
    </u:{action}>
  </s:Body>
</s:Envelope>"#
    );
    let soap_action = format!("\"{service_urn}#{action}\"");
    let client = http_client()?;
    let resp = client
        .post(control_url)
        .header("Content-Type", "text/xml; charset=\"utf-8\"")
        .header("SOAPACTION", soap_action)
        .body(envelope)
        .send()
        .await
        .map_err(|e| format!("DLNA SOAP {action} error: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(format!("DLNA {action} returned HTTP {status}"));
    }
    Ok(text)
}

#[allow(clippy::too_many_arguments)]
pub async fn set_av_transport_uri(
    control_url: &str,
    media_url: &str,
    title: &str,
    artist: &str,
    album: &str,
    mime: &str,
    cover_url: Option<&str>,
    duration_ms: u64,
) -> Result<(), String> {
    let dur_attr = if duration_ms > 0 {
        format!(" duration=\"{}\"", format_hms(duration_ms))
    } else {
        String::new()
    };
    let art_tag = cover_url
        .map(|u| format!("<upnp:albumArtURI>{}</upnp:albumArtURI>", xml_escape(u)))
        .unwrap_or_default();

    let didl = format!(
        "<DIDL-Lite xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\" \
          xmlns:dc=\"http://purl.org/dc/elements/1.1/\" \
          xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\">\
          <item id=\"0\" parentID=\"-1\" restricted=\"1\">\
            <dc:title>{}</dc:title>\
            <dc:creator>{}</dc:creator>\
            <upnp:artist>{}</upnp:artist>\
            <upnp:album>{}</upnp:album>\
            {art_tag}\
            <upnp:class>object.item.audioItem.musicTrack</upnp:class>\
            <res protocolInfo=\"http-get:*:{mime}:DLNA.ORG_OP=01;DLNA.ORG_CI=0\"{dur_attr}>{}</res>\
          </item>\
        </DIDL-Lite>",
        xml_escape(title),
        xml_escape(artist),
        xml_escape(artist),
        xml_escape(album),
        xml_escape(media_url),
    );

    let body = format!(
        "<InstanceID>0</InstanceID><CurrentURI>{}</CurrentURI><CurrentURIMetaData>{}</CurrentURIMetaData>",
        xml_escape(media_url),
        xml_escape(&didl)
    );
    soap_request(control_url, AV_TRANSPORT_URN, "SetAVTransportURI", &body).await?;
    Ok(())
}

pub async fn play(control_url: &str) -> Result<(), String> {
    soap_request(
        control_url,
        AV_TRANSPORT_URN,
        "Play",
        "<InstanceID>0</InstanceID><Speed>1</Speed>",
    )
    .await?;
    Ok(())
}

pub async fn pause(control_url: &str) -> Result<(), String> {
    soap_request(
        control_url,
        AV_TRANSPORT_URN,
        "Pause",
        "<InstanceID>0</InstanceID>",
    )
    .await?;
    Ok(())
}

pub async fn stop(control_url: &str) -> Result<(), String> {
    soap_request(
        control_url,
        AV_TRANSPORT_URN,
        "Stop",
        "<InstanceID>0</InstanceID>",
    )
    .await?;
    Ok(())
}

pub async fn seek(control_url: &str, position_ms: u64) -> Result<(), String> {
    let target = format_hms(position_ms);
    let body = format!(
        "<InstanceID>0</InstanceID><Unit>REL_TIME</Unit><Target>{target}</Target>"
    );
    soap_request(control_url, AV_TRANSPORT_URN, "Seek", &body).await?;
    Ok(())
}

pub async fn set_volume(rendering_url: &str, volume_0_100: u8) -> Result<(), String> {
    let vol = volume_0_100.min(100);
    let body = format!(
        "<InstanceID>0</InstanceID><Channel>Master</Channel><DesiredVolume>{vol}</DesiredVolume>"
    );
    soap_request(rendering_url, RENDERING_CONTROL_URN, "SetVolume", &body).await?;
    Ok(())
}

/// Returns `(state, position_ms, duration_ms)`.
pub async fn get_position_and_state(control_url: &str) -> Result<(String, u64, u64), String> {
    let pos_xml = soap_request(
        control_url,
        AV_TRANSPORT_URN,
        "GetPositionInfo",
        "<InstanceID>0</InstanceID>",
    )
    .await?;
    let rel_ms = extract_tag_value(&pos_xml, "RelTime")
        .map(|s| parse_hms_ms(&s))
        .unwrap_or(0);
    let dur_ms = extract_tag_value(&pos_xml, "TrackDuration")
        .map(|s| parse_hms_ms(&s))
        .unwrap_or(0);

    let state = match soap_request(
        control_url,
        AV_TRANSPORT_URN,
        "GetTransportInfo",
        "<InstanceID>0</InstanceID>",
    )
    .await
    {
        Ok(xml) => match extract_tag_value(&xml, "CurrentTransportState")
            .unwrap_or_default()
            .as_str()
        {
            "PLAYING" => "playing",
            "PAUSED_PLAYBACK" => "paused",
            "TRANSITIONING" => "buffering",
            _ => "stopped",
        }
        .to_string(),
        Err(_) => "stopped".to_string(),
    };
    Ok((state, rel_ms, dur_ms))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_device_xml_extracts_name_and_control_urls() {
        let xml = r#"<?xml version="1.0"?>
        <root xmlns="urn:schemas-upnp-org:device-1-0">
          <device>
            <friendlyName>Living Room TV</friendlyName>
            <modelName>SmartTV X1</modelName>
            <UDN>uuid:1234-5678</UDN>
            <serviceList>
              <service>
                <serviceType>urn:schemas-upnp-org:service:AVTransport:1</serviceType>
                <controlURL>/upnp/control/avt</controlURL>
              </service>
              <service>
                <serviceType>urn:schemas-upnp-org:service:RenderingControl:1</serviceType>
                <controlURL>control/rc</controlURL>
              </service>
            </serviceList>
          </device>
        </root>"#;
        let dev = parse_device_xml("http://192.168.1.50:8080/desc/device.xml", xml).unwrap();
        assert_eq!(dev.name, "Living Room TV");
        assert_eq!(dev.model.as_deref(), Some("SmartTV X1"));
        assert_eq!(dev.host, "192.168.1.50");
        assert_eq!(dev.port, 8080);
        assert_eq!(
            dev.control_url.as_deref(),
            Some("http://192.168.1.50:8080/upnp/control/avt")
        );
        assert_eq!(
            dev.rendering_control_url.as_deref(),
            Some("http://192.168.1.50:8080/desc/control/rc")
        );
    }

    #[test]
    fn hms_format_and_parse_round_trip() {
        assert_eq!(format_hms(0), "00:00:00");
        assert_eq!(format_hms(3_723_000), "01:02:03");
        assert_eq!(parse_hms_ms("01:02:03"), 3_723_000);
        assert_eq!(parse_hms_ms("00:03:45.12"), 225_000);
    }

    #[test]
    fn xml_escape_handles_special_chars() {
        assert_eq!(
            xml_escape("Rock & Roll <\"Best\"> '99"),
            "Rock &amp; Roll &lt;&quot;Best&quot;&gt; &apos;99"
        );
    }

    #[test]
    fn resolve_url_and_ipv6_origin_work() {
        assert_eq!(
            resolve_url("http://192.168.1.50:8080", "control/rc"),
            "http://192.168.1.50:8080/control/rc"
        );
        let (origin, host, port) = split_origin("http://[fe80::1]:8080/desc.xml");
        assert_eq!(origin, "http://[fe80::1]:8080");
        assert_eq!(host, "fe80::1");
        assert_eq!(port, 8080);

        let xml = r#"<root><URLBase>http://192.168.1.50:9000/base/</URLBase><device>
            <friendlyName>HiFi</friendlyName><modelName /><UDN>uuid:abc</UDN>
            <serviceList><service id="1">
              <serviceType>urn:schemas-upnp-org:service:AVTransport:1</serviceType>
              <controlURL>avt</controlURL>
            </service></serviceList></device></root>"#;
        let dev = parse_device_xml("http://192.168.1.50:8080/desc.xml", xml).unwrap();
        assert_eq!(dev.model, None);
        assert_eq!(
            dev.control_url.as_deref(),
            Some("http://192.168.1.50:9000/base/avt")
        );
    }
}
