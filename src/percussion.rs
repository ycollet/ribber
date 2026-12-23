use crate::engine::Instrument;
use std::f64::consts::TAU;

pub(crate) fn sample(
    instrument: Instrument,
    age: f64,
    rate: f64,
    noise: f64,
    phase: &mut f64,
    previous_noise: &mut f64,
) -> f64 {
    match instrument {
        Instrument::Kick => {
            *phase = (*phase + (45.0 + 130.0 * (-age * 35.0).exp()) / rate) % 1.0;
            (*phase * TAU).sin()
        }
        Instrument::Snare => {
            *phase = (*phase + 180.0 / rate) % 1.0;
            noise * 0.7 + (*phase * TAU).sin() * 0.3
        }
        Instrument::Hat | Instrument::Clap => {
            let high = (noise - *previous_noise) * 0.5;
            *previous_noise = noise;
            if matches!(instrument, Instrument::Hat) {
                return high;
            }
            let bursts = (0..3)
                .map(|index| {
                    let elapsed = age - f64::from(index) * 0.012;
                    if elapsed >= 0.0 {
                        (-elapsed * 170.0).exp()
                    } else {
                        0.0
                    }
                })
                .sum::<f64>();
            high * (bursts + 0.3 * (-age * 18.0).exp()) / 1.3
        }
        Instrument::Clave => {
            *phase = (*phase + 2500.0_f64.min(rate * 0.35) / rate) % 1.0;
            (*phase * TAU).sin() * (-age * 35.0).exp()
        }
        Instrument::Cowbell => {
            *phase = (*phase + 540.0 / rate) % 1.0;
            (((*phase * TAU).sin() * 3.0).tanh() + ((age * 800.0 * TAU).sin() * 3.0).tanh())
                * 0.5
                * (-age * 9.0).exp()
        }
        _ => unreachable!("validated percussion model"),
    }
}
