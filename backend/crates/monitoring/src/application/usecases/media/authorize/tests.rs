use std::net::IpAddr;

use chrono::TimeDelta;
use uuid::Uuid;

use super::*;
use crate::application::ports::fakes::clock::FixedClock;
use crate::application::repositories::fakes::camera_repository::FakeCameraRepository;
use crate::application::usecases::fixtures::{
    READER_TOKEN, REMUX_SECRET, camera, secret, viewer_key,
};
use crate::application::usecases::viewer_token::ViewerClaims;
use crate::enterprise::entities::camera::Camera;
use crate::enterprise::value_objects::stream_event_kind::StreamEventKind;

const CAMERA_IP: &str = "198.51.100.20";
const READER_IP: &str = "172.20.0.9";

struct Setup {
    repository: Arc<FakeCameraRepository>,
    clock: Arc<FixedClock>,
    camera: Camera,
    usecase: AuthorizeMediaRequestUseCase,
}

fn setup_with(reader: Option<InternalReader>) -> Setup {
    let camera = camera(Uuid::now_v7(), "Portaria");
    let repository = Arc::new(FakeCameraRepository::with(vec![camera.clone()]));
    let clock = Arc::new(FixedClock::default());
    let usecase = AuthorizeMediaRequestUseCase::new(
        repository.clone(),
        repository.clone(),
        viewer_key(),
        MediaAccess {
            remux_secret: REMUX_SECRET.to_string(),
            internal_reader: reader,
        },
        clock.clone(),
    );
    Setup {
        repository,
        clock,
        camera,
        usecase,
    }
}

fn setup() -> Setup {
    setup_with(None)
}

fn reader() -> InternalReader {
    InternalReader {
        token: READER_TOKEN.to_string(),
        networks: vec![READER_IP.parse::<IpAddr>().unwrap()],
    }
}

fn publish_query(camera: &Camera, password: &str) -> AuthorizeMediaRequest {
    AuthorizeMediaRequest {
        user: "scvc".to_string(),
        password: password.to_string(),
        ip: CAMERA_IP.to_string(),
        action: "publish".to_string(),
        path: format!("in/{}", camera.id()),
        protocol: "rtmp".to_string(),
        query: format!("user=scvc&pass={password}"),
        ..AuthorizeMediaRequest::default()
    }
}

fn publish_path(camera: &Camera, suffix: &str) -> AuthorizeMediaRequest {
    AuthorizeMediaRequest {
        ip: CAMERA_IP.to_string(),
        action: "publish".to_string(),
        path: format!("in/{}/{suffix}", camera.id()),
        protocol: "rtmp".to_string(),
        ..AuthorizeMediaRequest::default()
    }
}

fn remux(action: &str, path: String, password: &str, ip: &str) -> AuthorizeMediaRequest {
    AuthorizeMediaRequest {
        user: "remux".to_string(),
        password: password.to_string(),
        ip: ip.to_string(),
        action: action.to_string(),
        path,
        protocol: "rtsp".to_string(),
        ..AuthorizeMediaRequest::default()
    }
}

fn viewer(camera_id: Uuid, token: &str, protocol: &str) -> AuthorizeMediaRequest {
    AuthorizeMediaRequest {
        token: token.to_string(),
        ip: "203.0.113.7".to_string(),
        action: "read".to_string(),
        path: format!("cam/{camera_id}"),
        protocol: protocol.to_string(),
        ..AuthorizeMediaRequest::default()
    }
}

fn token_for(setup: &Setup, camera_id: Uuid, company_id: Uuid) -> String {
    viewer_key().sign(&ViewerClaims::read(
        camera_id,
        company_id,
        Uuid::now_v7(),
        setup.clock.now(),
    ))
}

async fn decide(setup: &Setup, request: AuthorizeMediaRequest) -> MediaDecision {
    setup
        .usecase
        .handle(&Caller::system(None), request)
        .await
        .unwrap()
        .data
}

fn allowed() -> MediaDecision {
    MediaDecision::Allow { expire_at: None }
}

fn rejections(setup: &Setup) -> Vec<(StreamEventReason, Option<String>)> {
    setup
        .repository
        .events()
        .iter()
        .filter(|event| event.kind() == StreamEventKind::Rejected)
        .map(|event| {
            (
                event.reason().unwrap(),
                event.remote_ip().map(str::to_string),
            )
        })
        .collect()
}

fn remove_camera(setup: &Setup) -> Setup {
    let mut removed = setup.camera.clone();
    removed.remove(shared_kernel::now());
    let repository = Arc::new(FakeCameraRepository::with(vec![removed.clone()]));
    let clock = Arc::new(FixedClock::at(setup.clock.now()));
    Setup {
        usecase: AuthorizeMediaRequestUseCase::new(
            repository.clone(),
            repository.clone(),
            viewer_key(),
            MediaAccess {
                remux_secret: REMUX_SECRET.to_string(),
                internal_reader: None,
            },
            clock.clone(),
        ),
        repository,
        clock,
        camera: removed,
    }
}

#[tokio::test]
async fn only_the_system_calls_it() {
    let setup = setup();

    assert!(matches!(
        setup
            .usecase
            .handle(
                &Caller::new(None, shared_kernel::CallerKind::Anonymous),
                publish_query(&setup.camera, secret(1).as_str())
            )
            .await,
        Err(UseCaseError::Forbidden("system"))
    ));
}

#[tokio::test]
async fn row_1_the_query_form_with_the_camera_secret_publishes() {
    let setup = setup();

    assert_eq!(
        decide(&setup, publish_query(&setup.camera, secret(1).as_str())).await,
        allowed()
    );
    assert!(setup.repository.events().is_empty());
}

#[tokio::test]
async fn row_2_the_path_form_with_the_whole_secret_publishes() {
    let setup = setup();

    assert_eq!(
        decide(&setup, publish_path(&setup.camera, secret(1).as_str())).await,
        allowed()
    );
}

#[tokio::test]
async fn row_2_a_prefix_or_a_longer_suffix_of_the_secret_is_refused() {
    let setup = setup();
    let text = secret(1).as_str().to_string();

    for suffix in [
        text[..42].to_string(),
        format!("{text}A"),
        text[..10].to_string(),
    ] {
        assert_eq!(
            decide(&setup, publish_path(&setup.camera, &suffix)).await,
            MediaDecision::Forbidden,
            "{suffix}"
        );
    }
    assert!(rejections(&setup).is_empty());
}

#[tokio::test]
async fn row_3_a_wrong_secret_is_refused_and_recorded_with_the_ip() {
    let setup = setup();

    assert_eq!(
        decide(&setup, publish_query(&setup.camera, secret(2).as_str())).await,
        MediaDecision::Forbidden
    );
    assert_eq!(
        decide(&setup, publish_path(&setup.camera, secret(2).as_str())).await,
        MediaDecision::Forbidden
    );
    assert_eq!(
        rejections(&setup),
        vec![(
            StreamEventReason::InvalidCredential,
            Some(CAMERA_IP.to_string())
        )]
    );
}

#[tokio::test]
async fn row_3_no_credential_at_all_is_401_and_recorded() {
    let setup = setup();
    let request = AuthorizeMediaRequest {
        ip: CAMERA_IP.to_string(),
        action: "publish".to_string(),
        path: format!("in/{}", setup.camera.id()),
        protocol: "rtmp".to_string(),
        ..AuthorizeMediaRequest::default()
    };

    assert_eq!(decide(&setup, request).await, MediaDecision::Unauthorized);
    assert_eq!(rejections(&setup).len(), 1);
}

#[tokio::test]
async fn row_3_the_audit_of_a_rejection_never_carries_the_ip_nor_the_secret() {
    let setup = setup();

    decide(&setup, publish_query(&setup.camera, secret(2).as_str())).await;

    let action = &setup.repository.actions()[0];
    assert_eq!(action.action, "monitoring.camera_stream_event.register");
    assert_eq!(action.company_id, Some(setup.camera.company_id()));
    let json = serde_json::to_string(action).unwrap();
    assert!(!json.contains(CAMERA_IP));
    assert!(!json.contains(secret(2).as_str()));
}

#[tokio::test]
async fn row_4_the_secret_of_a_removed_camera_is_refused_as_camera_removed() {
    let setup = remove_camera(&setup());

    assert_eq!(
        decide(&setup, publish_query(&setup.camera, secret(1).as_str())).await,
        MediaDecision::Forbidden
    );
    assert_eq!(
        decide(&setup, publish_query(&setup.camera, secret(2).as_str())).await,
        MediaDecision::Forbidden
    );
    let reasons: Vec<StreamEventReason> = rejections(&setup)
        .into_iter()
        .map(|(reason, _)| reason)
        .collect();
    assert_eq!(
        reasons,
        vec![
            StreamEventReason::CameraRemoved,
            StreamEventReason::InvalidCredential
        ]
    );
}

#[tokio::test]
async fn row_5_a_codec_refusal_under_60_seconds_old_blocks_the_publish_without_an_event() {
    let setup = setup();
    setup.repository.add_event(
        StreamEvent::rejected(
            setup.camera.company_id(),
            setup.camera.id(),
            StreamEventReason::CodecNotSupported,
            Some("H265"),
            None,
            setup.clock.now() - TimeDelta::seconds(59),
        )
        .unwrap(),
    );

    assert_eq!(
        decide(&setup, publish_query(&setup.camera, secret(1).as_str())).await,
        MediaDecision::Forbidden
    );
    assert_eq!(setup.repository.events().len(), 1);

    setup.clock.advance(TimeDelta::seconds(1));
    assert_eq!(
        decide(&setup, publish_query(&setup.camera, secret(1).as_str())).await,
        allowed()
    );
}

#[tokio::test]
async fn the_codec_cooldown_holds_after_a_later_rejection_or_state_event() {
    let setup = setup();
    let (company_id, camera_id) = (setup.camera.company_id(), setup.camera.id());
    let now = setup.clock.now();
    setup.repository.add_event(
        StreamEvent::rejected(
            company_id,
            camera_id,
            StreamEventReason::CodecNotSupported,
            Some("H265"),
            None,
            now - TimeDelta::seconds(30),
        )
        .unwrap(),
    );
    setup.repository.add_event(
        StreamEvent::rejected(
            company_id,
            camera_id,
            StreamEventReason::InvalidCredential,
            None,
            None,
            now - TimeDelta::seconds(20),
        )
        .unwrap(),
    );
    setup.repository.add_event(StreamEvent::stopped(
        company_id,
        camera_id,
        false,
        now - TimeDelta::seconds(10),
    ));

    assert_eq!(
        decide(&setup, publish_query(&setup.camera, secret(1).as_str())).await,
        MediaDecision::Forbidden
    );
}

#[tokio::test]
async fn the_rejection_throttle_is_one_per_reason_per_minute() {
    let setup = setup();

    decide(&setup, publish_query(&setup.camera, secret(2).as_str())).await;
    setup.clock.advance(TimeDelta::seconds(30));
    decide(&setup, publish_query(&setup.camera, secret(3).as_str())).await;
    assert_eq!(rejections(&setup).len(), 1);

    setup.repository.add_event(StreamEvent::started(
        setup.camera.company_id(),
        setup.camera.id(),
        Some("H264"),
        false,
        None,
        setup.clock.now(),
    ));
    setup.clock.advance(TimeDelta::seconds(20));
    decide(&setup, publish_query(&setup.camera, secret(2).as_str())).await;
    assert_eq!(rejections(&setup).len(), 1);

    setup.clock.advance(TimeDelta::seconds(11));
    decide(&setup, publish_query(&setup.camera, secret(2).as_str())).await;
    assert_eq!(rejections(&setup).len(), 2);
}

#[tokio::test]
async fn an_invalid_credential_within_the_minute_does_not_suppress_a_camera_removed() {
    let setup = remove_camera(&setup());

    decide(&setup, publish_query(&setup.camera, secret(2).as_str())).await;
    setup.clock.advance(TimeDelta::seconds(5));
    decide(&setup, publish_query(&setup.camera, secret(1).as_str())).await;

    let reasons: Vec<StreamEventReason> = rejections(&setup)
        .into_iter()
        .map(|(reason, _)| reason)
        .collect();
    assert_eq!(
        reasons,
        vec![
            StreamEventReason::InvalidCredential,
            StreamEventReason::CameraRemoved
        ]
    );
}

#[tokio::test]
async fn row_6_the_remuxer_publishes_the_live_path_from_loopback_with_its_secret() {
    let setup = setup();
    let path = format!("cam/{}", setup.camera.id());

    for ip in ["127.0.0.1", "::1"] {
        assert_eq!(
            decide(&setup, remux("publish", path.clone(), REMUX_SECRET, ip)).await,
            allowed()
        );
    }
}

#[tokio::test]
async fn row_6_the_remuxer_without_its_secret_or_off_loopback_is_refused() {
    let setup = setup();
    let path = format!("cam/{}", setup.camera.id());

    assert_eq!(
        decide(&setup, remux("publish", path.clone(), "wrong", "127.0.0.1")).await,
        MediaDecision::Forbidden
    );
    assert_eq!(
        decide(
            &setup,
            remux("publish", path.clone(), REMUX_SECRET, "172.18.0.3")
        )
        .await,
        MediaDecision::Forbidden
    );
    assert_eq!(
        decide(
            &setup,
            remux("publish", path.clone(), REMUX_SECRET, "127.0.0.2")
        )
        .await,
        MediaDecision::Forbidden
    );
    let anonymous = AuthorizeMediaRequest {
        ip: "127.0.0.1".to_string(),
        action: "publish".to_string(),
        path,
        protocol: "rtsp".to_string(),
        ..AuthorizeMediaRequest::default()
    };
    assert_eq!(decide(&setup, anonymous).await, MediaDecision::Unauthorized);
}

#[tokio::test]
async fn row_6_the_remuxer_cannot_publish_a_removed_camera() {
    let setup = remove_camera(&setup());

    assert_eq!(
        decide(
            &setup,
            remux(
                "publish",
                format!("cam/{}", setup.camera.id()),
                REMUX_SECRET,
                "127.0.0.1"
            )
        )
        .await,
        MediaDecision::Forbidden
    );
}

#[tokio::test]
async fn row_7_anything_else_is_refused_without_an_event() {
    let setup = setup();
    let id = setup.camera.id();
    let mut over_rtsp = publish_query(&setup.camera, secret(1).as_str());
    over_rtsp.protocol = "rtsp".to_string();
    let mut live_over_rtmp = publish_query(&setup.camera, secret(1).as_str());
    live_over_rtmp.path = format!("cam/{id}");
    let mut unknown = publish_query(&setup.camera, secret(1).as_str());
    unknown.path = format!("in/{}", Uuid::now_v7());
    let mut other_path = publish_query(&setup.camera, secret(1).as_str());
    other_path.path = "live/test".to_string();
    let mut srt = publish_query(&setup.camera, secret(1).as_str());
    srt.protocol = "srt".to_string();

    for request in [over_rtsp, live_over_rtmp, unknown, other_path, srt] {
        assert_eq!(decide(&setup, request).await, MediaDecision::Forbidden);
    }
    assert!(setup.repository.events().is_empty());
}

#[tokio::test]
async fn row_8_a_valid_viewer_token_reads_for_15_minutes_over_webrtc_and_hls() {
    let setup = setup();
    let token = token_for(&setup, setup.camera.id(), setup.camera.company_id());
    let expected = MediaDecision::Allow {
        expire_at: Some(setup.clock.now() + TimeDelta::minutes(15)),
    };

    assert_eq!(
        decide(&setup, viewer(setup.camera.id(), &token, "webrtc")).await,
        expected
    );
    assert_eq!(
        decide(&setup, viewer(setup.camera.id(), &token, "hls")).await,
        expected
    );
    let mut in_query = viewer(setup.camera.id(), "", "hls");
    in_query.query = format!("vt={token}");
    assert_eq!(decide(&setup, in_query).await, expected);
}

#[tokio::test]
async fn row_9_a_missing_expired_forged_or_foreign_token_is_refused() {
    let setup = setup();
    let id = setup.camera.id();
    let company_id = setup.camera.company_id();
    let other_company = token_for(&setup, id, Uuid::now_v7());
    let other_camera = token_for(&setup, Uuid::now_v7(), company_id);
    let forged = ViewerKey::new(&[7; 32]).unwrap().sign(&ViewerClaims::read(
        id,
        company_id,
        Uuid::now_v7(),
        setup.clock.now(),
    ));
    let mut playback_claims = ViewerClaims::read(id, company_id, Uuid::now_v7(), setup.clock.now());
    playback_claims.action = "playback".to_string();
    let other_action = viewer_key().sign(&playback_claims);
    let valid = token_for(&setup, id, company_id);

    for token in [
        "",
        "v1.x.y",
        forged.as_str(),
        other_company.as_str(),
        other_camera.as_str(),
        other_action.as_str(),
    ] {
        assert_eq!(
            decide(&setup, viewer(id, token, "webrtc")).await,
            MediaDecision::Forbidden,
            "{token}"
        );
    }

    setup.clock.advance(TimeDelta::seconds(66));
    assert_eq!(
        decide(&setup, viewer(id, &valid, "webrtc")).await,
        MediaDecision::Forbidden
    );
}

#[tokio::test]
async fn row_9_a_removed_camera_is_not_read_even_with_a_valid_token() {
    let setup = remove_camera(&setup());
    let token = token_for(&setup, setup.camera.id(), setup.camera.company_id());

    assert_eq!(
        decide(&setup, viewer(setup.camera.id(), &token, "webrtc")).await,
        MediaDecision::Forbidden
    );
}

#[tokio::test]
async fn row_9_company_a_token_is_refused_for_company_b_camera() {
    let setup = setup();
    let company_a = Uuid::now_v7();
    let token = token_for(&setup, setup.camera.id(), company_a);

    assert_eq!(
        decide(&setup, viewer(setup.camera.id(), &token, "hls")).await,
        MediaDecision::Forbidden
    );
}

fn internal(camera_id: Uuid, password: &str, ip: &str, protocol: &str) -> AuthorizeMediaRequest {
    AuthorizeMediaRequest {
        user: "detector".to_string(),
        password: password.to_string(),
        ip: ip.to_string(),
        action: "read".to_string(),
        path: format!("cam/{camera_id}"),
        protocol: protocol.to_string(),
        ..AuthorizeMediaRequest::default()
    }
}

#[tokio::test]
async fn row_10_the_enabled_internal_reader_reads_from_its_address() {
    let setup = setup_with(Some(reader()));

    for protocol in ["rtsp", "rtmp"] {
        assert_eq!(
            decide(
                &setup,
                internal(setup.camera.id(), READER_TOKEN, READER_IP, protocol)
            )
            .await,
            allowed()
        );
    }
}

#[tokio::test]
async fn row_11_the_internal_reader_is_refused_disabled_outside_or_with_a_wrong_token() {
    let disabled = setup();
    assert_eq!(
        decide(
            &disabled,
            internal(disabled.camera.id(), READER_TOKEN, READER_IP, "rtsp")
        )
        .await,
        MediaDecision::Forbidden
    );

    let enabled = setup_with(Some(reader()));
    let id = enabled.camera.id();
    assert_eq!(
        decide(&enabled, internal(id, READER_TOKEN, "172.20.0.10", "rtsp")).await,
        MediaDecision::Forbidden
    );
    assert_eq!(
        decide(&enabled, internal(id, "wrong", READER_IP, "rtsp")).await,
        MediaDecision::Forbidden
    );
    assert_eq!(
        decide(
            &enabled,
            remux("read", format!("cam/{id}"), REMUX_SECRET, "127.0.0.1")
        )
        .await,
        MediaDecision::Forbidden
    );
    let mut anonymous = internal(id, "", READER_IP, "rtsp");
    anonymous.user = String::new();
    assert_eq!(
        decide(&enabled, anonymous).await,
        MediaDecision::Unauthorized
    );
}

#[tokio::test]
async fn row_12_the_remuxer_reads_the_ingest_path_in_both_forms() {
    let setup = setup();
    let id = setup.camera.id();

    assert_eq!(
        decide(
            &setup,
            remux("read", format!("in/{id}"), REMUX_SECRET, "127.0.0.1")
        )
        .await,
        allowed()
    );
    assert_eq!(
        decide(
            &setup,
            remux(
                "read",
                format!("in/{id}/{}", secret(1).as_str()),
                REMUX_SECRET,
                "::1"
            )
        )
        .await,
        allowed()
    );
    assert_eq!(
        decide(
            &setup,
            remux("read", format!("in/{id}"), "wrong", "127.0.0.1")
        )
        .await,
        MediaDecision::Forbidden
    );
    assert_eq!(
        decide(
            &setup,
            remux("read", format!("in/{id}"), REMUX_SECRET, "10.0.0.5")
        )
        .await,
        MediaDecision::Forbidden
    );
}

#[tokio::test]
async fn row_12a_anyone_else_reading_the_ingest_path_is_refused() {
    let setup_ = setup_with(Some(reader()));
    let id = setup_.camera.id();
    let token = token_for(&setup_, id, setup_.camera.company_id());
    let mut viewer_on_ingest = viewer(id, &token, "webrtc");
    viewer_on_ingest.path = format!("in/{id}");
    let mut reader_on_ingest = internal(id, READER_TOKEN, READER_IP, "rtsp");
    reader_on_ingest.path = format!("in/{id}");
    let mut remux_over_rtmp = remux("read", format!("in/{id}"), REMUX_SECRET, "127.0.0.1");
    remux_over_rtmp.protocol = "rtmp".to_string();

    assert_eq!(
        decide(&setup_, viewer_on_ingest).await,
        MediaDecision::Forbidden
    );
    assert_eq!(
        decide(&setup_, reader_on_ingest).await,
        MediaDecision::Forbidden
    );
    assert_eq!(
        decide(&setup_, remux_over_rtmp).await,
        MediaDecision::Forbidden
    );
}

#[tokio::test]
async fn rows_13_15_16_playback_api_metrics_and_anything_else_are_refused() {
    let setup = setup();
    let token = token_for(&setup, setup.camera.id(), setup.camera.company_id());

    for action in ["playback", "api", "metrics", "pprof", "", "other"] {
        let mut request = viewer(setup.camera.id(), &token, "hls");
        request.action = action.to_string();
        assert_eq!(
            decide(&setup, request).await,
            MediaDecision::Forbidden,
            "{action}"
        );
    }
}

#[test]
fn debug_of_the_request_hides_password_token_query_and_path() {
    let secret_text = secret(1).as_str().to_string();
    let request = AuthorizeMediaRequest {
        password: secret_text.clone(),
        token: "v1.payload.signature".to_string(),
        path: format!("in/{}/{secret_text}", Uuid::now_v7()),
        query: format!("pass={secret_text}"),
        ..AuthorizeMediaRequest::default()
    };
    let debug = format!("{request:?}");

    assert!(!debug.contains(&secret_text));
    assert!(!debug.contains("payload"));
}

#[test]
fn debug_of_the_request_hides_the_remote_ip() {
    let request = AuthorizeMediaRequest {
        ip: "198.51.100.20".to_string(),
        ..AuthorizeMediaRequest::default()
    };
    let debug = format!("{request:?}");

    assert!(!debug.contains("198.51.100.20"));
    assert!(debug.contains("[redacted]"));
}

#[tokio::test]
async fn row_4_the_path_form_of_a_removed_camera_is_refused_as_camera_removed() {
    let setup = remove_camera(&setup());
    let id = setup.camera.id();

    assert_eq!(
        decide(&setup, publish_path(&setup.camera, secret(1).as_str())).await,
        MediaDecision::Forbidden
    );
    assert_eq!(
        decide(&setup, publish_path(&setup.camera, secret(2).as_str())).await,
        MediaDecision::Forbidden
    );
    let events = setup.repository.events();
    assert_eq!(events.len(), 2);
    assert!(events.iter().all(|event| event.camera_id() == id
        && event.company_id() == setup.camera.company_id()
        && event.remote_ip() == Some(CAMERA_IP)));
    assert_eq!(events[0].reason(), Some(StreamEventReason::CameraRemoved));
    assert_eq!(
        events[1].reason(),
        Some(StreamEventReason::InvalidCredential)
    );
}

#[tokio::test]
async fn row_3_a_path_secret_of_the_right_shape_but_wrong_is_403_and_recorded() {
    let setup = setup();

    assert_eq!(
        decide(&setup, publish_path(&setup.camera, secret(2).as_str())).await,
        MediaDecision::Forbidden
    );
    assert_eq!(
        rejections(&setup),
        vec![(
            StreamEventReason::InvalidCredential,
            Some(CAMERA_IP.to_string())
        )]
    );
}

#[tokio::test]
async fn row_5_the_codec_cooldown_also_blocks_the_path_form() {
    let setup = setup();
    setup.repository.add_event(
        StreamEvent::rejected(
            setup.camera.company_id(),
            setup.camera.id(),
            StreamEventReason::CodecNotSupported,
            Some("H265"),
            None,
            setup.clock.now() - TimeDelta::seconds(10),
        )
        .unwrap(),
    );

    assert_eq!(
        decide(&setup, publish_path(&setup.camera, secret(1).as_str())).await,
        MediaDecision::Forbidden
    );
    assert_eq!(setup.repository.events().len(), 1);
}

#[tokio::test]
async fn row_6_the_remuxer_cannot_publish_an_unknown_camera_and_no_credential_is_401() {
    let setup = setup();
    let unknown = format!("cam/{}", Uuid::now_v7());

    assert_eq!(
        decide(
            &setup,
            remux("publish", unknown.clone(), REMUX_SECRET, "127.0.0.1")
        )
        .await,
        MediaDecision::Forbidden
    );
    let mut anonymous = remux("publish", unknown, "", "127.0.0.1");
    anonymous.user = String::new();
    assert_eq!(decide(&setup, anonymous).await, MediaDecision::Unauthorized);
    assert!(setup.repository.events().is_empty());
}

#[tokio::test]
async fn row_6_the_remuxer_cannot_publish_the_ingest_path_nor_over_another_protocol() {
    let setup = setup();
    let id = setup.camera.id();
    let mut over_rtmp = remux("publish", format!("cam/{id}"), REMUX_SECRET, "127.0.0.1");
    over_rtmp.protocol = "rtmp".to_string();

    assert_eq!(
        decide(
            &setup,
            remux("publish", format!("in/{id}"), REMUX_SECRET, "127.0.0.1")
        )
        .await,
        MediaDecision::Forbidden
    );
    assert_eq!(decide(&setup, over_rtmp).await, MediaDecision::Forbidden);
    assert!(setup.repository.events().is_empty());
}

#[tokio::test]
async fn row_8_the_session_ends_15_minutes_after_the_check_not_after_the_token() {
    let setup = setup();
    let token = token_for(&setup, setup.camera.id(), setup.camera.company_id());
    setup.clock.advance(TimeDelta::seconds(40));

    assert_eq!(
        decide(&setup, viewer(setup.camera.id(), &token, "hls")).await,
        MediaDecision::Allow {
            expire_at: Some(setup.clock.now() + TimeDelta::minutes(15))
        }
    );
}

#[tokio::test]
async fn row_11_a_valid_viewer_token_does_not_read_over_rtsp_or_rtmp() {
    let setup = setup_with(Some(reader()));
    let id = setup.camera.id();
    let token = token_for(&setup, id, setup.camera.company_id());

    for protocol in ["rtsp", "rtmp", "srt"] {
        assert_eq!(
            decide(&setup, viewer(id, &token, protocol)).await,
            MediaDecision::Forbidden,
            "{protocol}"
        );
    }
}

#[tokio::test]
async fn a_rejection_is_recorded_for_the_camera_company_with_a_system_actor_and_no_secret() {
    let setup = setup();
    let request = Caller::system(Some(Uuid::now_v7()));

    setup
        .usecase
        .handle(&request, publish_query(&setup.camera, secret(2).as_str()))
        .await
        .unwrap();

    let actions = setup.repository.actions();
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].company_id, Some(setup.camera.company_id()));
    let json = serde_json::to_string(&actions[0]).unwrap();
    for leaked in [
        secret(1).as_str(),
        secret(2).as_str(),
        secret(1).hash().as_str(),
        CAMERA_IP,
    ] {
        assert!(!json.contains(leaked), "{leaked}");
    }
}
