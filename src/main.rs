use std::io::{self, BufRead};
use std::iter::Iterator;
use std::process::{Command, Stdio};
use std::env;

mod xdo_handler;

fn main() {
    let args: Vec<String> = env::args().collect();
    let acceleration: f32;
    if args.len() > 1 {
        acceleration = args[1].parse::<f32>().unwrap_or(1.0);
    } else {
        acceleration = 1.0;
    }

    let output = Command::new("stdbuf")
        .arg("-o0")
        .arg("libinput")
        .arg("debug-events")
        .stdout(Stdio::piped())
        .spawn()
        .expect("can not exec libinput")
        .stdout
        .expect("libinput has no stdout");

    let mut xdo_handler = xdo_handler::start_handler();

    let mut xsum: f32 = 0.0;
    let mut ysum: f32 = 0.0;

    for line in io::BufReader::new(output).lines() {
        let line = line.unwrap();
        if line.contains("GESTURE_") {
            // Older libinput:
            //   event10  GESTURE_SWIPE_UPDATE +3.769s	4  0.25/ 0.48 ( 0.95/ 1.85 unaccelerated)
            // Newer libinput adds a repeated-event counter after the action:
            //   event8  GESTURE_SWIPE_UPDATE  2  +87.009s  3  0.70/ 0.35 ( 0.70/ 0.35 unaccelerated)
            let tokens: Vec<&str> = line.split_whitespace().collect();
            let action_idx = match tokens.iter().position(|t| t.starts_with("GESTURE_")) {
                Some(idx) => idx,
                None => {
                    xdo_handler.mouse_up(1);
                    continue;
                }
            };
            let action = tokens[action_idx];

            // Skip optional event counter (digits only), then the timestamp (+86.995s).
            let mut idx = action_idx + 1;
            if tokens.get(idx).map_or(false, |t| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit())) {
                idx += 1;
            }
            if tokens.get(idx).map_or(false, |t| t.starts_with('+')) {
                idx += 1;
            }

            let finger = *tokens.get(idx).unwrap_or(&"");
            if finger != "3" && !action.starts_with("GESTURE_HOLD") {
                xdo_handler.mouse_up(1);
                continue;
            }
            let cancelled = tokens[idx..].iter().any(|t| *t == "cancelled");

            // Coordinates are printed with "%5.2f/%5.2f": positive values get a
            // leading pad space ("0.70/ 0.35"), negative ones do not ("0.70/-0.35").
            // So the delta may span one or two whitespace tokens; collect until the
            // "(...)" unaccelerated section and split on '/'.
            let mut coord_end = idx + 1;
            while coord_end < tokens.len()
                && !tokens[coord_end].starts_with('(')
                && tokens[coord_end] != "cancelled"
            {
                coord_end += 1;
            }
            let coords = tokens[idx + 1..coord_end].join(" ");
            let mut coords_split = coords.splitn(2, '/');
            let x_val = coords_split
                .next()
                .and_then(|v| v.trim().parse::<f32>().ok());
            let y_val = coords_split
                .next()
                .and_then(|v| v.trim().parse::<f32>().ok());

            match action {
                "GESTURE_SWIPE_BEGIN" => {
                    xsum = 0.0;
                    ysum = 0.0;
                    xdo_handler.mouse_down(1);
                }
                "GESTURE_SWIPE_UPDATE" => {
                    let x = match x_val {
                        Some(v) => v,
                        None => continue,
                    };
                    let y = y_val.unwrap_or(0.0);
                    xsum += x * acceleration;
                    ysum += y * acceleration;
                    if xsum.abs() > 1.0 || ysum.abs() > 1.0 {
                        xdo_handler.move_mouse_relative(xsum as i32, ysum as i32);
                        xsum = 0.0;
                        ysum = 0.0;
                    }
                }
                "GESTURE_SWIPE_END" => {
                    xdo_handler.move_mouse_relative(xsum as i32, ysum as i32);
                    if cancelled {
                        xdo_handler.mouse_up(1);
                    } else {
                        xdo_handler.mouse_up_delay(1, 600);
                    }
                }
                "GESTURE_HOLD_BEGIN" => {
                    // Ignore
                }
                "GESTURE_HOLD_END" => {
                    // Ignore accidental holds when repositioning
                    if !cancelled {
                        xdo_handler.mouse_up(1);
                    }
                }
                _ => {
                    // GESTURE_PINCH_*,
                    xdo_handler.mouse_up(1);
                }
            }
        } else {
            xdo_handler.mouse_up(1);
        }
    }
}
