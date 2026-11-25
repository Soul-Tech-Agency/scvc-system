use std::collections::BTreeMap;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use reqwest::redirect::Policy;
use reqwest::{Client, Proxy};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::gateways::media_server::{LivePath, MediaServer};
use crate::enterprise::value_objects::media_path::MediaPath;

const SERVICE: &str = "media_server";
const ITEMS_PER_PAGE: u32 = 100;
const MAX_PAGES: i64 = 100;
const MAX_BODY_BYTES: usize = 4 * 1024 * 1024;
const MAX_LIST_BYTES: usize = 16 * 1024 * 1024;
const VIDEO_CODECS: [&str; 8] = [
    "AV1",
    "VP9",
    "VP8",
    "H265",
    "H264",
    "MPEG-4 Video",
    "MPEG-1/2 Video",
    "M-JPEG",
];
const NOT_AUDIO: [&str; 3] = ["MPEG-TS", "KLV", "Generic"];

#[derive(Debug, Deserialize)]
struct ListPage<T> {
    #[serde(rename = "pageCount", default)]
    page_count: i64,
    #[serde(default = "Vec::new")]
    items: Vec<T>,
}

#[derive(Debug, Deserialize)]
struct PathTrack {
    #[serde(default)]
    codec: String,
}

#[derive(Deserialize)]
struct PathItem {
    #[serde(default)]
    name: String,
    #[serde(default)]
    online: Option<bool>,
    #[serde(default)]
    ready: Option<bool>,
    #[serde(rename = "onlineTime", default)]
    online_time: Option<DateTime<Utc>>,
    #[serde(rename = "readyTime", default)]
    ready_time: Option<DateTime<Utc>>,
    #[serde(default)]
    tracks2: Vec<PathTrack>,
    #[serde(default)]
    tracks: Vec<String>,
}

impl PathItem {
    fn online_since(&self) -> Option<DateTime<Utc>> {
        if self.online.or(self.ready).unwrap_or(false) {
            self.online_time.or(self.ready_time)
        } else {
            None
        }
    }

    fn codecs(&self) -> Vec<&str> {
        if self.tracks2.is_empty() {
            self.tracks.iter().map(String::as_str).collect()
        } else {
            self.tracks2
                .iter()
                .map(|track| track.codec.as_str())
                .collect()
        }
    }
}

#[derive(Deserialize)]
struct RtmpConn {
    #[serde(default)]
    id: String,
    #[serde(default)]
    created: Option<DateTime<Utc>>,
    #[serde(default)]
    path: String,
    #[serde(rename = "remoteAddr", default)]
    remote_addr: String,
    #[serde(default)]
    state: String,
}

fn host_of(address: &str) -> Option<String> {
    let host = match address.strip_prefix('[') {
        Some(rest) => rest.split_once(']').map(|(host, _)| host)?,
        None => address.rsplit_once(':').map_or(address, |(host, _)| host),
    };
    (!host.is_empty()).then(|| host.to_string())
}

fn entry(paths: &mut BTreeMap<Uuid, LivePath>, camera_id: Uuid) -> &mut LivePath {
    paths.entry(camera_id).or_insert(LivePath {
        camera_id,
        online_since: None,
        publisher_since: None,
        video_codec: None,
        has_audio: false,
        remote_ip: None,
        publisher_conn_id: None,
    })
}

fn codec_rank(codec: Option<&str>) -> u8 {
    match codec {
        None => 0,
        Some("H264") => 1,
        Some("H265") => 2,
        Some(_) => 3,
    }
}

fn live_paths_from(paths: Vec<PathItem>, conns: Vec<RtmpConn>) -> Vec<LivePath> {
    let mut live: BTreeMap<Uuid, LivePath> = BTreeMap::new();
    for item in &paths {
        match MediaPath::parse(&item.name) {
            Some(MediaPath::Live(camera_id)) => {
                if let Some(since) = item.online_since() {
                    entry(&mut live, camera_id).online_since = Some(since);
                }
            }
            Some(MediaPath::Ingest { camera_id, .. }) => {
                let codecs = item.codecs();
                let path = entry(&mut live, camera_id);
                let video = codecs
                    .iter()
                    .find(|codec| VIDEO_CODECS.contains(codec))
                    .map(|codec| codec.to_string());
                if codec_rank(video.as_deref()) > codec_rank(path.video_codec.as_deref()) {
                    path.video_codec = video;
                }
                path.has_audio |= codecs
                    .iter()
                    .any(|codec| !VIDEO_CODECS.contains(codec) && !NOT_AUDIO.contains(codec));
            }
            None => {}
        }
    }
    for conn in conns.iter().filter(|conn| conn.state == "publish") {
        if let Some(MediaPath::Ingest { camera_id, .. }) = MediaPath::parse(&conn.path) {
            let path = entry(&mut live, camera_id);
            let older = match (conn.created, path.publisher_since) {
                (_, None) => path.publisher_conn_id.is_none(),
                (Some(created), Some(since)) => created < since,
                (None, Some(_)) => false,
            };
            if older {
                path.publisher_since = conn.created;
                path.remote_ip = host_of(&conn.remote_addr);
                path.publisher_conn_id = Some(conn.id.clone());
            }
        }
    }
    live.into_values().collect()
}

fn publishers_of(conns: &[RtmpConn], camera_id: Uuid) -> Result<Vec<Uuid>, UseCaseError> {
    conns
        .iter()
        .filter(|conn| {
            matches!(
                MediaPath::parse(&conn.path),
                Some(MediaPath::Ingest { camera_id: id, .. }) if id == camera_id
            )
        })
        .map(|conn| {
            Uuid::parse_str(&conn.id)
                .map_err(|_| failure("rtmp_conns_kick", "connection id not understood"))
        })
        .collect()
}

fn failure(operation: &str, detail: &str) -> UseCaseError {
    tracing::warn!(
        service = SERVICE,
        operation,
        detail,
        "media server call failed"
    );
    UseCaseError::Gateway {
        service: SERVICE,
        source: format!("{operation}: {detail}").into(),
    }
}

pub struct MediaMtxGateway {
    client: Client,
    api_url: String,
}

impl MediaMtxGateway {
    pub fn new(
        api_url: &str,
        proxy_url: Option<&str>,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let mut builder = Client::builder()
            .redirect(Policy::none())
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(5));
        if let Some(proxy_url) = proxy_url {
            builder = builder.proxy(Proxy::all(proxy_url)?);
        } else {
            builder = builder.no_proxy();
        }
        Ok(Self {
            client: builder.build()?,
            api_url: api_url.trim_end_matches('/').to_string(),
        })
    }

    async fn list<T: DeserializeOwned>(
        &self,
        operation: &'static str,
        path: &str,
    ) -> Result<Vec<T>, UseCaseError> {
        let mut items = Vec::new();
        let mut page = 0;
        let mut total = 0;
        loop {
            let mut response = self
                .client
                .get(format!("{}{path}", self.api_url))
                .query(&[("page", page), ("itemsPerPage", i64::from(ITEMS_PER_PAGE))])
                .send()
                .await
                .map_err(|_| failure(operation, "request failed"))?;
            let status = response.status();
            if !status.is_success() {
                return Err(failure(operation, status.as_str()));
            }
            let mut body = Vec::new();
            while let Some(chunk) = response
                .chunk()
                .await
                .map_err(|_| failure(operation, "body not read"))?
            {
                total += chunk.len();
                if body.len() + chunk.len() > MAX_BODY_BYTES || total > MAX_LIST_BYTES {
                    return Err(failure(operation, "body too large"));
                }
                body.extend_from_slice(&chunk);
            }
            let list: ListPage<T> = serde_json::from_slice(&body)
                .map_err(|_| failure(operation, "body not understood"))?;
            items.extend(list.items);
            page += 1;
            if page >= list.page_count.min(MAX_PAGES) {
                return Ok(items);
            }
        }
    }
}

#[async_trait]
impl MediaServer for MediaMtxGateway {
    async fn live_paths(&self) -> Result<Vec<LivePath>, UseCaseError> {
        let paths = self
            .list::<PathItem>("paths_list", "/v3/paths/list")
            .await?;
        let conns = self
            .list::<RtmpConn>("rtmp_conns_list", "/v3/rtmp/conns/list")
            .await?;
        Ok(live_paths_from(paths, conns))
    }

    async fn kick_publisher(&self, camera_id: Uuid) -> Result<(), UseCaseError> {
        let conns = self
            .list::<RtmpConn>("rtmp_conns_list", "/v3/rtmp/conns/list")
            .await?;
        for id in publishers_of(&conns, camera_id)? {
            let response = self
                .client
                .post(format!("{}/v3/rtmp/conns/kick/{id}", self.api_url))
                .send()
                .await
                .map_err(|_| failure("rtmp_conns_kick", "request failed"))?;
            let status = response.status();
            if !status.is_success() && status != reqwest::StatusCode::NOT_FOUND {
                return Err(failure("rtmp_conns_kick", status.as_str()));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "AbCdEfGhIjKlMnOpQrStUvWxYz0123456789-_AbCdE";

    fn paths(json: serde_json::Value) -> Vec<PathItem> {
        serde_json::from_value::<ListPage<PathItem>>(json)
            .unwrap()
            .items
    }

    fn conns(json: serde_json::Value) -> Vec<RtmpConn> {
        serde_json::from_value::<ListPage<RtmpConn>>(json)
            .unwrap()
            .items
    }

    #[test]
    fn maps_the_live_and_ingest_paths_and_the_publisher_connection_to_one_camera() {
        let id = Uuid::now_v7();
        let paths = paths(serde_json::json!({
            "pageCount": 1,
            "items": [
                { "name": format!("cam/{id}"), "online": true, "onlineTime": "2026-11-24T12:40:00Z", "tracks2": [{ "codec": "H264" }] },
                { "name": format!("in/{id}/{SECRET}"), "online": true, "onlineTime": "2026-11-24T12:39:58Z",
                  "tracks2": [{ "codec": "H265" }, { "codec": "MPEG-4 Audio" }] },
                { "name": "other/path", "online": true }
            ]
        }));
        let conns = conns(serde_json::json!({
            "pageCount": 1,
            "items": [{
                "id": "c0ffee00-0000-4000-8000-000000000001",
                "created": "2026-11-24T12:39:57Z",
                "path": format!("in/{id}/{SECRET}"),
                "query": format!("user=scvc&pass={SECRET}"),
                "remoteAddr": "198.51.100.20:51234",
                "state": "publish",
                "user": "scvc"
            }]
        }));

        let live = live_paths_from(paths, conns);

        assert_eq!(live.len(), 1);
        let path = &live[0];
        assert_eq!(path.camera_id, id);
        assert_eq!(path.online_since, "2026-11-24T12:40:00Z".parse().ok());
        assert_eq!(path.publisher_since, "2026-11-24T12:39:57Z".parse().ok());
        assert_eq!(path.video_codec.as_deref(), Some("H265"));
        assert!(path.has_audio);
        assert_eq!(path.remote_ip.as_deref(), Some("198.51.100.20"));
        assert_eq!(
            path.publisher_conn_id.as_deref(),
            Some("c0ffee00-0000-4000-8000-000000000001")
        );
    }

    #[test]
    fn the_query_secret_of_a_connection_leaves_no_trace() {
        let id = Uuid::now_v7();
        let conns = conns(serde_json::json!({
            "pageCount": 1,
            "items": [{
                "id": "k1", "created": "2026-11-24T12:39:57Z", "path": format!("in/{id}"),
                "query": format!("user=scvc&pass={SECRET}"), "remoteAddr": "[2001:db8::1]:4000", "state": "publish"
            }]
        }));

        let live = live_paths_from(Vec::new(), conns);

        let debug = format!("{live:?}");
        assert!(!debug.contains(SECRET));
        assert_eq!(live[0].remote_ip.as_deref(), Some("2001:db8::1"));
    }

    #[test]
    fn a_path_offline_or_without_video_gives_no_online_time_nor_codec() {
        let id = Uuid::now_v7();
        let live = live_paths_from(
            paths(serde_json::json!({
                "items": [
                    { "name": format!("cam/{id}"), "online": false, "onlineTime": null },
                    { "name": format!("in/{id}"), "tracks": ["MPEG-4 Audio"] }
                ]
            })),
            Vec::new(),
        );

        assert_eq!(live[0].online_since, None);
        assert_eq!(live[0].video_codec, None);
        assert!(live[0].has_audio);
    }

    #[test]
    fn reading_connections_are_not_publishers_and_kicks_target_only_the_ingest_path() {
        let id = Uuid::now_v7();
        let (a, b, c, d) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        let conns = conns(serde_json::json!({
            "items": [
                { "id": a, "path": format!("in/{id}"), "state": "publish" },
                { "id": b, "path": format!("cam/{id}"), "state": "publish" },
                { "id": c, "path": format!("in/{}", Uuid::now_v7()), "state": "publish" },
                { "id": d, "path": format!("in/{id}/{SECRET}"), "state": "read" }
            ]
        }));

        assert_eq!(publishers_of(&conns, id).unwrap(), vec![a, d]);
        let live = live_paths_from(Vec::new(), conns);
        let own = live.iter().find(|path| path.camera_id == id).unwrap();
        assert_eq!(own.publisher_conn_id, Some(a.to_string()));
    }

    #[test]
    fn a_failure_names_the_operation_and_never_the_body() {
        let body = format!("{{\"items\": [{{\"query\": \"pass={SECRET}\"");
        let parsed = serde_json::from_str::<ListPage<RtmpConn>>(&body)
            .map_err(|_| failure("rtmp_conns_list", "body not understood"));

        let error = parsed.err().unwrap();
        let text = match &error {
            UseCaseError::Gateway { source, .. } => source.to_string(),
            other => panic!("{other:?}"),
        };
        assert_eq!(text, "rtmp_conns_list: body not understood");
        assert!(!format!("{error:?}").contains(SECRET));
    }

    #[test]
    fn the_oldest_publisher_of_a_camera_is_the_one_reported() {
        let id = Uuid::now_v7();
        let live = live_paths_from(
            Vec::new(),
            conns(serde_json::json!({
                "items": [
                    { "id": "old", "created": "2026-11-24T12:00:00Z", "path": format!("in/{id}/{SECRET}"), "state": "publish" },
                    { "id": "new", "created": "2026-11-24T12:05:00Z", "path": format!("in/{id}"), "state": "publish" }
                ]
            })),
        );

        assert_eq!(live[0].publisher_since, "2026-11-24T12:00:00Z".parse().ok());
    }

    #[test]
    fn the_oldest_publisher_wins_in_both_list_orders() {
        let id = Uuid::now_v7();
        let old = serde_json::json!({ "id": "old", "created": "2026-11-24T12:00:00Z", "path": format!("in/{id}/{SECRET}"), "state": "publish", "remoteAddr": "198.51.100.1:1" });
        let new = serde_json::json!({ "id": "new", "created": "2026-11-24T12:05:00Z", "path": format!("in/{id}"), "state": "publish", "remoteAddr": "198.51.100.2:1" });

        for items in [vec![old.clone(), new.clone()], vec![new, old]] {
            let live = live_paths_from(Vec::new(), conns(serde_json::json!({ "items": items })));

            assert_eq!(live[0].publisher_since, "2026-11-24T12:00:00Z".parse().ok());
            assert_eq!(live[0].publisher_conn_id.as_deref(), Some("old"));
            assert_eq!(live[0].remote_ip.as_deref(), Some("198.51.100.1"));
        }
    }

    #[test]
    fn a_refused_codec_or_audio_on_any_ingest_path_is_reported_in_both_orders() {
        let id = Uuid::now_v7();
        let h264 =
            serde_json::json!({ "name": format!("in/{id}"), "tracks2": [{ "codec": "H264" }] });
        let other = serde_json::json!({ "name": format!("in/{id}/{SECRET}"), "tracks2": [{ "codec": "MPEG-4 Video" }, { "codec": "Opus" }] });
        let h265 = serde_json::json!({ "name": format!("in/{id}/{SECRET}"), "tracks2": [{ "codec": "H265" }] });

        for items in [vec![h264.clone(), other.clone()], vec![other, h264.clone()]] {
            let live = live_paths_from(paths(serde_json::json!({ "items": items })), Vec::new());
            assert_eq!(live[0].video_codec.as_deref(), Some("MPEG-4 Video"));
            assert!(live[0].has_audio);
        }
        for items in [vec![h264.clone(), h265.clone()], vec![h265, h264]] {
            let live = live_paths_from(paths(serde_json::json!({ "items": items })), Vec::new());
            assert_eq!(live[0].video_codec.as_deref(), Some("H265"));
            assert!(!live[0].has_audio);
        }
    }

    #[test]
    fn a_connection_id_that_is_not_a_uuid_is_a_gateway_error_and_never_a_url() {
        let id = Uuid::now_v7();
        let conns = conns(serde_json::json!({
            "items": [
                { "id": Uuid::now_v7(), "path": format!("in/{id}"), "state": "publish" },
                { "id": "../config/patch", "path": format!("in/{id}"), "state": "publish" }
            ]
        }));

        match publishers_of(&conns, id) {
            Err(UseCaseError::Gateway { source, .. }) => {
                assert_eq!(
                    source.to_string(),
                    "rtmp_conns_kick: connection id not understood"
                );
            }
            other => panic!("expected a gateway error, got {other:?}"),
        }
    }

    #[test]
    fn host_of_strips_the_port() {
        assert_eq!(host_of("1.2.3.4:5"), Some("1.2.3.4".to_string()));
        assert_eq!(host_of("[::1]:5"), Some("::1".to_string()));
        assert_eq!(host_of(""), None);
    }
}
