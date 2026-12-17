use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::models::{CpuUsage, SystemSample};

pub const HISTORY_DURATION: Duration = Duration::from_secs(300);
pub type SystemHistory = VecDeque<(Instant, Option<SystemSample>)>;

pub fn record(history: &mut SystemHistory, sampled_at: Instant, sample: SystemSample) {
    while history
        .front()
        .is_some_and(|(time, _)| sampled_at.duration_since(*time) > HISTORY_DURATION)
    {
        history.pop_front();
    }
    history.push_back((sampled_at, Some(sample)));
}

#[derive(Default)]
pub struct Trace {
    pub points: VecDeque<(Instant, Option<f64>)>,
    pub gap: bool,
}

impl Trace {
    pub fn push(&mut self, now: Instant, value: Option<f64>) {
        while self
            .points
            .front()
            .is_some_and(|(t, _)| now.duration_since(*t) > HISTORY_DURATION)
        {
            self.points.pop_front();
        }
        if self.gap {
            self.points.push_back((now, None));
            self.gap = false;
        }
        self.points.push_back((now, value));
    }
}

#[derive(Clone, Copy, Default)]
pub enum TimeRange {
    #[default]
    Minute,
    FiveMinutes,
}

impl TimeRange {
    fn duration(self) -> Duration {
        match self {
            Self::Minute => Duration::from_secs(60),
            Self::FiveMinutes => HISTORY_DURATION,
        }
    }
}

#[derive(Clone, Copy)]
pub enum Metric {
    Cpu,
    Memory,
}

#[derive(Default)]
pub struct PlotData {
    pub history: SystemHistory,
    pub range: TimeRange,
    pub memory_top: u64,
}

pub fn first_point(history: &SystemHistory, range: TimeRange) -> usize {
    let Some((now, _)) = history.back() else {
        return 0;
    };
    history
        .partition_point(|(time, _)| now.duration_since(*time) > range.duration())
        .saturating_sub(1)
}

pub fn plot_points(
    data: &PlotData,
    metric: Metric,
) -> impl Iterator<Item = Option<(f64, f64)>> + '_ {
    let now = data.history.back().map(|(time, _)| *time);
    let seconds = data.range.duration().as_secs_f64();
    data.history
        .iter()
        .skip(first_point(&data.history, data.range))
        .map(move |(time, sample)| {
            let age = now?.duration_since(*time).as_secs_f64();
            let sample = sample.as_ref()?;
            let level = match (metric, sample.cpu) {
                (Metric::Cpu, CpuUsage::Percent(percent)) => f64::from(percent) / 100.0,
                (Metric::Cpu, _) => return None,
                (Metric::Memory, _) if data.memory_top > 0 => {
                    sample.memory?.0 as f64 / data.memory_top as f64
                }
                (Metric::Memory, _) => return None,
            };
            Some((1.0 - age / seconds, level.clamp(0.0, 1.0)))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_history_and_breaks_after_pause() {
        let mut trace = Trace::default();
        let now = Instant::now();
        trace.push(now, Some(0.1));
        trace.gap = true;
        trace.push(
            now + HISTORY_DURATION + std::time::Duration::from_secs(1),
            Some(0.5),
        );
        assert_eq!(trace.points.len(), 2);
        assert_eq!(trace.points[0].1, None);
    }

    #[test]
    fn plots_timestamps_and_breaks_lines_for_missing_samples() {
        let start = Instant::now();
        let sample = |cpu, memory| Some(SystemSample { cpu, memory });
        let reading = sample(CpuUsage::Percent(25.0), Some((4, 8)));
        let history = [
            (0, reading),
            (25, reading),
            (76, reading),
            (82, None),
            (90, sample(CpuUsage::Collecting, Some((5, 8)))),
            (98, sample(CpuUsage::Percent(0.0), None)),
            (100, sample(CpuUsage::Percent(100.0), Some((6, 8)))),
        ]
        .into_iter()
        .map(|(seconds, sample)| (start + Duration::from_secs(seconds), sample))
        .collect();
        let mut data = PlotData {
            history,
            range: TimeRange::Minute,
            memory_top: 8,
        };

        let cpu: Vec<_> = plot_points(&data, Metric::Cpu).collect();
        assert_eq!(cpu.len(), 6);
        assert!(cpu[0].unwrap().0 < 0.0);
        assert_eq!(cpu[1], Some((0.6, 0.25)));
        assert_eq!((cpu[2], cpu[3]), (None, None));
        assert_eq!(cpu[5], Some((1.0, 1.0)));

        let memory: Vec<_> = plot_points(&data, Metric::Memory).collect();
        assert_eq!((memory[2], memory[4]), (None, None));
        assert_eq!(memory[3].unwrap().1, 0.625);
        assert_eq!(memory[5], Some((1.0, 0.75)));

        data.range = TimeRange::FiveMinutes;
        let cpu: Vec<_> = plot_points(&data, Metric::Cpu).collect();
        assert_eq!(cpu.len(), 7);
        assert!((cpu[0].unwrap().0 - 2.0 / 3.0).abs() < f64::EPSILON);
        assert_eq!(cpu[3], None);
    }
}
