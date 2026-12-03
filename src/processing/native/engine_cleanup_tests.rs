use super::*;
#[test]
fn failed_native_request_clears_the_codec_thread_error_state() {
    initialize().unwrap();
    Vips::error_clear();
    let r = crate::request::parse(
        "/unsafe/plain/local:///broken.jpg@jpg",
        &crate::request::Config::unsafe_local(),
    )
    .unwrap();
    assert!(process(vec![0xff, 0xd8, 0, 0], &r, &[]).is_err());
    assert!(Vips::error_buffer().unwrap().is_empty());
}
