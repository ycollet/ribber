use super::{Instrument, LAYERS, NONE};

#[derive(Clone, Copy)]
struct Layer {
    zone: u16,
    position: f64,
    step: f64,
}
impl Default for Layer {
    fn default() -> Self {
        Self {
            zone: NONE,
            position: 0.0,
            step: 0.0,
        }
    }
}
#[derive(Clone, Copy, Default)]
pub(crate) struct Voice {
    layers: [Layer; LAYERS],
    frequency: f64,
    output_rate: f64,
}

impl Voice {
    pub fn trigger(&mut self, instrument: &Instrument, frequency: f64, velocity: f64) {
        self.frequency = 0.0;
        let key = (69.0 + 12.0 * (frequency / 440.0).log2())
            .round()
            .clamp(0.0, 127.0) as usize;
        let velocity = (velocity * 127.0).round().clamp(0.0, 127.0) as usize;
        self.layers = std::array::from_fn(|index| {
            let zone = instrument.choices[key * 128 + velocity][index];
            Layer {
                zone,
                step: 0.0,
                position: if zone == NONE {
                    0.0
                } else {
                    instrument.zones[zone as usize].start as f64
                },
            }
        });
    }
    pub fn sample(
        &mut self,
        instrument: &Instrument,
        output_rate: f64,
        frequency: f64,
        releasing: bool,
    ) -> Option<f64> {
        if frequency != self.frequency || output_rate != self.output_rate {
            let key = 69.0 + 12.0 * (frequency / 440.0).log2();
            for layer in &mut self.layers {
                if layer.zone != NONE {
                    let zone = instrument.zones[layer.zone as usize];
                    layer.step = zone.sample_rate / output_rate
                        * 2.0f64.powf(((key - zone.root) * zone.scale + zone.tune) / 1200.0);
                }
            }
            self.frequency = frequency;
            self.output_rate = output_rate;
        }
        let mut value = 0.0;
        let mut playing = false;
        for layer in &mut self.layers {
            if layer.zone == NONE {
                continue;
            }
            let zone = instrument.zones[layer.zone as usize];
            let looping = zone.mode == 1 || zone.mode == 3 && !releasing;
            if looping && layer.position >= zone.loop_end as f64 {
                layer.position = zone.loop_start as f64
                    + (layer.position - zone.loop_start as f64)
                        .rem_euclid((zone.loop_end - zone.loop_start) as f64);
            }
            if layer.position >= zone.end as f64 {
                layer.zone = NONE;
                continue;
            }
            let index = layer.position.floor() as usize;
            let next = if looping && index + 1 >= zone.loop_end {
                zone.loop_start
            } else {
                (index + 1).min(zone.end - 1)
            };
            let fraction = layer.position.fract();
            let samples = instrument.bank.font.get_wave_data();
            value += (f64::from(samples[index]) * (1.0 - fraction)
                + f64::from(samples[next]) * fraction)
                / 32768.0
                * zone.gain;
            layer.position += layer.step;
            playing = true;
        }
        playing.then_some(value)
    }
}

#[cfg(test)]
#[path = "playback_tests.rs"]
mod tests;
