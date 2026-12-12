# zyt-bytes

The buffer one thread fills with bytes and another swaps out: `ByteSwap`.

## Scope

| item | what it does |
| --- | --- |
| `ByteSwap::with_size(bytes)` | a buffer of a size, allocated now; zero is no limit |
| `ByteSwap::with_capacity(bytes)` | a buffer with no limit and room for `bytes` allocated now |
| `set_size(bytes)`, `size()` | another size; the buffer in hand follows at once, the spare on the next swap |
| `fill(buffer, wait, read)` | waits for room, hands `read` as much of `buffer` as fits, appends all it read; `None` when no room came |
| `is_full()` | the buffer stands at its size |
| `push(&[u8])` | appends the whole chunk without checking the limit |
| `take_into(&mut Vec<u8>)` | swaps everything waiting into the spare of the caller |
| `take_into_wait(&mut Vec<u8>, timeout)` | the same, after waiting for bytes |
| `wake()` | wakes current waits on both sides |
| `len()`, `is_empty()`, `capacity()`, `clear()` | inspect the buffer or discard its contents |

A size lowered while a read is under way is kept from the next read on: what
the read brought goes in whole, and the buffer stands over the new size by that
one read until it is taken.

### Optional feature `tokio`

- `wait_for_data().await` returns true when bytes are ready. Use
  `take_into` to take them.
- `wait_for_space().await` returns the number of bytes that fit, or
  `usize::MAX` with no limit. Limit the read to that count. Use `push`
  for the whole result. Keep any unread part of a larger chunk for the
  next turn.

Both waits check the buffer after a wake. A wake can return false or zero.
Check for cancellation before waiting again. The owner keeps the stop
signal and waits for it alongside the buffer. A wake only reaches current
waiters. Dropping either future leaves the bytes alone.

Only Tokio sync is needed. The buffer starts no runtime or thread.

## Boundaries

The buffer has one producer and one consumer. Each can be a thread or a task.
Payload goes through it and through nothing else: no queue, no channel.

## Errors

None. A poisoned lock reads as an empty buffer and a write that does nothing.
