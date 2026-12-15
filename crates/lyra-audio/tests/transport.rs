//! Opt in using a silent file and a dedicated PipeWire target.
use lyra_audio::{Output, Player};
use std::time::{Duration, Instant};
use std::{env, thread};

fn until(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while !ready() {
        assert!(Instant::now() < deadline, "playback did not advance");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
#[ignore = "requires LYRA_SILENT_FILE (at least 3 seconds) and LYRA_TEST_TARGET"]
fn transport_pauses_resumes_and_stops() {
    let path = env::var_os("LYRA_SILENT_FILE").unwrap();
    let options = Output {
        target: Some(env::var("LYRA_TEST_TARGET").unwrap()),
        ..Output::default()
    };
    let player = Player::open(path, options).unwrap();
    until(|| player.submitted_frames() > 0);
    player.pause();
    thread::sleep(Duration::from_millis(200));
    let paused = player.submitted_frames();
    thread::sleep(Duration::from_millis(150));
    assert_eq!(player.submitted_frames(), paused);
    player.resume();
    until(|| player.submitted_frames() > paused);
    player.stop();
    let rate = player.format.rate;
    assert!(player.wait().unwrap() < 3 * u64::from(rate));
}
