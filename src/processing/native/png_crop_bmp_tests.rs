use super::*;
use crate::request::{self, Config};
use std::cell::Cell;

thread_local! {
    /// Leaves the request to the general pipeline, to compare with it.
    pub(super) static GENERAL: Cell<bool> = const { Cell::new(false) };
}

fn request(options: &str) -> Request {
    request::parse(
        &format!("/unsafe/{options}/plain/local:///fixture.png@bmp"),
        &Config::unsafe_local(),
    )
    .unwrap()
}

fn source(width: usize, height: usize, bands: usize) -> Vec<u8> {
    let pixels: Vec<u8> = (0..width * height * bands)
        .map(|i| (i * 7 + i / 5 + i / (width * bands) * 13) as u8)
        .collect();
    crate::png_encode::encode_pixels(width, height, pixels, bands)
        .unwrap()
        .as_slice()
        .to_vec()
}

fn general(data: &[u8], r: &Request) -> Result<NativeResult, Error> {
    GENERAL.set(true);
    let result = super::super::engine::process(data.to_vec(), r, &[]);
    GENERAL.set(false);
    result
}

#[test]
fn plain_crops_equal_the_general_pipeline_byte_for_byte() {
    for (bands, [width, height]) in [(3, [701, 523]), (4, [613, 451])] {
        let data = source(width, height, bands);
        for options in [
            "c:300:200:nowe",
            "c:301:199:soea",
            "c:123:77:ce",
            "c:1:1:so",
            "c:0.5:0.4:we",
            "c:200:100:noea:10:20",
            "c:280:400:ea",
            "g:so/c:97:211",
        ] {
            let r = request(options);
            let direct = try_process(&data, &r, &[])
                .unwrap()
                .unwrap_or_else(|| panic!("{options} is a plain crop"));
            let expected = general(&data, &r).unwrap();
            assert_eq!(direct.dimensions, expected.dimensions, "{options}");
            assert_eq!(direct.origin, expected.origin, "{options}");
            assert!(direct.format == expected.format);
            assert!(direct.body == expected.body, "{bands} bands, {options}");
        }
    }
}

#[test]
fn requests_with_more_than_a_crop_stay_with_the_general_pipeline() {
    let data = source(701, 523, 3);
    for options in [
        "c:300:200:nowe/rs:fit:100:100",
        "c:300:200:nowe/rot:180",
        "c:300:200:nowe/fl:1:0",
        "c:300:200:nowe/bl:2",
        "c:300:200:nowe/pd:4",
        "c:300:200:nowe/dpr:2",
        "c:700:500:nowe",
        "rot:180",
    ] {
        assert!(
            try_process(&data, &request(options), &[])
                .unwrap()
                .is_none(),
            "{options}"
        );
    }
    let png = request::parse(
        "/unsafe/c:300:200:nowe/plain/local:///fixture.png@png",
        &Config::unsafe_local(),
    )
    .unwrap();
    assert!(try_process(&data, &png, &[]).unwrap().is_none());
    // Small sources, gray and indexed rasters keep their own readers.
    for (bands, [width, height]) in [(3, [64, 64]), (1, [1201, 1009]), (2, [901, 701])] {
        let data = source(width, height, bands);
        assert!(try_process(&data, &request("c:20:20:nowe"), &[])
            .unwrap()
            .is_none());
    }
}

#[test]
fn a_damaged_source_is_refused_whatever_the_crop_and_however_often() {
    let mut data = source(701, 523, 3);
    let r = request("c:10:10:nowe");
    let sound = try_process(&data, &r, &[]).unwrap().unwrap();
    assert_eq!(sound.dimensions, [10, 10]);
    // Twice: the second read stops under the crop, with the same answer.
    assert!(try_process(&data, &r, &[]).unwrap().unwrap().body == sound.body);
    let last = data.len() - 20;
    data[last] ^= 0x40;
    for _ in 0..2 {
        assert!(try_process(&data, &r, &[]).is_err());
    }
}
