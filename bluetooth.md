# Bluetooth console

Support console connections over both Bluetooth Classic and Bluetooth
Low Energy (LE).

## I/O model

Choose how to wait for each Bluetooth API separately from network I/O.
Check whether the platform offers async reads, writes and cancellation.
Keep blocking calls on their own workers. Compare latency, CPU time and
shutdown under pressure before moving a worker to Tokio.
