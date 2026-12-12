# Replay the [Linux baseline](baseline.md)

Use a fresh scratch copy of the source at the revision under test. Run
from its root in the project dev shell. Save the blocks below as named.
The probe uses private Session state to fill the send queue while Lua owns
the line. Only the scratch copy needs the two source edits.

```sh
sed -i 's/^fn main() {/fn old_main() {/' src/main.rs
echo 'include!("probe.rs");' >> src/main.rs
sed -i '/^pub struct Session {/,/^}/s/^    source: Source,/    pub(crate) source: Source,/' src/session/mod.rs
cargo build --locked --release -p zyterm -p pty-throttle
cp target/release/{zyterm,pty-throttle} .
bash series
python3 summary.py
```

The original run reused the release compiler arguments and built the
probe in a scratch directory with the same dependencies. The commands
above rebuild them. Exclude compilation and other tests from the sample.

## src/probe.rs

```rust
fn main() {
    use std::{fs::*, sync::Arc, thread::*, time::*};
    let mode = std::env::args().nth(1).unwrap();
    let t = current();
    let wake = Arc::new(move || t.unpark());
    let mut s = session::Session::new(wake.clone()).unwrap();
    s.resize(80, 24);
    s.set_read_buffer(Some(65536));
    let pre = if mode == "slow" {
        "./pty-throttle --quiet -b 9600 -- "
    } else {
        ""
    };
    s.connect_console(&consoles::Console {
        program: format!("{pre}python3 peer.py {mode}"),
        args: vec![],
        ..consoles::default_console()
    })
    .unwrap();
    let wait = |s: &mut session::Session, c: char| {
        let start = Instant::now();
        loop {
            assert!(s.pump().is_empty());
            if s.content().cell(0, 0).is_some_and(|x| x.ch == c) {
                break;
            }
            assert!(start.elapsed().as_secs() < 5, "waiting for {c}");
            park_timeout(Duration::from_millis(100));
        }
    };
    wait(&mut s, 'R');
    let blocked = mode == "close" || mode == "disconnect";
    if blocked || mode == "script" {
        let roots = vec![
            "tests/fish/scripts".into(),
            "crates/zyt-script/tests/scripts".into(),
        ];
        let lib = zyt_script::Library::load(&roots);
        s.start_script(
            lib.find(if blocked { "silent" } else { "mirrors" })
                .unwrap(),
            &roots,
            zyt_script::Direction::Send,
            zyt_script::Targets::none(),
            &Default::default(),
            wake,
        )
        .unwrap();
        assert!(s.run_holds_line());
    }
    let stats = || {
        let mut switches = 0u64;
        let mut cpu = 0u64;
        let mut n = 0;
        for item in read_dir("/proc/self/task").unwrap() {
            let p = item.unwrap().path();
            let Ok(data) = read_to_string(p.join("status")) else {
                continue;
            };
            switches += data
                .lines()
                .find(|l| l.starts_with("voluntary_ctxt"))
                .unwrap()
                .split_whitespace()
                .last()
                .unwrap()
                .parse::<u64>()
                .unwrap();
            cpu += read_to_string(p.join("schedstat"))
                .unwrap()
                .split_whitespace()
                .next()
                .unwrap()
                .parse::<u64>()
                .unwrap();
            n += 1;
        }
        (n, switches, cpu)
    };
    sleep(Duration::from_millis(20));
    let (n, w, cpu) = stats();
    let start = Instant::now();
    let mut keys = vec![];
    if blocked || mode == "script" {
        write("go", "").unwrap();
    }
    if blocked {
        let session::Source::Console { session: p, .. } = &s.source else {
            panic!()
        };
        p.write(&vec![65; 1048576]);
        while !s.waiting_to_be_read().1 {
            assert!(start.elapsed().as_secs() < 3);
            sleep(Duration::from_millis(1));
        }
        sleep(Duration::from_millis(20));
        p.write(&vec![66; 1048576]);
        sleep(Duration::from_millis(20));
        assert!(s.pending_output() > 500000);
        let now = Instant::now();
        if mode == "close" {
            exit::let_go(s.leave());
            drop(s);
            assert!(exit::settle());
        } else {
            s.disconnect();
        }
        println!("{}", now.elapsed().as_nanos());
        return;
    }
    if mode == "script" {
        while s.counters.bytes_in < 1048577 {
            assert!(s.pump().is_empty());
            assert!(start.elapsed().as_secs() < 5);
            park_timeout(Duration::from_millis(1));
        }
        while !std::path::Path::new("done").exists() {
            assert!(start.elapsed().as_secs() < 5);
            sleep(Duration::from_micros(50));
        }
    } else if mode == "idle" {
        sleep(Duration::from_millis(1000));
    } else {
        for i in 0..200 {
            let b = b'X' + i % 2;
            let now = Instant::now();
            s.write(&[b]);
            wait(&mut s, b as char);
            keys.push(now.elapsed().as_nanos());
        }
    }
    let elapsed = start.elapsed().as_nanos();
    let (n2, w2, cpu2) = stats();
    assert_eq!(n, n2);
    let status = read_to_string("/proc/self/status").unwrap();
    let h = status
        .lines()
        .find(|l| l.starts_with("VmHWM"))
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap();
    println!(
        "{n} {} {} {h} {elapsed} {} {:?}",
        w2 - w,
        cpu2 - cpu,
        s.counters.bytes_in - 1,
        keys
    );
}
```

## peer.py

```python
import os, tty, sys, time, select
tty.setraw(0)
mode = sys.argv[1]
os.write(1, b'R')
if mode in ('script', 'close', 'disconnect'):
    while not os.path.exists('go'):
        time.sleep(0.0002)
    block = b'z' * 4096
    if mode == 'script':
        for _ in range(256):
            sent = os.write(1, block)
            assert sent == 4096
            data = b''
            while len(data) < 4096:
                data += os.read(0, 4096 - len(data))
            assert data == block
        open('done', 'w').close()
        time.sleep(20)
    else:
        while True:
            os.write(1, block)
else:
    if mode == 'flood':
        select.select([0], [], [])
    block = (b'\x1b[2;1H' + b'a' * 74) * 50
    while True:
        if mode == 'flood':
            os.write(1, block)
            if not select.select([0], [], [], 0)[0]:
                continue
        os.write(1, b'\x1b[H' + os.read(0, 1))
```

## run

```bash
set -e
for mode in "$@"; do
 for marker in go done; do if test -e "$marker"; then unlink "$marker"; fi; done
 timeout 35 ./zyterm "$mode" >one
 echo "$mode $(cut -c1-90 one)"
 cat one >>"$mode.txt"
done
```

## series

```bash
set -e
mkdir results
for i in {1..10}; do
 bash run idle echo flood slow script
 for j in {1..10}; do bash run disconnect close; done
done
mv {idle,echo,flood,slow,script,disconnect,close}.txt results/
```

## summary.py

Columns for workloads are name, run count, threads, voluntary switches/s,
CPU ms, peak MiB, wall ms, incoming B/s, incoming bytes, key count and
latency in µs. Shutdown rows give name, run count, time in ms and maximum
in ms. Each pair is median / p99.

```python
from pathlib import Path
import math, statistics, json

def pair(a):
    return '%.4g / %.4g' % (statistics.median(a), sorted(a)[math.ceil(0.99 * len(a)) - 1])
for path in sorted(Path('results').glob('*.txt')):
    rows = path.read_text().splitlines()
    if path.stem in ('disconnect', 'close'):
        print(path.stem, len(rows), pair([int(x) / 1000000.0 for x in rows]), max(map(int, rows)) / 1000000.0)
        continue
    keys = []
    out = []
    for r in rows:
        *nums, k = r.split(' ', 6)
        n, w, c, h, t, b = map(int, nums)
        keys += json.loads(k)
        out.append([n, w * 1000000000.0 / t, c / 1000000.0, h / 1024, t / 1000000.0, b * 1000000000.0 / t, b])
    print(path.stem, len(rows), *[pair(x) for x in zip(*out)], len(keys), pair([k / 1000.0 for k in keys]) if keys else '')
```
