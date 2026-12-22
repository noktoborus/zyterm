# Line and screen

## Who reads the line

The line wakes its current owner when data arrives. A script holds the
lease during a transfer. The screen resumes reading when the script ends.

```mermaid
flowchart LR
    Source --> RX[Read buffer]
    RX --> Line{Lease owner}
    Line -->|Interactive| Screen
    Line -->|Transfer| Script
    Screen --> TX[Write queue]
    Script --> TX
    TX --> Source
```

## How the window gets a page

The screen thread owns the terminal. The window takes a snapshot from
the board. A script can send echo and notices to the screen and read
the cached terminal state without waiting for the window to draw.

```mermaid
flowchart LR
    Script -->|Echo and notices| Queue[to_screen]
    Queue --> Terminal
    Terminal -->|State| Cache
    Cache --> Script
    Terminal -->|Snapshot| Board
    Board --> Window
    Window -->|Input| Screen
    Screen -->|Feed| Terminal
```

See [data path](data-path.md) for buffer limits and idle behaviour.
