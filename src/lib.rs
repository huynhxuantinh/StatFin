mod cpu;
mod gpu;
mod memory;
mod monitor;
#[cfg(windows)]
mod throughput;

pub use cpu::CpuSample;
pub use gpu::{GpuMode, GpuSample, GpuView};
pub use memory::MemorySample;
pub use monitor::{LaptopSample, Monitor, Snapshot, Throughput};

/// Bit positions in the persisted overlay selection (draw::ITEMS).
pub mod fields {
    pub const CPU_USAGE: u16 = 1;
    pub const CPU_TEMP: u16 = 1 << 1;
    pub const CLOCK: u16 = 1 << 2;
    pub const CPU_POWER: u16 = 1 << 3;
    pub const GPU_USAGE: u16 = 1 << 4;
    pub const GPU_TEMP: u16 = 1 << 5;
    pub const GPU_POWER: u16 = 1 << 6;
    pub const RAM: u16 = 1 << 7;
    pub const VRAM: u16 = 1 << 8;
    pub const BATTERY: u16 = 1 << 9;
    pub const CPU_FAN: u16 = 1 << 10;
    pub const GPU_FAN: u16 = 1 << 11;
    pub const READ: u16 = 1 << 12;
    pub const WRITE: u16 = 1 << 13;
    pub const DOWN: u16 = 1 << 14;
    pub const UP: u16 = 1 << 15;
    pub const GPU: u16 = GPU_USAGE | GPU_TEMP | GPU_POWER | VRAM;
    pub const FANS: u16 = CPU_FAN | GPU_FAN;
    pub const HELPER: u16 = CPU_TEMP | CPU_POWER | CPU_FAN | GPU_FAN | BATTERY;
}
