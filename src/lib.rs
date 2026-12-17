mod cpu;
mod gpu;
mod memory;
mod monitor;

pub use cpu::CpuSample;
pub use gpu::GpuSample;
pub use memory::MemorySample;
pub use monitor::{LaptopSample, Monitor, Snapshot};
