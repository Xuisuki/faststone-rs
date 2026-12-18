use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};

/// Hard memory budget semaphore to prevent OOM / OS swap thrashing when decoding
/// tens of thousands of high-megapixel images in parallel.
pub struct MemoryBudget {
    max_bytes: usize,
    state: Mutex<usize>,
    cvar: Condvar,
    current_atomic: AtomicUsize,
}

pub struct MemoryPermit {
    budget: Arc<MemoryBudget>,
    bytes: usize,
}

impl MemoryBudget {
    pub fn new(max_bytes: usize) -> Arc<Self> {
        Arc::new(Self {
            max_bytes: max_bytes.max(64 * 1024 * 1024),
            state: Mutex::new(0),
            cvar: Condvar::new(),
            current_atomic: AtomicUsize::new(0),
        })
    }

    pub fn acquire(self: &Arc<Self>, requested: usize) -> MemoryPermit {
        // Clamp a single huge image to max_bytes so it can still make forward progress
        // once all other workers finish, avoiding deadlock.
        let bytes = requested.min(self.max_bytes).max(1);
        let mut used = self.state.lock().unwrap();
        while *used > 0 && *used + bytes > self.max_bytes {
            used = self.cvar.wait(used).unwrap();
        }
        *used += bytes;
        self.current_atomic.store(*used, Ordering::Relaxed);
        MemoryPermit {
            budget: Arc::clone(self),
            bytes,
        }
    }

    pub fn current_bytes(&self) -> usize {
        self.current_atomic.load(Ordering::Relaxed)
    }

    pub fn max_bytes(&self) -> usize {
        self.max_bytes
    }
}

impl Drop for MemoryPermit {
    fn drop(&mut self) {
        let mut used = self.budget.state.lock().unwrap();
        *used = used.saturating_sub(self.bytes);
        self.budget.current_atomic.store(*used, Ordering::Relaxed);
        self.budget.cvar.notify_all();
    }
}
