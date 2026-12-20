use crossterm::{
    cursor::MoveUp,
    queue,
    terminal::{Clear, ClearType},
};

use hardware_monitor::{CpuSample, GpuSample, MemorySample, Monitor, Snapshot};
use std::io::{self, BufWriter, IsTerminal, Write};

fn cpu_line(sample: CpuSample) -> String {
    let usage = sample
        .usage_percent
        .map_or_else(|| "--".to_owned(), |p| format!("{p:.0}"));
    let clock = sample
        .ghz
        .map_or_else(|| "--".to_owned(), |ghz| format!("{ghz:.2}"));
    let temperature = sample
        .temperature_c
        .map_or_else(|| "--".to_owned(), |t| format!("{t:.0}"));
    let watts = sample
        .power_w
        .map_or_else(|| "--".to_owned(), |w| format!("{w:.1}"));
    format!("CPU  {usage:>3}%   {temperature:>3}°C   {clock:>5} GHz   {watts:>5} W")
}

fn gpu_line(sample: &GpuSample) -> String {
    let usage = sample
        .usage_percent
        .map_or_else(|| "--".to_owned(), |p| p.to_string());
    let temperature = sample
        .temperature_c
        .map_or_else(|| "--".to_owned(), |t| t.to_string());
    let power = sample
        .power_w
        .map_or_else(|| "--".to_owned(), |w| format!("{w:.1}"));
    format!("GPU  {usage:>3}%   {temperature:>3}°C   {power:>5} W")
}

fn memory_line(label: &str, sample: Option<MemorySample>) -> String {
    let Some(sample) = sample else {
        return format!("{label:<4}   -- / -- GB");
    };
    let (used, total) = sample.gib_strings();
    format!("{label:<4} {used:>4} / {total} GB")
}

fn display_lines(snapshot: Snapshot) -> [String; 4] {
    [
        cpu_line(snapshot.cpu),
        gpu_line(&snapshot.gpu),
        memory_line("RAM", snapshot.ram),
        memory_line("VRAM", snapshot.gpu.vram),
    ]
}

fn main() -> io::Result<()> {
    let mut monitor = Monitor::new().map_err(io::Error::other)?;
    let stdout = io::stdout().lock();
    let interactive = stdout.is_terminal();
    let mut output = BufWriter::new(stdout);
    let mut redraw = false;
    loop {
        let lines = display_lines(monitor.next_snapshot());
        if redraw {
            queue!(output, MoveUp(lines.len() as u16))?;
        }
        for line in lines {
            if interactive {
                queue!(output, Clear(ClearType::CurrentLine))?;
            }
            writeln!(output, "{line}")?;
        }
        output.flush()?;
        redraw = interactive;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_columns_aligned_when_readings_are_missing() {
        let full = cpu_line(CpuSample {
            usage_percent: Some(100.0),
            ghz: Some(4.2),
            power_w: Some(24.1),
            temperature_c: Some(74.6),
        });
        let missing = cpu_line(CpuSample {
            usage_percent: None,
            ghz: None,
            power_w: None,
            temperature_c: None,
        });
        assert_eq!(full, "CPU  100%    75°C    4.20 GHz    24.1 W");
        assert_eq!(missing, "CPU   --%    --°C      -- GHz      -- W");
        assert_eq!(full.len(), missing.len());
    }

    #[test]
    fn formats_installed_and_fallback_capacity() {
        let gib = 1 << 30;
        let line = |total| {
            memory_line(
                "RAM",
                Some(MemorySample {
                    used: 9 * gib,
                    total,
                }),
            )
        };
        assert_eq!(line(16 * gib), "RAM   9.0 / 16 GB");
        assert_eq!(line(15 * gib + gib / 2), "RAM   9.0 / 15.5 GB");
        assert_eq!(memory_line("RAM", None), "RAM    -- / -- GB");
    }

    #[test]
    fn gpu_line_formats_power_and_keeps_missing_values_aligned() {
        let sample = GpuSample {
            usage_percent: Some(7),
            temperature_c: Some(53),
            power_w: Some(4.49),
            vram: None,
        };
        assert_eq!(gpu_line(&sample), "GPU    7%    53°C     4.5 W");
        assert_eq!(
            gpu_line(&GpuSample::default()),
            "GPU   --%    --°C      -- W"
        );
    }

    #[test]
    fn vram_uses_the_same_scale_as_ram() {
        let sample = MemorySample {
            used: 723 << 20,
            total: 4 << 30,
        };
        assert_eq!(memory_line("VRAM", Some(sample)), "VRAM  0.7 / 4 GB");
        assert_eq!(memory_line("VRAM", None), "VRAM   -- / -- GB");
    }

    #[test]
    fn one_snapshot_keeps_all_four_lines_when_a_sensor_is_missing() {
        let snapshot = Snapshot {
            view: Default::default(),
            second: Default::default(),
            throughput: Default::default(),
            laptop: Default::default(),
            cpu: CpuSample {
                usage_percent: Some(8.0),
                temperature_c: None,
                ghz: Some(3.2),
                power_w: Some(9.1),
            },
            gpu: GpuSample {
                usage_percent: Some(20),
                temperature_c: Some(50),
                power_w: Some(4.5),
                vram: Some(MemorySample {
                    used: 1 << 29,
                    total: 4 << 30,
                }),
            },
            ram: Some(MemorySample {
                used: 9 << 30,
                total: 16 << 30,
            }),
        };
        assert_eq!(
            display_lines(snapshot),
            [
                "CPU    8%    --°C    3.20 GHz     9.1 W",
                "GPU   20%    50°C     4.5 W",
                "RAM   9.0 / 16 GB",
                "VRAM  0.5 / 4 GB",
            ]
        );
    }
}
