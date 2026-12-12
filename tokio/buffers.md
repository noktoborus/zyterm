# ByteSwap and Tokio streams

[Tokio plan](../tokio.md) · [Linux host and toolchain](baseline.md)

Keep ByteSwap for the line. In this test, Tokio streams carried small
writes faster. ByteSwap carried large blocks faster than either stream.
The one-byte round trip gave little reason to choose one over another.

## Measurements

Throughput in MiB/s by write size. The last two columns give microseconds
for a one-byte round trip. Each entry is the median of eight runs after
one warmup. The p99 column is the median of per-run p99 values.

| Path | 64 B | 4 KiB | 64 KiB | Round trip p50 | Round trip p99 |
| --- | ---: | ---: | ---: | ---: | ---: |
| ByteSwap | 304.5 | 3086.2 | 3491.0 | 34.42 | 65.38 |
| Tokio simplex | 674.3 | 2350.3 | 2391.5 | 34.17 | 67.25 |
| Tokio duplex | 835.2 | 2323.6 | 2336.2 | 34.24 | 68.76 |
| Tokio mpsc | 151.0 | 2614.9 | 3468.3 | 34.83 | 67.34 |

Use the same producer and consumer for all rows. One current-thread Tokio
runtime writes from a fixed slice. A separate synchronous thread reads,
checks the byte count and sums the bytes. Each run starts both threads at
a barrier. Rotate the first method each round. The capacity is 64 KiB
for throughput and one byte for latency. Send 4 MiB at 64 B and 32 MiB at
each larger size. Time 2,000 one-byte exchanges with the same bounded
acknowledgement channel for all methods. These timings include scheduling
and acknowledgement. They exclude TCP, the screen and rendering.

- ByteSwap waits for room for each write. The consumer swaps a whole
  batch. A wake can return no bytes, so it checks again.
- Simplex and duplex use one direction, with a scratch read buffer.
  The consumer drives each read with pollster. The read copies bytes out.
- The bounded mpsc channel holds as many fixed-size blocks as fit. The
  sender copies the slice into a fresh Vec. The receiver takes ownership.
  This cost changes if the producer already owns a Vec for each block.

The line needs a byte limit that can change while a read is in flight.
The streams have a fixed capacity. A channel counts messages and needs
a separate byte budget. The application keeps payload out of channels.

## Replay

In a scratch copy at `63b60f2`, add this section to
`crates/zyt-bytes/Cargo.toml` and save the Rust block below as
`crates/zyt-bytes/examples/compare.rs`. Use the project dev shell.
The comparison is separate from the application.

```toml
[dev-dependencies]
tokio = { workspace = true, features = ["rt", "io-util"] }
pollster.workspace = true
```

Run `cargo run --release -p zyt-bytes --features tokio --example compare >bench`.
Each line gives the method and chunk size, then MiB/s or two times in ns.
The final block reads that file with Python 3.

```rust
use std::{
    sync::{Arc, Barrier},
    thread,
    time::{Duration, Instant},
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use zyt_bytes::ByteSwap;
const CAP: usize = 65536;
fn run(method: &str, chunk: usize, count: usize, latency: bool) {
    let cap = if latency { chunk } else { CAP };
    let swap = ByteSwap::with_size(cap);
    let (send, mut recv) = tokio::sync::mpsc::channel::<Vec<u8>>(cap / chunk);
    let (mut reader, mut writer) = tokio::io::simplex(cap);
    let (mut end, mut start) = tokio::io::duplex(cap);
    let (ack, mut wait) = tokio::sync::mpsc::channel(1);
    let sync = Arc::new(Barrier::new(2));
    let buf = swap.clone();
    let go = sync.clone();
    let source = vec![0x5a; chunk];
    let (elapsed, mut samples) = thread::scope(|scope| {
        let worker = scope.spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap();
            let mut samples = Vec::with_capacity(if latency { count } else { 0 });
            rt.block_on(async {
                go.wait();
                for _ in 0..count {
                    let now = latency.then(Instant::now);
                    match method {
                        "swap" => {
                            assert!(buf.wait_for_space().await >= chunk);
                            buf.push(&source);
                        }
                        "mpsc" => send.send(source.clone()).await.unwrap(),
                        "simplex" => writer.write_all(&source).await.unwrap(),
                        _ => start.write_all(&source).await.unwrap(),
                    }
                    if let Some(before) = now {
                        wait.recv().await.unwrap();
                        samples.push(before.elapsed().as_nanos());
                    }
                }
            });
            samples
        });
        let mut out = vec![0; cap];
        let mut total = 0;
        let mut check = 0;
        sync.wait();
        let now = Instant::now();
        while total < count * chunk {
            let data = match method {
                "swap" => {
                    swap.take_into_wait(&mut out, Duration::from_secs(3));
                    if out.is_empty() {
                        continue;
                    }
                    &out[..]
                }
                "mpsc" => {
                    out = recv.blocking_recv().unwrap();
                    &out[..]
                }
                "simplex" => {
                    let n = pollster::block_on(reader.read(&mut out)).unwrap();
                    &out[..n]
                }
                _ => {
                    let n = pollster::block_on(end.read(&mut out)).unwrap();
                    &out[..n]
                }
            };
            assert!(!data.is_empty());
            check += data.iter().map(|b| *b as u64).sum::<u64>();
            total += data.len();
            if latency {
                ack.blocking_send(()).unwrap();
            }
        }
        let elapsed = now.elapsed();
        assert_eq!(total, count * chunk);
        assert_eq!(check, total as u64 * 0x5a);
        (elapsed, worker.join().unwrap())
    });
    if latency {
        samples.sort_unstable();
        println!(
            "{method} {chunk} {} {}",
            samples[count / 2],
            samples[count * 99 / 100 - 1]
        );
    } else {
        println!(
            "{method} {chunk} {:.3}",
            (chunk * count) as f64 / 1048576. / elapsed.as_secs_f64()
        );
    }
}
fn main() {
    let mut methods = ["swap", "simplex", "duplex", "mpsc"];
    for _ in 0..9 {
        for m in methods {
            run(m, 1, 2000, true);
            for size in [64, 4096, 65536] {
                run(
                    m,
                    size,
                    if size == 64 { 65536 } else { 33554432 / size },
                    false,
                );
            }
        }
        methods.rotate_left(1);
    }
}
```

```python
from statistics import median
from pathlib import Path
from collections import defaultdict
samples=defaultdict(list)
for row in Path('bench').read_text().splitlines():
 m,size,*numbers=row.split()
 samples[m,int(size)].append(list(map(float,numbers)))
assert len(samples)==16
for m in ('swap','simplex','duplex','mpsc'):
 print(m,end=' ')
 for size in (1,64,4096,65536):
  assert len(samples[m,size])==9
  print([round(median(x),2) for x in zip(*samples[m,size][1:])],end=' ')
 print()
```
