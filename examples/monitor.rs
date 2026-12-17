use gtk4::glib::DateTime;
use std::fs::{self, File};
use std::io::{self, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::{Duration, Instant};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
static STOP: AtomicI32 = AtomicI32::new(0);

unsafe extern "C" {
    fn signal(sig: i32, handler: extern "C" fn(i32)) -> usize;
}

extern "C" fn stop(sig: i32) {
    STOP.store(sig, Ordering::Relaxed);
}

fn find_app() -> Result<PathBuf> {
    let uid = fs::metadata("/proc/self")?.uid();
    let mut apps = fs::read_dir("/proc")?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|s| s.as_encoded_bytes().iter().all(u8::is_ascii_digit))
                && p.metadata().is_ok_and(|m| m.uid() == uid)
                && p.join("exe")
                    .read_link()
                    .is_ok_and(|path| path.ends_with("argivox"))
        });
    match (apps.next(), apps.next()) {
        (Some(path), None) => Ok(path),
        _ => Err("Run exactly one Argivox instance before monitoring.".into()),
    }
}

struct Counters {
    time: Instant,
    start: u64,
    ticks: u64,
    total: u64,
    idle: u64,
}

fn counters(root: &Path) -> Result<Counters> {
    let stat = fs::read_to_string(root.join("stat"))?;
    let fields: Vec<_> = stat
        .rsplit_once(')')
        .ok_or("Invalid stat")?
        .1
        .split_whitespace()
        .collect();
    let cpu = fs::read_to_string("/proc/stat")?
        .split_whitespace()
        .skip(1)
        .take(8)
        .map(str::parse::<u64>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    if fields.len() < 20 || cpu.len() != 8 {
        return Err("Incomplete CPU counters".into());
    }
    Ok(Counters {
        time: Instant::now(),
        start: fields[19].parse()?,
        ticks: fields[11].parse::<u64>()? + fields[12].parse::<u64>()?,
        total: cpu.iter().sum(),
        idle: cpu[3] + cpu[4],
    })
}

fn median(sorted: &[f64]) -> f64 {
    (sorted[(sorted.len() - 1) / 2] + sorted[sorted.len() / 2]) / 2.0
}

fn summary(rows: &[[f64; 4]]) -> String {
    let mut report = format!("Samples: {}\n", rows.len());
    let Some(last) = rows.last() else {
        return report;
    };
    for (i, label) in ["CPU %", "PSS MiB", "FD"].iter().enumerate() {
        let mut values: Vec<_> = rows.iter().map(|r| r[i + 1]).collect();
        values.sort_unstable_by(f64::total_cmp);
        let mean = values.iter().sum::<f64>() / values.len() as f64;
        let p95 = values[(values.len() * 95 - 1) / 100];
        report.push_str(&format!(
            "{label} mean={mean:.2} median={:.2} p95={p95:.2}\n",
            median(&values)
        ));
    }
    if last[0] >= 600.0 && rows[0][0] <= 300.0 {
        let window = |end: f64| {
            let mut pss: Vec<_> = rows
                .iter()
                .filter(|r| r[0] > end - 300.0 && r[0] <= end)
                .map(|r| r[2])
                .collect();
            pss.sort_unstable_by(f64::total_cmp);
            median(&pss)
        };
        report.push_str(&format!(
            "PSS change (5-minute medians): {:+.2} MiB\n",
            window(last[0]) - window(300.0)
        ));
    }
    report + &format!("FD: {} -> {}\n", rows[0][3], last[3])
}

fn private(path: &Path) -> io::Result<File> {
    File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let limit = match args.as_slice() {
        [] => Duration::MAX,
        [flag, n] if flag == "--minutes" && n.parse::<u32>()? > 0 => {
            Duration::from_secs(n.parse::<u64>()? * 60)
        }
        _ => return Err("Usage: monitor [--minutes positive-integer]".into()),
    };
    let root = find_app()?;
    let hz = std::process::Command::new("getconf")
        .arg("CLK_TCK")
        .output()?;
    let hz = std::str::from_utf8(&hz.stdout)?.trim().parse::<u32>()?;
    if hz == 0 {
        return Err("Invalid CLK_TCK".into());
    }
    for sig in [1, 2, 15] {
        if unsafe { signal(sig, stop) } == usize::MAX {
            return Err(io::Error::last_os_error().into());
        }
    }
    let now = || DateTime::now_local()?.format("%FT%T%:z");
    let path = PathBuf::from(std::env::var_os("HOME").ok_or("Missing HOME")?).join(
        DateTime::now_local()?
            .format("argivox-%Y%m%d-%H%M%S.csv")?
            .as_str(),
    );
    let mut csv = private(&path)?;
    writeln!(
        csv,
        "timestamp,elapsed_s,app_cpu_pct,system_cpu_pct,pss_mib,fd,system_processes"
    )?;
    println!("{} | {} | Ctrl+C to stop", root.display(), path.display());
    let mut before = counters(&root)?;
    let start = before.time;
    let mut rows = Vec::new();
    let reason = loop {
        let next = (before.time.duration_since(start) + Duration::from_secs(5)).min(limit);
        while start.elapsed() < next && STOP.load(Ordering::Relaxed) == 0 {
            std::thread::sleep(Duration::from_millis(100));
        }
        match STOP.load(Ordering::Relaxed) {
            1 => break "SIGHUP",
            2 => break "SIGINT",
            15 => break "SIGTERM",
            _ => {}
        }
        let sample = (|| -> Result<_> {
            let after = counters(&root)?;
            let mem = fs::read_to_string(root.join("smaps_rollup"))?;
            let pss = mem
                .lines()
                .find_map(|l| l.strip_prefix("Pss:"))
                .and_then(|v| v.split_whitespace().next())
                .ok_or("Missing PSS")?
                .parse::<f64>()?
                / 1024.0;
            let fd = fs::read_dir(root.join("fd"))?.count();
            Ok((after, pss, fd, counters(&root)?.start))
        })();
        let (after, pss, fd, id) = match sample {
            Ok(s) => s,
            Err(_) if !root.join("exe").exists() => break "Argivox exited",
            Err(e) => return Err(e),
        };
        if before.start != after.start || before.start != id {
            break "Argivox exited";
        }
        let elapsed = after.time.duration_since(start);
        let seconds = elapsed.as_secs_f64();
        let app = (after.ticks - before.ticks) as f64 * 100.0
            / hz as f64
            / after.time.duration_since(before.time).as_secs_f64();
        let total = after.total.saturating_sub(before.total);
        let busy = total.saturating_sub(after.idle.saturating_sub(before.idle));
        let system = busy as f64 * 100.0 / total.max(1) as f64;
        let count = fs::read_dir("/proc")?
            .flatten()
            .filter(|e| {
                e.file_name()
                    .as_encoded_bytes()
                    .iter()
                    .all(u8::is_ascii_digit)
            })
            .count();
        writeln!(
            csv,
            "{},{seconds:.2},{app:.3},{system:.3},{pss:.3},{fd},{count}",
            now()?
        )?;
        rows.push([seconds, app, pss, fd as f64]);
        before = after;
        if elapsed >= limit {
            break "Time limit reached";
        }
    };
    csv.sync_all()?;
    let report = format!(
        "Stopped: {} ({reason})\nDuration: {:.1} s\n{}",
        now()?,
        start.elapsed().as_secs_f64(),
        summary(&rows)
    );
    let mut output = private(&path.with_extension("txt"))?;
    output.write_all(report.as_bytes())?;
    output.sync_all()?;
    if reason != "SIGHUP" {
        let _ = write!(io::stdout(), "{report}");
    }
    Ok(())
}

#[test]
fn summarizes_windows() {
    let report = summary(&[[5., 1., 10., 2.], [300., 3., 12., 2.], [600., 8., 15., 3.]]);
    assert!(report.contains("median=3.00 p95=8.00"));
    assert!(report.contains("+4.00 MiB"));
    assert_eq!(summary(&[]), "Samples: 0\n");
}
