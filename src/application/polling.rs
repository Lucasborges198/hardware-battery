use crate::ports::{DeviceSourcePort, PollContext, SourceBatch};
pub struct PollingService {
    sources: Vec<Box<dyn DeviceSourcePort>>,
    generation: u64,
}
impl PollingService {
    pub fn new() -> Self {
        Self {
            sources: Vec::new(),
            generation: 0,
        }
    }
    pub fn register(&mut self, s: Box<dyn DeviceSourcePort>) {
        self.sources.push(s);
    }
    pub fn source_count(&self) -> usize {
        self.sources.len()
    }
    pub fn poll(&mut self, now_ms: u64, budget_ms: u64) -> Vec<SourceBatch> {
        self.generation += 1;
        let ctx = PollContext {
            deadline_ms: now_ms.saturating_add(budget_ms),
            generation: self.generation,
        };
        self.sources.iter_mut().map(|s| s.poll(ctx)).collect()
    }
}

impl Default for PollingService {
    fn default() -> Self {
        Self::new()
    }
}
