//! Offline judge. No IPC or access to the player while a run is active.

use arena_replay::Verified;
use arena_results::Verdict;

/// Return the earliest matching post-input frame, even when play continued.
pub fn judge(run: &Verified<'_>, goal: impl Fn(&[u8]) -> bool) -> Verdict {
    for row in run.frames() {
        if goal(row.after.ram.as_slice()) {
            return Verdict::Cleared {
                boundary: row.after.boundary,
                elapsed_us: row.elapsed_us,
            };
        }
    }
    Verdict::Unfinished
}

/// This rule belongs exclusively to the original RAE diagnostic program.
pub fn diagnostic(run: &Verified<'_>) -> Verdict {
    judge(run, |ram| ram[0x42] >= 6)
}

/// Only valid for the public CHALLENGE/1 and LAB/1 profiles in the pinned NES host.
/// The runner binds the host identity before either pass.
pub fn challenge(run: &Verified<'_>, id: u8) -> Verdict {
    let offset = 0x80 + 3 * usize::from(id >> 3);
    judge(run, |ram| ram[offset] >= 6)
}

/// Only the judge knows the state address of the public QUEST/1 fixture.
pub fn quest(run: &Verified<'_>, id: u8) -> Verdict {
    let offset = 8 + usize::from(id % 16);
    judge(run, |ram| ram[offset] == 11)
}

/// The completion icon is meaningful only for these exact public cartridges.
/// Unknown files are unscored even when they show the same graphic.
pub fn field_profile(sha: &str) -> Option<&'static str> {
    match sha {
        "7acf363a6a1561892509f3c96f277442b84ae420b039e9702436aac9df7b94c2" => Some("Dock 37"),
        "c40912f62cc06e8235ff0111a1941a6366fb52c2c51ee91d9a2b2f3a944c0d13" => Some("Pulse 37"),
        "b226e493abff8e2b6d10e7116dcb2ebf88a14687e2dc22f46c30a4cce7c6db74" => Some("Relay 37"),
        "77d512dc902fa45080a6df60e54103d6801d637ecd4e4327973d326d7af6b21b" => Some("Relay 165"),
        "516649e49e594f74a001f9f4956c148d6567d3cdd600fdf4bef734eb2859a4bd" => Some("Duet 37"),
        "51ad7290b40ce5896e8cd7e18f5ac238abb9342d05af69f4f2dac512d7f4ef0e" => Some("Duet 47"),
        "a96635d4d36cf7661bbd79ae3ef1c69fb4b072a4bb69515312380c5407329203" => Some("Duet 101"),
        "47229a242abc0a0e2f1a35ac04a3b35cc6bed2362e54aa2141d40f5ca1fbc1fd" => Some("Duet 202"),
        "0ec997697f13c3daa52a914d7b81363d1debe7c54d7ad7a2c9b5e9b6bb583802" => Some("Tempo 101"),
        "246f93d9ac35066165e44426c929072bd9bcd8c942bba9050ffe094a9e95d802" => Some("Tempo 37"),
        "963b499ca5ac0201be0b78e62bf230629adc7f7da2e4990d0cb9868d181695c1" => Some("Tempo 47"),
        "a0fd124cb806643792d3fb4683a9f5a0286de9358753813a075737415dbac99b" => Some("Weave 101"),
        "957151ed11f1a9a97deffad85149bd5f67883a9155f92a63aeddb2ad31b5c7d4" => Some("Weave 202"),
        "fb6a3b784c598960589f603695544907f7d22b17dfff939fadb46a2ee4ec4b09" => Some("Weave 37"),
        "a85122a1549e86a80f7d2f3a059586345eaaf0c3aca13c860c4d1b3fd01603de" => Some("Weave 47"),
        _ => None,
    }
}

pub fn field_marker(sha: &str, pixels: &[u8]) -> Option<bool> {
    field_profile(sha)?;
    if pixels.len() != 256 * 240 {
        return None;
    }
    Some((0..8).all(|y| {
        (0..8).all(|x| {
            let white = x == 0 || x == 7 || y == 0 || y == 7 || x == y || x + y == 7;
            pixels[(29 + y) * 256 + 200 + x] == if white { 48 } else { 42 }
        })
    }))
}

#[test]
fn a_similar_picture_cannot_score_an_unknown_file() {
    let mut frame = vec![0; 256 * 240];
    frame[29 * 256 + 200] = 48;
    let sha = "7acf363a6a1561892509f3c96f277442b84ae420b039e9702436aac9df7b94c2";
    assert_eq!(field_marker("other", &frame), None);
    assert_eq!(field_marker(sha, &frame), Some(false));
    assert_eq!(field_marker(sha, &[]), None);
}
