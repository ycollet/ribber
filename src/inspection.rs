pub const CAPACITY: usize = 8;
pub const VALUES: usize = 41;
pub const VALID: u64 = 1 << 63;

#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub request: u64,
    pub values: [f64; VALUES],
    pub mask: u64,
    pub seconds: f64,
}
impl Default for Sample {
    fn default() -> Self {
        Self {
            request: 0,
            values: [0.0; VALUES],
            mask: 0,
            seconds: 0.0,
        }
    }
}
impl Sample {
    pub fn value(self, parameter: crate::engine::Parameter, effect: bool) -> Option<f64> {
        parameter.target_bounds(effect).ok()?;
        let index = parameter.index(effect);
        (self.mask & VALID != 0 && self.mask & (1 << index) != 0).then_some(self.values[index])
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Snapshot {
    pub samples: [Sample; CAPACITY],
}

#[derive(Clone, Copy, Debug)]
pub struct Request {
    pub request: u64,
    pub id: usize,
    pub effect: bool,
    pub invalid: bool,
}

impl Request {
    pub fn validate(self) -> Result<(), &'static str> {
        if !(1..=9_007_199_254_740_991).contains(&self.request)
            || self.id
                >= if self.effect {
                    crate::engine::MAX_EFFECTS
                } else {
                    crate::engine::MAX_SYNTHS
                }
        {
            return Err("Invalid native inspection request");
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct Bank {
    pub pending: [Option<Request>; CAPACITY],
    pub waiting: bool,
    snapshot: Snapshot,
    next: usize,
}

impl Bank {
    pub fn request(&mut self, request: Request) -> Result<(), &'static str> {
        request.validate()?;
        let slot = self
            .pending
            .iter_mut()
            .find(|slot| slot.is_none())
            .ok_or("At most eight native inspections may await capture")?;
        *slot = Some(request);
        self.waiting = true;
        Ok(())
    }
    pub fn invalidate(&mut self, id: usize, effect: bool) {
        for request in self.pending.iter_mut().flatten() {
            if request.id == id && request.effect == effect {
                request.invalid = true;
            }
        }
    }
    pub fn publish(&mut self, sample: Sample) {
        self.snapshot.samples[self.next] = sample;
        self.next = (self.next + 1) % CAPACITY;
    }
    pub fn snapshot(&self) -> Snapshot {
        self.snapshot
    }
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}
