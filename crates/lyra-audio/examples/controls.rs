//! Drives the player controls for tests/monitor.py, against an isolated PipeWire.
//!
//! controls --list
//! controls [--target NODE] [--volume V] [--eq PREAMP,B1..B10] [--at SECS ACTION]... FILE
//!
//! ACTION: volume=V | eq=PREAMP,B1..B10 | eq=off | pause | resume | stop
use lyra_audio::{Equalizer, Output, Player, PlayerState, output_devices};
use std::time::{Duration, Instant};

fn equalizer(spec: &str) -> Result<Option<Equalizer>, String> {
    if spec == "off" {
        return Ok(None);
    }
    let values: Vec<f32> = spec
        .split(',')
        .map(|v| v.parse().map_err(|_| format!("bad gain {v}")))
        .collect::<Result<_, _>>()?;
    let [preamp, bands @ ..] = values.as_slice() else {
        return Err("empty equalizer".into());
    };
    Ok(Some(Equalizer {
        preamp_db: *preamp,
        bands_db: bands.try_into().map_err(|_| "expected 11 gains")?,
    }))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let mut args = std::env::args().skip(1);
    let mut output = Output::default();
    let mut actions = Vec::new();
    let mut file = None;
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or("missing value");
        match arg.as_str() {
            "--list" => {
                for d in output_devices()? {
                    let default = if d.is_default { "\tdefault" } else { "" };
                    println!("{}\t{}{default}", d.node_name, d.description);
                }
                return Ok(());
            }
            "--target" => output.target = Some(value()?),
            "--volume" => output.volume = value()?.parse()?,
            "--eq" => output.equalizer = equalizer(&value()?)?,
            "--at" => {
                let at: f64 = value()?.parse()?;
                actions.push((Duration::from_secs_f64(at), value()?));
            }
            _ => file = Some(arg),
        }
    }
    let player = Player::open(file.ok_or("missing file")?, output)?;
    let start = Instant::now();
    actions.sort_by_key(|(at, _)| *at);
    let mut actions = actions.into_iter().peekable();
    let mut last = None;
    loop {
        while let Some((_, action)) = actions.next_if(|(at, _)| start.elapsed() >= *at) {
            let position = player.position_frames();
            match action.split_once('=') {
                Some(("volume", v)) => player.set_volume(v.parse()?),
                Some(("eq", spec)) => player.set_equalizer(equalizer(spec)?),
                None if action == "pause" => player.pause(),
                None if action == "resume" => player.resume(),
                None if action == "stop" => player.stop(),
                _ => return Err(format!("unknown action {action}").into()),
            }
            println!("action {action} at {position}");
        }
        let state = player.state();
        if last.as_ref() != Some(&state) {
            println!("state {state:?} at {}", player.position_frames());
            if let Some(reason) = player.disconnected_output() {
                println!("disconnected {reason}");
            }
            last = Some(state.clone());
        }
        match state {
            PlayerState::Finished => break,
            PlayerState::Failed(e) => return Err(e.into()),
            _ => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    println!("frames {}", player.wait()?);
    Ok(())
}
